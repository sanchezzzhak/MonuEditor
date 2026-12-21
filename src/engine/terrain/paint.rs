use super::{generator, ActiveTerrain, DirtyChunk, TerrainChunk, TerrainCommand, TerrainHeightmap};
use crate::engine::camera::FlyCamera;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::TerrainId;
use crate::engine::world::ManuallyHidden;
use crate::engine::history::EditorHistory;
use bevy::prelude::*;
use std::collections::HashSet;

#[derive(Resource, Debug, Clone)]
pub struct TerrainPaintBrush {
    pub active_layer: usize,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
}

impl Default for TerrainPaintBrush {
    fn default() -> Self {
        Self {
            active_layer: 1,
            radius: 14.0,
            strength: 0.75,
            falloff: 0.6,
        }
    }
}

pub fn handle_terrain_paint_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    active_terrain: Res<ActiveTerrain>,
    settings: Res<LevelSettings>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    mut history: ResMut<EditorHistory>,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::AutoPaintLayers => {

                history.begin_layer_weights(
                    terrain_id,
                    "Auto Paint Layers",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    auto_fill_chunk_weights(&mut hm, settings.space.cell_edge_length);
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                        .collect();
                    generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
                }
            }
            TerrainCommand::ClearLayerWeights => {

                history.begin_layer_weights(
                    terrain_id,
                    "Clear Layer Weights",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );    

                let mut changed = HashSet::new();
                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }
                    let count = hm.resolution * hm.resolution;
                    hm.layer_weights = vec![[255, 0, 0, 0]; count];
                    changed.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                history.commit_layer_weights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                if !changed.is_empty() {
                    let snap: Vec<_> = chunks_q
                        .iter()
                        .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                        .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                        .collect();
                    generator::rebuild_meshes_seamless(&changed, &snap, &mut meshes);
                }
            }
            _ => {}
        }
    }
}

pub fn update_terrain_painting(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    interaction: Res<ViewportInteraction>,
    brush: Res<TerrainPaintBrush>,
    active_terrain: Res<ActiveTerrain>,
    settings: Res<LevelSettings>,
    windows: Query<&Window>,
    cam_q: Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    mut chunks_q: Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    mut meshes: ResMut<Assets<Mesh>>,
    mut gizmos: Gizmos,
    mut history: ResMut<EditorHistory>,
) {
    let Some(terrain_id) = active_terrain.id else { return };

    if mouse.just_released(MouseButton::Left) {
        let affected = chunks_q.iter().filter_map(|(_, c, hm, _, _)| {
            (c.terrain_id == terrain_id).then_some((c.coord, hm))
        });
        history.commit_layer_weights(terrain_id, affected);
    }

    if interaction.active_tool != ActiveViewportTool::TerrainPaint
        || interaction.pointer_over_ui
        || brush.radius <= f32::EPSILON
    {
        return;
    }

    let Some(hit_render) = raycast_active_terrain(terrain_id, &windows, &cam_q, &chunks_q) else {
        return;
    };

    gizmos.circle(
        Isometry3d::new(hit_render + Vec3::Y * 0.25, Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        brush.radius,
        Color::srgb(0.95, 0.55, 0.2),
    );

    if !mouse.pressed(MouseButton::Left) || mouse.pressed(MouseButton::Right) {
        return;
    }

    let chunk_size = settings.space.cell_edge_length;
    let half = chunk_size * 0.5;

    if mouse.just_pressed(MouseButton::Left) {
        let initial = chunks_q.iter().filter_map(|(_, c, hm, _, gtf)| {
            let local = hit_render - gtf.translation();
            (c.terrain_id == terrain_id
             && local.x.abs() <= half + brush.radius
             && local.z.abs() <= half + brush.radius)
            .then_some((c.coord, hm))
        });
        history.begin_layer_weights(terrain_id, "Paint Terrain", initial);
    }

    history.capture_layer_weights(
        terrain_id,
        chunks_q.iter().filter_map(|(_, c, hm, _, gtf)| {
            let local = hit_render - gtf.translation();

            (c.terrain_id == terrain_id
             && local.x.abs() <= half + brush.radius
             && local.z.abs() <= half + brush.radius)
            .then_some((c.coord, hm))
        }),
    );

    let dt_strength = (brush.strength * time.delta_secs() * 5.0).clamp(0.02, 1.0);
    let mut modified = HashSet::new();

    for (ent, chunk, mut hm, _, gtf) in &mut chunks_q {
        if chunk.terrain_id != terrain_id {
            continue;
        }
        let local_center = hit_render - gtf.translation();
        if apply_paint_brush(&mut hm, local_center, chunk_size, &brush, dt_strength) {
            modified.insert(chunk.coord);
            commands.entity(ent).insert(DirtyChunk);
        }
    }

    if !modified.is_empty() {
        rebuild_painted_chunks(terrain_id, &modified, &chunks_q, &mut meshes);
    }
}

/// Выполняет рейкастинг из позиции курсора на экране по чанкам активного террейна.
///
/// Строит луч из текущей камеры (`FlyCamera`) через координаты курсора в главном окне,
/// проверяет пересечение со всеми видимыми чанками, принадлежащими `terrain_id`,
/// и возвращает ближайшую к камере точку попадания в мировых координатах.
///
/// # Аргументы
/// * `terrain_id` — идентификатор активного террейна, по которому выполняется поиск.
/// * `windows` — запрос к окну для получения текущей позиции курсора.
/// * `cam_q` — запрос к камере редактора и её глобальной трансформации.
/// * `chunks_q` — запрос к загруженным и видимым чанкам террейна.
///
/// # Возвращает
/// * `Some(Vec3)` — мировые координаты ближайшей точки пересечения луча с поверхностью террейна.
/// * `None` — если курсор находится вне окна, камера недоступна или луч не пересекает ни один чанк.
fn raycast_active_terrain(
    terrain_id: TerrainId,
    windows: &Query<&Window>,
    cam_q: &Query<(&Camera, &GlobalTransform), With<FlyCamera>>,
    chunks_q: &Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
) -> Option<Vec3> {
    let cursor = windows.single().ok()?.cursor_position()?;
    let (camera, cam_gtf) = cam_q.single().ok()?;
    let ray = camera.viewport_to_world(cam_gtf, cursor).ok()?;

    chunks_q
    .iter()
    .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
    .filter_map(|(_, _, hm, _, gtf)| {
        let origin = gtf.translation();
        let hit = origin + hm.raycast_local(ray.origin - origin, *ray.direction)?;
        Some((ray.origin.distance_squared(hit), hit))
    })
    .min_by(|(d1, _), (d2, _)| d1.total_cmp(d2))
    .map(|(_, hit)| hit)
}

/// Применяет мазок кисти для рисования текстурных слоёв к одному чанку террейна.
///
/// Проверяет пересечение радиуса кисти с границами чанка, при необходимости инициализирует
/// буфер весов `layer_weights` (по умолчанию 100% первого слоя `[255, 0, 0, 0]`) и плавно
/// смешивает веса вершин в пределах радиуса кисти с учётом спада (`falloff`) и силы (`dt_strength`).
/// После смешивания нормализует все 4 канала так, чтобы их сумма сохраняла баланс.
///
/// # Аргументы
/// * `hm` — изменяемая карта высот чанка (`TerrainHeightmap`), содержащая буфер весов слоёв.
/// * `local_center` — позиция центра кисти в локальных координатах относительно центра чанка.
/// * `chunk_size` — длина стороны чанка в мировых единицах.
/// * `brush` — параметры текущей кисти (радиус, спад, активный слой `0..=3`).
/// * `dt_strength` — итоговая интенсивность нанесения за текущий кадр (с учётом `delta_secs`).
///
/// # Возвращает
/// * `true` — если хотя бы одна вершина чанка попала в зону действия кисти и её веса изменились.
/// * `false` — если кисть не задевает чанк или изменения не произошли.
fn apply_paint_brush(
    hm: &mut TerrainHeightmap,
    local_center: Vec3,
    chunk_size: f32,
    brush: &TerrainPaintBrush,
    dt_strength: f32,
) -> bool {
    let half = chunk_size * 0.5;
    if local_center.x.abs() > half + brush.radius || local_center.z.abs() > half + brush.radius {
        return false;
    }

    let res = hm.resolution;
    if hm.layer_weights.len() != res * res {
        hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
    }

    let step = chunk_size / (res - 1) as f32;
    let target_ch = brush.active_layer.min(3);
    let power = 1.0 + (1.0 - brush.falloff) * 2.0;
    let mut dirty = false;

    // Ограничиваем цикл только областью кисти внутри чанка
    let min_x = (((local_center.x - brush.radius + half) / step).floor() as isize).clamp(0, res as isize - 1) as usize;
    let max_x = (((local_center.x + brush.radius + half) / step).ceil() as isize).clamp(0, res as isize - 1) as usize;
    let min_z = (((local_center.z - brush.radius + half) / step).floor() as isize).clamp(0, res as isize - 1) as usize;
    let max_z = (((local_center.z + brush.radius + half) / step).ceil() as isize).clamp(0, res as isize - 1) as usize;

    for z in min_z..=max_z {
        let dz = (-half + z as f32 * step) - local_center.z;
        for x in min_x..=max_x {
            let dx = (-half + x as f32 * step) - local_center.x;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist > brush.radius {
                continue;
            }

            let alpha = (dt_strength * (1.0 - dist / brush.radius).powf(power)).clamp(0.0, 1.0);
            let idx = z * res + x;
            let mut f = hm.layer_weights[idx].map(|w| w as f32 / 255.0);

            for (c, w) in f.iter_mut().enumerate() {
                let goal = if c == target_ch { 1.0 } else { 0.0 };
                *w += (goal - *w) * alpha;
            }

            let sum: f32 = f.iter().sum();
            if sum > 0.0001 {
                hm.layer_weights[idx] = f.map(|w| ((w / sum) * 255.0).round() as u8);
                dirty = true;
            }
        }
    }

    dirty
}

/// Перестраивает 3D-меши затронутых рисованием чанков с учётом бесшовных стыков.
///
/// Собирает актуальный срез данных (координаты, карту высот с обновлёнными весами слоёв
/// и дескриптор меша) для всех видимых чанков активного террейна и вызывает бесшовную
/// перегенерацию геометрии только для чанков из списка `modified`.
///
/// # Аргументы
/// * `terrain_id` — идентификатор активного террейна, чанки которого обрабатываются.
/// * `modified` — множество координат чанков, в которых изменились веса слоёв за текущий кадр.
/// * `chunks_q` — запрос ко всем видимым чанкам террейна (соседние чанки нужны для расчёта границ без швов).
fn rebuild_painted_chunks(
    terrain_id: TerrainId,
    modified: &HashSet<IVec2>, // замените IVec2 на тип c.coord, если он отличается
    chunks_q: &Query<
    (Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d, &GlobalTransform),
    Without<ManuallyHidden>,
    >,
    meshes: &mut Assets<Mesh>,
) {
    let snap: Vec<_> = chunks_q
        .iter()
        .filter(|(_, c, _, _, _)| c.terrain_id == terrain_id)
        .map(|(_, c, hm, m, _)| (c.coord, &*hm, m.0.clone()))
        .collect();
    generator::rebuild_meshes_seamless(modified, &snap, meshes);
}



fn auto_fill_chunk_weights(hm: &mut TerrainHeightmap, chunk_size: f32) {
    let res = hm.resolution;
    let step = chunk_size / (res - 1) as f32;
    if hm.layer_weights.len() != res * res {
        hm.layer_weights = vec![[255, 0, 0, 0]; res * res];
    }
    for z in 0..res {
        for x in 0..res {
            let py = hm.get(x, z);
            let hl = hm.get(x.saturating_sub(1), z);
            let hr = hm.get((x + 1).min(res - 1), z);
            let hd = hm.get(x, z.saturating_sub(1));
            let hu = hm.get(x, (z + 1).min(res - 1));
            let n = Vec3::new(hl - hr, 2.0 * step, hd - hu).normalize_or_zero();
            let slope = 1.0 - n.y;

            let w_rock = ((slope - 0.24) / 0.24).clamp(0.0, 1.0);
            let w_snow = ((py - hm.max_height * 0.45) / 25.0).clamp(0.0, 1.0) * (1.0 - w_rock);
            let w_sand = (1.0 - ((py + 2.0) / 6.0).clamp(0.0, 1.0)) * (1.0 - w_rock);
            let w_grass = (1.0 - (w_rock + w_snow + w_sand)).max(0.0);
            let sum = (w_grass + w_rock + w_snow + w_sand).max(0.0001);

            let idx = z * res + x;
            hm.layer_weights[idx] = [
                ((w_grass / sum) * 255.0) as u8,
                ((w_rock / sum) * 255.0) as u8,
                ((w_snow / sum) * 255.0) as u8,
                ((w_sand / sum) * 255.0) as u8,
            ];
        }
    }
}
