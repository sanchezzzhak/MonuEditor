use bevy::prelude::*;
use image::ImageReader;
use std::path::Path;
use bevy::tasks::{AsyncComputeTaskPool, Task};
use futures_lite::future;
use std::collections::{HashMap, VecDeque};

use super::{
    spawn_chunk_entity,
    TerrainChunk,
    TerrainHeightmap,
    TerrainId,
    TerrainMaterial,
    TerrainRoot,
    TerrainSettings,
    DirtyChunk,
};
use crate::engine::core::BackgroundTasks;
use crate::engine::settings::LevelSettings;

/// Универсальная нормализованная 2D-маска (0.0 ..= 1.0) для Heightmap и трафаретов кистей
#[derive(Debug, Clone)]
pub struct GrayscaleGrid {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
}

#[derive(Resource, Default, Clone)]
pub struct TerrainImportProgress {
    pub active: bool,
    pub progress: f32,
    pub status: String,
}




impl GrayscaleGrid {
    /// Проверяет структуру и значения нормализованной сетки.
    pub fn validate(&self) -> Result<(), String> {
        if self.width < 2 || self.height < 2 {
            return Err("Размер GrayscaleGrid должен быть не меньше 2x2".into());
        }

        let expected_len = self.width
            .checked_mul(self.height)
            .ok_or("Переполнение размера GrayscaleGrid")?;

        if self.data.len() != expected_len {
            return Err("Количество элементов GrayscaleGrid не соответствует размерам".into());
        }

        if self.data.iter().any(|v| !v.is_finite() || !(0.0..=1.0).contains(v)) {
            return Err("GrayscaleGrid содержит значения вне диапазона 0.0..=1.0".into());
        }

        Ok(())
    }

    /// Загрузка 8-bit или 16-bit изображения в нормализованный массив 0.0..=1.0.
    pub fn from_image_file(path: impl AsRef<Path>) -> Result<Self, String> {
        let img = ImageReader::open(path.as_ref())
            .map_err(|e| format!("Ошибка открытия файла: {e}"))?
            .decode()
            .map_err(|e| format!("Ошибка декодирования изображения: {e}"))?;

        let width = img.width() as usize;
        let height = img.height() as usize;

        if width < 2 || height < 2 {
            return Err("Изображение слишком маленькое (минимум 2x2)".into());
        }

        let expected_len = width
            .checked_mul(height)
            .ok_or("Переполнение размера изображения")?;

        let luma16 = img.to_luma16();
        let raw = luma16.as_raw();

        if raw.len() != expected_len {
            return Err("Размер декодированного изображения некорректен".into());
        }

        let data: Vec<f32> = raw
            .iter()
            .map(|&v| v as f32 / 65535.0)
            .collect();

        let grid = Self {
            width,
            height,
            data,
        };

        grid.validate()?;
        Ok(grid)
    }

    /// Билинейная интерполяция по нормализованным координатам u, v в [0.0..=1.0].
    /// При некорректной сетке возвращает 0.0.
    pub fn sample_bilinear(&self, u: f32, v: f32) -> f32 {
        let Some(expected_len) = self.width.checked_mul(self.height) else {
            return 0.0;
        };

        if self.width < 2
            || self.height < 2
            || self.data.len() != expected_len
        {
            return 0.0;
        }

        let u = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.0 };
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };

        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;

        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);

        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let v00 = self.data[y0 * self.width + x0];
        let v10 = self.data[y0 * self.width + x1];
        let v01 = self.data[y1 * self.width + x0];
        let v11 = self.data[y1 * self.width + x1];

        let top = v00 + (v10 - v00) * tx;
        let bot = v01 + (v11 - v01) * tx;

        top + (bot - top) * ty
    }
}


/// Трафарет (Alpha Mask) для скульптинга кистью
#[derive(Debug, Clone)]
pub struct BrushStamp {
    pub name: String,
    pub mask: GrayscaleGrid,
}

impl BrushStamp {
    /// Генерация встроенных пресетов при запуске движка
    pub fn builtin_presets() -> Vec<Self> {
        vec![
            Self::build_preset("Smooth Circle", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 { 0.0 } else { 0.5 * (1.0 + (d * std::f32::consts::PI).cos()) }
            }),
            Self::build_preset("Mountain Ridge", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = 1.0 - d;
                let ridge = (1.0 - (nx * 1.4 + (ny * 2.5).sin() * 0.35).abs()).clamp(0.0, 1.0);
                ridge.powf(1.5) * falloff
            }),
            Self::build_preset("Volcano Crater", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                // Кольцевой вал на радиусе 0.55 и углубление в центре
                let rim = (-((d - 0.55) / 0.22).powi(2)).exp();
                let pit = -0.45 * (-((d) / 0.30).powi(2)).exp();
                (rim + pit).clamp(0.0, 1.0)
            }),
            Self::build_preset("Erosion Noise", 64, |nx, ny| {
                let d = (nx * nx + ny * ny).sqrt();
                if d >= 1.0 {
                    return 0.0;
                }
                let falloff = (1.0 - d).powf(1.2);
                let n1 = ((nx * 7.0).sin() * (ny * 7.0).cos() + 1.0) * 0.5;
                let n2 = ((nx * 15.0 + 1.3).cos() * (ny * 13.0 - 0.7).sin() + 1.0) * 0.5;
                (n1 * 0.65 + n2 * 0.35) * falloff
            }),
        ]
    }

    fn build_preset(name: &str, size: usize, f: impl Fn(f32, f32) -> f32) -> Self {
        let mut data = Vec::with_capacity(size * size);
        let half = (size - 1) as f32 * 0.5;
        for y in 0..size {
            for x in 0..size {
                let nx = (x as f32 - half) / half;
                let ny = (y as f32 - half) / half;
                data.push(f(nx, ny).clamp(0.0, 1.0));
            }
        }
        Self {
            name: name.to_string(),
            mask: GrayscaleGrid {
                width: size,
                height: size,
                data,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TerrainImportTarget {
    Chunk { coord: IVec2 },
    World,
}

#[derive(Message, Debug, Clone)]
pub struct TerrainImportRequest {
    pub terrain_id: TerrainId,
    pub target: TerrainImportTarget,
    pub path: std::path::PathBuf,
    pub min_height: f32,
    pub max_height: f32,
}

#[derive(Component)]
pub(super) struct PendingTerrainImport {
    task_id: u64,
    terrain_id: TerrainId,
    replace_all: bool,
    replace_coord: Option<IVec2>,
    task: Task<Result<Vec<(IVec2, TerrainHeightmap)>, String>>,
}

struct QueuedTerrainChunk {
    task_id: u64,
    terrain_id: TerrainId,
    coord: IVec2,
    heightmap: TerrainHeightmap,
}

#[derive(Resource, Default)]
pub(super) struct TerrainChunkSpawnQueue {
    items: VecDeque<QueuedTerrainChunk>,
    progress: HashMap<u64, (usize, usize)>,
}

pub(super) fn start_terrain_imports(
    mut commands: Commands,
    mut messages: MessageReader<TerrainImportRequest>,
    roots: Query<(&TerrainRoot, &TerrainSettings)>,
    settings: Res<LevelSettings>,
    bg_tasks: Res<BackgroundTasks>,
) {
    for request in messages.read() {
        let target = request.target;


        let Some((_, terrain_settings)) = roots
            .iter()
            .find(|(root, _)| root.id == request.terrain_id)
            else {
                warn!("Terrain {:?} не найден", request.terrain_id);
                continue;
            };

        if let Err(error) = terrain_settings.validate() {
            warn!("Некорректные настройки Terrain: {error}");
            continue;
        }

        if !request.min_height.is_finite()
            || !request.max_height.is_finite()
            || request.min_height > request.max_height
            || request.min_height < -terrain_settings.max_height
            || request.max_height > terrain_settings.max_height
        {
            warn!("Некорректный диапазон высот Heightmap");
            continue;
        }

        let cell_size = settings.space.cell_edge_length;
        if !cell_size.is_finite() || cell_size <= 0.0 {
            warn!("Некорректный размер ячейки мира");
            continue;
        }

        let (total_chunks, replace_all, replace_coord) = match target {
            TerrainImportTarget::Chunk { coord } => (1usize, false, Some(coord)),
            TerrainImportTarget::World => {
                let [gx, gz] = settings.space.world_grid_size;

                if gx == 0 || gz == 0
                    || gx > i32::MAX as u32
                    || gz > i32::MAX as u32
                {
                    warn!("Некорректный размер сетки мира");
                    continue;
                }

                let Some(total) = (gx as usize).checked_mul(gz as usize) else {
                    warn!("Переполнение размера сетки мира");
                    continue;
                };

                (total, true, None)
            }
        };

        let terrain_settings = terrain_settings.clone();
        let path = request.path.clone();
        let terrain_id = request.terrain_id;
        let min_height = request.min_height;
        let max_height = request.max_height;
        let world_grid_size = settings.space.world_grid_size;

        let terrain_max_height = terrain_settings
            .max_height
            .max(min_height.abs())
            .max(max_height.abs());

        let requested_resolution = terrain_settings.chunk_resolution.clamp(2, 1025);

        let resolution = if replace_all && total_chunks > 1024 {
            33
        } else if replace_all && total_chunks > 256 {
            65
        } else {
            requested_resolution
        };

        let task_id = bg_tasks.start(match target {
            TerrainImportTarget::Chunk { coord } => {
                format!("Импорт Heightmap [{}, {}]", coord.x, coord.y)
            }
            TerrainImportTarget::World => {
                format!(
                    "Импорт карты мира ({}×{})",
                    world_grid_size[0],
                    world_grid_size[1]
                )
            }
        });

        
        let tasks = bg_tasks.as_ref().clone();

        let task = AsyncComputeTaskPool::get().spawn(async move {
            tasks.update(task_id, 0.05, "Декодирование изображения...");

            let grid = GrayscaleGrid::from_image_file(&path)?;

            tasks.update(task_id, 0.15, "Подготовка карты высот...");

            let mut result = Vec::with_capacity(total_chunks);
            let span = max_height - min_height;

            match target {
                TerrainImportTarget::Chunk { coord } => {
                    let mut heightmap = TerrainHeightmap::try_new_flat(
                        resolution,
                        cell_size,
                        terrain_max_height,
                    )?;

                    for z in 0..resolution {
                        for x in 0..resolution {
                            let u = x as f32 / (resolution - 1) as f32;
                            let v = z as f32 / (resolution - 1) as f32;

                            let sample = grid.sample_bilinear(u, v);
                            heightmap.set(x, z, min_height + sample * span);
                        }
                    }

                    result.push((coord, heightmap));
                }

                TerrainImportTarget::World => {
                    let [gx, gz] = world_grid_size;
                    let half_x = (gx as i32) / 2;
                    let half_z = (gz as i32) / 2;

                    for iz in 0..gz {
                        for ix in 0..gx {
                            let index = iz as usize * gx as usize + ix as usize;

                            if index % 32 == 0 || index + 1 == total_chunks {
                                let progress = 0.15
                                    + 0.65 * (index as f32 / total_chunks as f32);

                                tasks.update(
                                    task_id,
                                    progress,
                                    format!(
                                        "Нарезка чанков: {}/{}",
                                        index + 1,
                                        total_chunks
                                    ),
                                );
                            }

                            let coord = IVec2::new(
                                ix as i32 - half_x,
                                iz as i32 - half_z,
                            );

                            let mut heightmap = TerrainHeightmap::try_new_flat(
                                resolution,
                                cell_size,
                                terrain_max_height,
                            )?;

                            for z in 0..resolution {
                                for x in 0..resolution {
                                    let u = (
                                        ix as f32
                                        + x as f32 / (resolution - 1) as f32
                                    ) / gx as f32;

                                    let v = (
                                        iz as f32
                                        + z as f32 / (resolution - 1) as f32
                                    ) / gz as f32;

                                    let sample = grid.sample_bilinear(u, v);
                                    heightmap.set(
                                        x,
                                        z,
                                        min_height + sample * span,
                                    );
                                }
                            }

                            result.push((coord, heightmap));
                        }
                    }
                }
            }

            tasks.update(task_id, 0.80, "Подготовка чанков к загрузке...");
            Ok(result)
        });

        commands.spawn(PendingTerrainImport {
            task_id,
            terrain_id,
            replace_all,
            replace_coord,
            task,
        });
    }
}

pub(super) fn poll_terrain_import_tasks(
    mut commands: Commands,
    chunks: Query<(Entity, &TerrainChunk)>,
    mut tasks: Query<(Entity, &mut PendingTerrainImport)>,
    mut queue: ResMut<TerrainChunkSpawnQueue>,
    bg_tasks: Res<BackgroundTasks>,
) {
    for (task_entity, mut pending) in &mut tasks {
        let Some(result) = bevy::tasks::block_on(
            future::poll_once(&mut pending.task),
        ) else {
            continue;
        };

        commands.entity(task_entity).despawn();

        match result {
            Ok(new_chunks) => {
                if pending.replace_all {
                    for (entity, chunk) in &chunks {
                        if chunk.terrain_id == pending.terrain_id {
                            commands.entity(entity).despawn();
                        }
                    }
                } else if let Some(coord) = pending.replace_coord {
                    for (entity, chunk) in &chunks {
                        if chunk.terrain_id == pending.terrain_id
                            && chunk.coord == coord
                        {
                            commands.entity(entity).despawn();
                        }
                    }
                }

                let count = new_chunks.len();

                if count == 0 {
                    bg_tasks.finish(pending.task_id);
                    continue;
                }

                queue.progress.insert(pending.task_id, (0, count));

                queue.items.extend(
                    new_chunks.into_iter().map(|(coord, heightmap)| {
                        QueuedTerrainChunk {
                            task_id: pending.task_id,
                            terrain_id: pending.terrain_id,
                            coord,
                            heightmap,
                        }
                    }),
                );

                bg_tasks.update(
                    pending.task_id,
                    0.80,
                    format!("Загрузка чанков: 0/{count}"),
                );
            }
            Err(error) => {
                bg_tasks.finish(pending.task_id);
                error!("Ошибка импорта Heightmap: {error}");
            }
        }
    }
}

pub(super) fn process_terrain_chunk_queue(
    mut commands: Commands,
    mut queue: ResMut<TerrainChunkSpawnQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Option<Res<TerrainMaterial>>,
    roots: Query<(Entity, &TerrainRoot)>,
    bg_tasks: Res<BackgroundTasks>,
) {
    let Some(material) = material else {
        return;
    };

    for _ in 0..64 {
        let Some(item) = queue.items.pop_front() else {
            break;
        };

        if let Some((root_entity, _)) = roots
            .iter()
            .find(|(_, root)| root.id == item.terrain_id)
        {
            match spawn_chunk_entity(
                &mut commands,
                &mut meshes,
                material.0.clone(),
                root_entity,
                item.terrain_id,
                item.coord,
                item.heightmap,
            ) {
                Ok(entity) => {
                    commands.entity(entity).insert(DirtyChunk);
                }
                Err(error) => {
                    error!("Ошибка создания чанка: {error}");
                }
            }
        } else {
            warn!("Terrain {:?} удалён во время импорта", item.terrain_id);
        }

        let completed = if let Some((done, total)) =
            queue.progress.get_mut(&item.task_id)
        {
            *done += 1;

            let progress = 0.80 + 0.20 * (*done as f32 / *total as f32);

            bg_tasks.update(
                item.task_id,
                progress,
                format!("Загрузка чанков: {done}/{total}"),
            );

            *done >= *total
        } else {
            false
        };

        if completed {
            queue.progress.remove(&item.task_id);
            bg_tasks.finish(item.task_id);
        }
    }
}
