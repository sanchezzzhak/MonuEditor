
pub mod generator;
pub mod heightmap;
pub mod importer;
pub mod root;
pub mod storage;

pub use heightmap::{NeighborHeights, TerrainHeightmap};
pub use root::{spawn_terrain_root, TerrainId, TerrainRoot, TerrainSettings};

use crate::engine::scene::SceneDirtyState;
use crate::project::ProjectPaths;
use crate::settings::LevelSettings;
use crate::tasks::BackgroundTasks;
use crate::world::{LevelObject, ManuallyHidden};

use bevy::prelude::*;
use bevy::tasks::{block_on, futures_lite::future, AsyncComputeTaskPool, Task};
use big_space::prelude::CellCoord;
use importer::{BrushStamp, GrayscaleGrid};
use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;

pub const AREA_SIZE_CHUNKS: i32 = 4;

/// Маркер чанка, чья геометрия (высоты или дыры) была изменена и требует сохранения на диск.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct DirtyChunk;

#[derive(Message, Debug, Clone)]
pub enum TerrainManagerCommand {
    Create {
        name: String,
    },
    Select {
        id: TerrainId,
    },
    Rename {
        id: TerrainId,
        name: String,
    },
    Delete {
        id: TerrainId,
    },
    SetVisibility {
        id: TerrainId,
        visible: bool,
    },
    UpdateSettings {
        id: TerrainId,
        settings: TerrainSettings,
    },
}

/// Общий материал, используемый при создании Terrain-чанков.
#[derive(Resource)]
pub struct TerrainMaterial(pub Handle<StandardMaterial>);

#[derive(Resource, Default)]
struct ChunkSpawnQueue {
    items: VecDeque<(TerrainId, IVec2, TerrainHeightmap)>,
    active_task_id: Option<u64>,
    total_count: usize,
    pending_dirty: bool,
}

#[derive(Component)]
struct PendingImportTask {
    task_id: u64,
    terrain_id: TerrainId,
    task: Task<Result<Vec<(IVec2, TerrainHeightmap)>, String>>,
    replace_all: bool,
}

#[derive(Component)]
pub struct TerrainChunk {
    pub terrain_id: TerrainId,
    pub coord: IVec2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerrainBrushMode {
    Raise,
    Lower,
    Smooth,
    Flatten,
}

#[derive(Resource, Debug, Clone)]
pub struct TerrainBrush {
    pub enabled: bool,
    pub mode: TerrainBrushMode,
    pub radius: f32,
    pub strength: f32,
    pub falloff: f32,
    pub target_height: f32,
    pub pointer_over_ui: bool,
    pub stamps: Vec<BrushStamp>,
    pub active_stamp: Option<usize>,
    pub stamp_rotation: f32,
}

impl Default for TerrainBrush {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: TerrainBrushMode::Raise,
            radius: 35.0,
            strength: 20.0,
            falloff: 1.0,
            target_height: 0.0,
            pointer_over_ui: false,
            stamps: BrushStamp::builtin_presets(),
            active_stamp: None,
            stamp_rotation: 0.0,
        }
    }
}

impl TerrainBrush {
    #[inline]
    pub fn evaluate_falloff(&self, norm_dist: f32) -> f32 {
        let d = norm_dist.clamp(0.0, 1.0);
        (0.5 * (1.0 + (d * std::f32::consts::PI).cos())).powf(self.falloff)
    }
}

#[derive(Message, Debug, Clone)]
pub enum TerrainCommand {
    CreateChunk {
        coord: IVec2,
        resolution: usize,
    },
    CreateChunkGrid {
        min: IVec2,
        max: IVec2,
        resolution: usize,
    },
    GenerateHills {
        seed: u32,
        amplitude: f32,
    },
    ResetFlat,
    StitchAllSeams,
    SaveAllChunks,
    LoadAllChunks,
    ImportHeightmapToChunk {
        coord: IVec2,
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    ImportHeightmapToWorld {
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    ImportBrushStamp {
        name: String,
        path: PathBuf,
    },
    ToggleAreaVisibility(IVec2),
    DeleteArea(IVec2),
    ToggleLandscapeVisibility,
    DeleteLandscape,
    AutoPaintLayers,
    ClearLayerWeights,
}

/// Runtime-системы Terrain, необходимые и редактору, и игре.
pub struct TerrainRuntimePlugin;

impl Plugin for TerrainRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_terrain_material)
            .add_systems(
                Update,
                (
                    sync_chunks_with_level_settings,
                    root::apply_terrain_global_y,
                    root::sync_terrain_visibility,
                ),
            );
    }
}

/// Инструменты и команды редактирования Terrain.
/// Подключаются только в редакторе.
pub struct TerrainEditorPlugin;

impl Plugin for TerrainEditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerrainBrush>()
            .init_resource::<ActiveTerrain>()
            .init_resource::<ChunkSpawnQueue>()
            .add_message::<TerrainCommand>()
            .add_message::<TerrainManagerCommand>()
            .add_systems(
                Update,
                (
                    handle_terrain_manager_commands,
                    handle_terrain_commands,
                    poll_terrain_import_tasks,
                    process_chunk_spawn_queue,
                )
                .chain(),
            );
    }
}

fn setup_terrain_material(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.1,
        ..default()
    });

    commands.insert_resource(TerrainMaterial(mat));
}


pub fn spawn_chunk_entity(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: Handle<StandardMaterial>,
    root_entity: Entity,
    terrain_id: TerrainId,
    coord: IVec2,
    hm: TerrainHeightmap,
) -> Result<Entity, String> {
    hm.validate().map_err(|err| {
        format!(
            "Некорректный Terrain {:?}, чанк [{}, {}]: {}",
            terrain_id, coord.x, coord.y, err
        )
    })?;

    let mesh = meshes.add(hm.build_mesh(&NeighborHeights::default()));

    let ent = commands
        .spawn((
            Name::new(format!("Terrain_[{}, {}]", coord.x, coord.y)),
            LevelObject,
            TerrainChunk { terrain_id, coord },
            hm,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::default(),
            Visibility::default(),
            CellCoord::new(coord.x as i64, 0, coord.y as i64),
            crate::materials::AssignedMaterial {
                instance_name: "MI_OpenWorldLandscape".into(),
            },
        ))
        .id();

    commands.entity(root_entity).add_child(ent);
    Ok(ent)
}

#[inline]
pub fn chunk_to_area(coord: IVec2) -> IVec2 {
    IVec2::new(
        coord.x.div_euclid(AREA_SIZE_CHUNKS),
        coord.y.div_euclid(AREA_SIZE_CHUNKS),
    )
}

fn handle_terrain_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut history: ResMut<crate::history::EditorHistory>,
    active_terrain: Res<ActiveTerrain>,
    shared_mat: Option<Res<TerrainMaterial>>,
    settings: Res<LevelSettings>,
    mut brush: ResMut<TerrainBrush>,
    terrain_roots: Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    project_paths: Res<ProjectPaths>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    hidden_q: Query<(), With<ManuallyHidden>>,
    bg_tasks: Res<BackgroundTasks>,
    mut dirty_state: ResMut<SceneDirtyState>,
) {
    let Some(terrain_id) = active_terrain.id else {
        return;
    };

    let Some((root_entity, terrain_settings)) = terrain_roots
        .iter()
        .find(|(_, root, _)| root.id == terrain_id)
        .map(|(entity, _, terrain_settings)| (entity, terrain_settings.clone()))
        else {
            warn!(
                "Не найден TerrainRoot для активного Terrain {:?}",
                terrain_id
            );
            return;
        };

    if let Err(err) = terrain_settings.validate() {
        error!("Настройки Terrain некорректны: {err}");
        return;
    }

    let Some(shared_mat) = shared_mat else {
        return;
    };

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::ImportHeightmapToChunk {
                coord,
                path,
                min_height,
                max_height,
                resolution: _,
            } => {
                let path = path.clone();
                let coord = *coord;
                let min_h = *min_height;
                let max_h = *max_height;

                if let Err(err) = validate_heightmap_import_params(
                    min_h,
                    max_h,
                    settings.space.cell_edge_length,
                ) {
                    log::error!("Импорт Heightmap отменён: {err}");
                    continue;
                }


                let res = terrain_settings.chunk_resolution.max(2);
                let terrain_max_height = terrain_settings
                    .max_height
                    .max(min_h.abs())
                    .max(max_h.abs());

                let cell_size = settings.space.cell_edge_length;

                let task_id = bg_tasks.start(format!(
                    "Импорт чанка [{}, {}]",
                    coord.x, coord.y
                ));
                let tasks_clone = bg_tasks.clone();

                let task = AsyncComputeTaskPool::get().spawn(async move {
                    tasks_clone.update(task_id, 0.15, "Чтение файла Heightmap...");
                    let grid = GrayscaleGrid::from_image_file(&path)?;

                    tasks_clone.update(task_id, 0.55, "Построение сетки высот...");
                    let mut hm =
                        TerrainHeightmap::try_new_flat(res, cell_size, terrain_max_height)?;

                    let span = max_h - min_h;

                    for z in 0..res {
                        for x in 0..res {
                            let u = x as f32 / (res - 1) as f32;
                            let v = z as f32 / (res - 1) as f32;

                            hm.set(x, z, min_h + grid.sample_bilinear(u, v) * span);
                        }
                    }

                    tasks_clone.update(
                        task_id,
                        0.80,
                        "Подготовка к загрузке в GPU...",
                    );

                    Ok(vec![(coord, hm)])
                });

                commands.spawn(PendingImportTask {
                    task_id,
                    terrain_id,
                    task,
                    replace_all: false,
                });
            }

            TerrainCommand::ImportHeightmapToWorld {
                path,
                min_height,
                max_height,
                resolution: _,
            } => {
                let path = path.clone();
                let min_h = *min_height;
                let max_h = *max_height;
                
                if let Err(err) = validate_heightmap_import_params(
                    min_h,
                    max_h,
                    settings.space.cell_edge_length,
                ) {
                    log::error!("Импорт Heightmap отменён: {err}");
                    continue;
                }
                
                let cell_size = settings.space.cell_edge_length;
                let [gx, gz] = settings.space.world_grid_size;

                if gx == 0 || gz == 0 {
                    log::error!("Импорт Heightmap отменён: размер World Grid равен нулю");
                    continue;
                }

                if gx > i32::MAX as u32 || gz > i32::MAX as u32 {
                    log::error!(
                        "Импорт Heightmap отменён: размеры World Grid превышают допустимый диапазон координат"
                    );
                    continue;
                }

                let Some(total_chunks) = gx.checked_mul(gz) else {
                    log::error!("Импорт Heightmap отменён: переполнение размера World Grid");
                    continue;
                };

                let requested_res = terrain_settings.chunk_resolution.max(2);

                let adaptive_res = if total_chunks > 1024 {
                    33
                } else if total_chunks > 256 {
                    65
                } else {
                    requested_res
                };

                let task_id = bg_tasks.start(format!("Импорт карты мира ({gx}×{gz})"));
                let tasks_clone = bg_tasks.clone();

                let task = AsyncComputeTaskPool::get().spawn(async move {
                    tasks_clone.update(task_id, 0.05, "Декодирование изображения...");
                    let grid = GrayscaleGrid::from_image_file(&path)?;

                    let half_x = (gx as i32) / 2;
                    let half_z = (gz as i32) / 2;
                    let span = max_h - min_h;
                    let total = total_chunks.max(1) as f32;
                    let mut result = Vec::with_capacity(total_chunks as usize);

                    for iz in 0..gz {
                        for ix in 0..gx {
                            let idx = iz * gx + ix;

                            if idx % 32 == 0 || idx + 1 == total_chunks {
                                let p = 0.15 + 0.65 * (idx as f32 / total);

                                tasks_clone.update(
                                    task_id,
                                    p,
                                    format!(
                                        "Нарезка чанков: {}/{}",
                                        idx + 1,
                                        total_chunks
                                    ),
                                );
                            }

                            let coord = IVec2::new(
                                ix as i32 - half_x,
                                iz as i32 - half_z,
                            );

                            let terrain_max_height = terrain_settings
                                .max_height
                                .max(min_h.abs())
                                .max(max_h.abs());

                            let mut hm = TerrainHeightmap::try_new_flat(
                                adaptive_res,
                                cell_size,
                                terrain_max_height,
                            )?;

                            for z in 0..adaptive_res {
                                for x in 0..adaptive_res {
                                    let u = (
                                        ix as f32
                                        + x as f32 / (adaptive_res - 1) as f32
                                    ) / gx as f32;

                                    let v = (
                                        iz as f32
                                        + z as f32 / (adaptive_res - 1) as f32
                                    ) / gz as f32;

                                    hm.set(
                                        x,
                                        z,
                                        min_h + grid.sample_bilinear(u, v) * span,
                                    );
                                }
                            }

                            result.push((coord, hm));
                        }
                    }

                    Ok(result)
                });

                commands.spawn(PendingImportTask {
                    task_id,
                    terrain_id,
                    task,
                    replace_all: true,
                });
            }

            TerrainCommand::ImportBrushStamp { name, path } => {
                match GrayscaleGrid::from_image_file(path) {
                    Ok(mask) => {
                        brush.stamps.push(BrushStamp {
                            name: name.clone(),
                            mask,
                        });

                        brush.active_stamp = Some(brush.stamps.len() - 1);
                        info!("Добавлен трафарет кисти: {name}");
                    }
                    Err(err) => error!("Ошибка импорта маски кисти: {err}"),
                }
            }

            TerrainCommand::CreateChunk {
                coord,
                resolution: _,
            } => {
                let mut hm = match TerrainHeightmap::try_new_flat(
                    terrain_settings.chunk_resolution.max(2),
                    settings.space.cell_edge_length,
                    terrain_settings.max_height.max(1.0),
                ) {
                    Ok(hm) => hm,
                    Err(err) => {
                        error!("Не удалось создать Heightmap: {err}");
                        continue;
                    }
                };

                generator::stitch_new_chunk_with_neighbors(
                    terrain_id,
                    *coord,
                    &mut hm,
                    &chunks_q,
                );

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id == terrain_id && chunk.coord == *coord {
                        commands.entity(ent).despawn();
                    }
                }

                let ent = match spawn_chunk_entity(
                    &mut commands,
                    &mut meshes,
                    shared_mat.0.clone(),
                    root_entity,
                    terrain_id,
                    *coord,
                    hm,
                ) {
                    Ok(ent) => ent,
                    Err(err) => {
                        error!("{err}");
                        continue;
                    }
                };

                commands.entity(ent).insert(DirtyChunk);
                dirty_state.mark_dirty();
            }

            TerrainCommand::CreateChunkGrid {
                min,
                max,
                resolution: _,
            } => {
                let mut spawned_any = false;

                for z in min.y..=max.y {
                    for x in min.x..=max.x {
                        let coord = IVec2::new(x, z);

                        if chunks_q.iter().any(|(_, c, _, _)| {
                            c.terrain_id == terrain_id && c.coord == coord
                        }) {
                            continue;
                        }

                        let mut hm = match TerrainHeightmap::try_new_flat(
                            terrain_settings.chunk_resolution.max(2),
                            settings.space.cell_edge_length,
                            terrain_settings.max_height.max(1.0),
                        ) {
                            Ok(hm) => hm,
                            Err(err) => {
                                error!("Не удалось создать Heightmap для чанка {:?}: {err}", coord);
                                continue;
                            }
                        };

                        generator::stitch_new_chunk_with_neighbors(
                            terrain_id,
                            coord,
                            &mut hm,
                            &chunks_q,
                        );

                        let ent = match spawn_chunk_entity(
                            &mut commands,
                            &mut meshes,
                            shared_mat.0.clone(),
                            root_entity,
                            terrain_id,
                            coord,
                            hm,
                        ) {
                            Ok(ent) => ent,
                            Err(err) => {
                                error!("{err}");
                                continue;
                            }
                        };

                        commands.entity(ent).insert(DirtyChunk);
                        spawned_any = true;
                    }
                }

                if spawned_any {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::GenerateHills { .. } => {
                history.begin_heights(
                    terrain_id,
                    "Generate Hills",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let chunk_size = settings.space.cell_edge_length;
                let mut all_coords = HashSet::new();

                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }

                    generator::generate_hills(
                        &mut hm,
                        chunk.coord,
                        chunk_size,
                        terrain_settings.generation_seed,
                        terrain_settings.generation_amplitude,
                    );

                    all_coords.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                    .map(|(_, c, hm, m)| {
                        (c.coord, &*hm, m.0.clone())
                    })
                    .collect();

                generator::rebuild_meshes_seamless(
                    &all_coords,
                    &snapshot,
                    &mut meshes,
                );

                if history.commit_heights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                ) {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::ResetFlat => {
                history.begin_heights(
                    terrain_id,
                    "Reset Terrain Flat",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let mut all_coords = HashSet::new();

                for (ent, chunk, mut hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }

                    hm.heights.fill(0.0);
                    all_coords.insert(chunk.coord);
                    commands.entity(ent).insert(DirtyChunk);
                }

                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                    .map(|(_, c, hm, m)| {
                        (c.coord, &*hm, m.0.clone())
                    })
                    .collect();

                generator::rebuild_meshes_seamless(
                    &all_coords,
                    &snapshot,
                    &mut meshes,
                );

                if history.commit_heights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                ) {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::StitchAllSeams => {
                history.begin_heights(
                    terrain_id,
                    "Stitch Seams",
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                );

                let changed = generator::stitch_all_heights(
                    terrain_id,
                    &mut chunks_q,
                );

                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .filter(|(_, c, _, _)| c.terrain_id == terrain_id)
                    .map(|(_, c, hm, m)| {
                        (c.coord, &*hm, m.0.clone())
                    })
                    .collect();

                generator::rebuild_meshes_seamless(
                    &changed,
                    &snapshot,
                    &mut meshes,
                );

                if history.commit_heights(
                    terrain_id,
                    chunks_q.iter().filter_map(|(_, c, hm, _)| {
                        (c.terrain_id == terrain_id).then_some((c.coord, hm))
                    }),
                ) {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::SaveAllChunks => {
                if !project_paths.active {
                    warn!("Сначала открой или создай проект");
                    continue;
                }

                let terrain_dir =
                    storage::terrain_directory(&project_paths.terrain_dir, terrain_id);

                let mut saved = 0usize;
                let mut failed = 0usize;

                for (entity, chunk, hm, _) in &mut chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }

                    match storage::save_heightmap_binary(
                        &terrain_dir,
                        chunk.coord,
                        hm,
                    ) {
                        Ok(()) => {
                            commands.entity(entity).remove::<DirtyChunk>();
                            saved += 1;
                        }
                        Err(err) => {
                            failed += 1;

                            error!(
                                "Ошибка сохранения чанка [{}, {}]: {}",
                                chunk.coord.x,
                                chunk.coord.y,
                                err
                            );
                        }
                    }
                }

                info!(
                    "Terrain {:?}: сохранено {}, ошибок {}",
                    terrain_id,
                    saved,
                    failed
                );
            }

            TerrainCommand::LoadAllChunks => {
                if !project_paths.active {
                    warn!("Сначала открой или создай проект");
                    continue;
                }

                let terrain_dir =
                    storage::terrain_directory(&project_paths.terrain_dir, terrain_id);

                let Ok(loaded) = storage::load_all_heightmaps(
                    &terrain_dir,
                    settings.space.cell_edge_length,
                ) else {
                    warn!(
                        "Не удалось прочитать папку Terrain: {:?}",
                        terrain_dir
                    );
                    continue;
                };

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id == terrain_id {
                        commands.entity(ent).despawn();
                    }
                }

                let count = loaded.len();

                for (coord, hm) in loaded {
                    if let Err(err) = spawn_chunk_entity(
                        &mut commands,
                        &mut meshes,
                        shared_mat.0.clone(),
                        root_entity,
                        terrain_id,
                        coord,
                        hm,
                    ) {
                        error!("Ошибка загрузки чанка: {err}");
                    }
                }

                info!(
                    "Загружено чанков Terrain {:?}: {count}",
                    terrain_id
                );
            }

            TerrainCommand::ToggleAreaVisibility(area_coord) => {
                let any_visible = chunks_q.iter().any(|(ent, c, _, _)| {
                    c.terrain_id == terrain_id
                    && chunk_to_area(c.coord) == *area_coord
                    && !hidden_q.contains(ent)
                });

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id != terrain_id
                        || chunk_to_area(chunk.coord) != *area_coord
                    {
                        continue;
                    }

                    if any_visible {
                        commands.entity(ent).insert(ManuallyHidden);
                    } else {
                        commands.entity(ent).remove::<ManuallyHidden>();
                    }
                }
            }

            TerrainCommand::DeleteArea(area_coord) => {
                if project_paths.active {
                    let terrain_dir =
                        storage::terrain_directory(&project_paths.terrain_dir, terrain_id);

                    match storage::delete_heightmaps_in_area(
                        &terrain_dir,
                        *area_coord,
                        AREA_SIZE_CHUNKS,
                    ) {
                        Ok(count) => {
                            info!(
                                "Удалено файлов чанков в области {:?}: {}",
                                area_coord,
                                count
                            );
                        }
                        Err(err) => {
                            error!("Не удалось удалить файлы области {:?}: {}", area_coord, err);
                            continue;
                        }
                    }
                }

                let mut deleted_any = false;

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id != terrain_id
                        || chunk_to_area(chunk.coord) != *area_coord
                    {
                        continue;
                    }

                    commands.entity(ent).despawn();
                    deleted_any = true;
                }

                if deleted_any {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::ToggleLandscapeVisibility => {
                let any_visible = chunks_q.iter().any(|(ent, c, _, _)| {
                    c.terrain_id == terrain_id && !hidden_q.contains(ent)
                });

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }

                    if any_visible {
                        commands.entity(ent).insert(ManuallyHidden);
                        } else {
                        commands.entity(ent).remove::<ManuallyHidden>();
                    }
                }
            }

            TerrainCommand::DeleteLandscape => {
                if project_paths.active {
                    let terrain_dir =
                        storage::terrain_directory(&project_paths.terrain_dir, terrain_id);

                    match storage::delete_all_heightmaps(&terrain_dir) {
                        Ok(count) => {
                            info!("Удалено файлов чанков Terrain {:?}: {}", terrain_id, count);
                        }
                        Err(err) => {
                            error!("Не удалось удалить файлы Terrain {:?}: {}", terrain_id, err);
                            continue;
                        }
                    }
                }

                let mut deleted_any = false;

                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.terrain_id != terrain_id {
                        continue;
                    }

                    commands.entity(ent).despawn();
                    deleted_any = true;
                }

                if deleted_any {
                    dirty_state.mark_dirty();
                }
            }

            TerrainCommand::AutoPaintLayers | TerrainCommand::ClearLayerWeights => {}
        }
    }
}

fn sync_chunks_with_level_settings(
    settings: Res<LevelSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut chunks_q: Query<(&TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
) {
    if !settings.is_changed() {
        return;
    }

    let target_size = settings.space.cell_edge_length;

    let mut resized: std::collections::HashMap<TerrainId, HashSet<IVec2>> =
        std::collections::HashMap::new();

    for (chunk, mut hm, _) in &mut chunks_q {
        if (hm.size_meters - target_size).abs() > f32::EPSILON {
            hm.size_meters = target_size;

            resized
                .entry(chunk.terrain_id)
                .or_default()
                .insert(chunk.coord);
        }
    }

    for (terrain_id, coords) in resized {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .filter(|(c, _, _)| c.terrain_id == terrain_id)
            .map(|(c, hm, m)| {
                (c.coord, &*hm, m.0.clone())
            })
            .collect();

        generator::rebuild_meshes_seamless(
            &coords,
            &snapshot,
            &mut meshes,
        );
    }
}

fn poll_terrain_import_tasks(
    mut commands: Commands,
    chunks_q: Query<(Entity, &TerrainChunk)>,
    mut tasks_q: Query<(Entity, &mut PendingImportTask)>,
    mut spawn_queue: ResMut<ChunkSpawnQueue>,
    bg_tasks: Res<BackgroundTasks>,
) {
    for (task_ent, mut pending) in &mut tasks_q {
        if let Some(result) = block_on(future::poll_once(&mut pending.task)) {
            commands.entity(task_ent).despawn();

            match result {
                Ok(new_chunks) => {
                    let mut changed = !new_chunks.is_empty();

                    if pending.replace_all {
                        if let Some(old_id) = spawn_queue.active_task_id.take() {
                            bg_tasks.finish(old_id);
                        }

                        spawn_queue
                            .items
                            .retain(|(id, _, _)| *id != pending.terrain_id);

                        for (ent, chunk) in &chunks_q {
                            if chunk.terrain_id == pending.terrain_id {
                                commands.entity(ent).despawn();
                                changed = true;
                            }
                        }
                    } else {
                        for (coord, _) in &new_chunks {
                            for (ent, chunk) in &chunks_q {
                                if chunk.terrain_id == pending.terrain_id
                                    && chunk.coord == *coord
                                {
                                    commands.entity(ent).despawn();
                                    changed = true;
                                }
                            }
                        }
                    }

                    let count = new_chunks.len();

                    spawn_queue.items.extend(
                        new_chunks
                            .into_iter()
                            .map(|(coord, hm)| (pending.terrain_id, coord, hm)),
                    );

                    spawn_queue.active_task_id = Some(pending.task_id);
                    spawn_queue.total_count = spawn_queue.items.len();

                    spawn_queue.pending_dirty |= changed;

                    bg_tasks.update(
                        pending.task_id,
                        0.80,
                        format!("Загрузка в GPU: 0/{count}"),
                    );
                }

                Err(err) => {
                    bg_tasks.finish(pending.task_id);
                    error!("Ошибка импорта: {err}");
                }
            }
        }
    }
}

fn process_chunk_spawn_queue(
    mut commands: Commands,
    mut queue: ResMut<ChunkSpawnQueue>,
    mut meshes: ResMut<Assets<Mesh>>,
    shared_mat: Option<Res<TerrainMaterial>>,
    terrain_roots: Query<(Entity, &TerrainRoot)>,
    bg_tasks: Res<BackgroundTasks>,
    mut dirty_state: ResMut<SceneDirtyState>,
) {
    if !queue.items.is_empty() {
        let Some(mat) = shared_mat else {
            return;
        };

        for _ in 0..64 {
            let Some((terrain_id, coord, hm)) = queue.items.pop_front() else {
                break;
            };

            let Some(root_entity) = terrain_roots
                .iter()
                .find(|(_, root)| root.id == terrain_id)
                .map(|(entity, _)| entity)
                else {
                    error!("Не найден TerrainRoot для Terrain {:?}", terrain_id);
                    continue;
                };

            let ent = match spawn_chunk_entity(
                &mut commands,
                &mut meshes,
                mat.0.clone(),
                root_entity,
                terrain_id,
                coord,
                hm,
            ) {
                Ok(ent) => ent,
                Err(err) => {
                    error!("Ошибка создания чанка после импорта: {err}");
                    continue;
                }
            };

            commands.entity(ent).insert(DirtyChunk);
        }
    }

    let remaining = queue.items.len();

    if remaining == 0 {
        if let Some(task_id) = queue.active_task_id.take() {
            bg_tasks.finish(task_id);
        }

        queue.total_count = 0;

        if queue.pending_dirty {
            dirty_state.mark_dirty();
            queue.pending_dirty = false;
        }
    } else if let Some(task_id) = queue.active_task_id {
        let total = queue.total_count.max(1);
        let done = total.saturating_sub(remaining);
        let p = 0.80 + 0.20 * (done as f32 / total as f32);

        bg_tasks.update(
            task_id,
            p,
            format!("Загрузка в GPU: {done}/{total}"),
        );
    }
}

fn handle_terrain_manager_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainManagerCommand>,
    mut active: ResMut<ActiveTerrain>,
    settings: Res<LevelSettings>,
    project_paths: Res<crate::project::ProjectPaths>,
    mut stream_state: ResMut<crate::project::WorldStreamState>,
    mut spawn_queue: ResMut<ChunkSpawnQueue>,
    mut import_tasks: Query<(Entity, &PendingImportTask)>,
    bg_tasks: Res<BackgroundTasks>,
    grid_root: Query<Entity, With<crate::world::WorldGridRoot>>,
    mut roots: Query<(Entity, &mut TerrainRoot, &mut Name, &mut TerrainSettings)>,
    chunks: Query<(Entity, &TerrainChunk)>,
    mut dirty_state: ResMut<SceneDirtyState>,
) {
    for command in reader.read() {
        match command {
            TerrainManagerCommand::SetVisibility { id, visible } => {
                if let Some((_, mut root, _, _)) =
                    roots.iter_mut().find(|(_, root, _, _)| root.id == *id)
                {
                    if root.visible != *visible {
                        root.visible = *visible;
                        dirty_state.mark_dirty();
                    }
                }
            }

            TerrainManagerCommand::UpdateSettings { id, settings } => {
                if let Err(err) = settings.validate() {
                    log::error!(
                        "Настройки Terrain {:?} отклонены: {}",
                        id,
                        err
                    );
                    continue;
                }

                if let Some((_, _, _, mut terrain_settings)) =
                    roots.iter_mut().find(|(_, root, _, _)| root.id == *id)
                {
                    let changed =
                        terrain_settings.chunk_resolution != settings.chunk_resolution
                            || terrain_settings.max_height != settings.max_height
                            || terrain_settings.generation_seed != settings.generation_seed
                            || terrain_settings.generation_amplitude
                                != settings.generation_amplitude
                            || terrain_settings.global_y != settings.global_y;

                    if changed {
                        *terrain_settings = settings.clone();
                        dirty_state.mark_dirty();

                        info!("Обновлены настройки Terrain {:?}", id);
                    }
                }
            }

            TerrainManagerCommand::Create { name } => {
                let Ok(parent) = grid_root.single() else {
                    warn!("WorldGridRoot не найден");
                    continue;
                };

                let next_id = roots
                    .iter_mut()
                    .map(|(_, root, _, _)| root.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                let id = TerrainId(next_id);

                let clean_name = if name.trim().is_empty() {
                    format!("Terrain_{:03}", next_id)
                } else {
                    name.trim().to_string()
                };

                spawn_terrain_root(
                    &mut commands,
                    parent,
                    id,
                    clean_name,
                    settings.space.cell_edge_length,
                    settings.space.switching_threshold,
                );

                active.select(id);
                dirty_state.mark_dirty();

                info!("Создан Terrain {:?}", id);
            }

            TerrainManagerCommand::Select { id } => {
                if roots.iter_mut().any(|(_, root, _, _)| root.id == *id) {
                    active.select(*id);
                }
            }

            TerrainManagerCommand::Rename { id, name } => {
                let clean_name = name.trim();

                if clean_name.is_empty() {
                    continue;
                }

                for (_, mut root, mut entity_name, _) in roots.iter_mut() {
                    if root.id == *id {
                        if root.name != clean_name {
                            root.name = clean_name.to_string();
                            *entity_name = Name::new(clean_name.to_string());
                            dirty_state.mark_dirty();
                        }

                        break;
                    }
                }
            }

            TerrainManagerCommand::Delete { id } => {
                let root_entity = roots
                    .iter_mut()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, _, _)| entity);

                let Some(root_entity) = root_entity else {
                    continue;
                };

                // Удаляем незавершённые импорты этого Terrain.
                for (task_entity, pending) in &mut import_tasks {
                    if pending.terrain_id == *id {
                        bg_tasks.finish(pending.task_id);
                        commands.entity(task_entity).despawn();
                    }
                }

                // Удаляем загруженные чанки этого Terrain.
                for (entity, chunk) in &chunks {
                    if chunk.terrain_id == *id {
                        commands.entity(entity).despawn();
                    }
                }

                // Удаляем ожидающие чанки из очереди GPU.
                spawn_queue
                    .items
                    .retain(|(terrain_id, _, _)| terrain_id != id);

                if spawn_queue.items.is_empty() {
                    if let Some(task_id) = spawn_queue.active_task_id.take() {
                        bg_tasks.finish(task_id);
                    }

                    spawn_queue.total_count = 0;
                    spawn_queue.pending_dirty = false;
                }

                // Удаляем данные из состояния стриминга.
                stream_state.available_chunks.remove(id);

                stream_state
                    .pending_chunks
                    .retain(|(terrain_id, _)| terrain_id != id);

                // Удаляем папку Terrain из проекта.
                if project_paths.active {
                    let terrain_dir =
                        storage::terrain_directory(&project_paths.terrain_dir, *id);

                    if terrain_dir.exists() {
                        if let Err(err) = std::fs::remove_dir_all(&terrain_dir) {
                            error!(
                                "Не удалось удалить папку Terrain {:?}: {}",
                                terrain_dir,
                                err
                            );
                        }
                    }
                }

                // Удаляем сам TerrainRoot.
                commands.entity(root_entity).despawn();
                dirty_state.mark_dirty();

                // Если удалили активный Terrain — выбираем другой.
                if active.id == Some(*id) {
                    active.id = roots
                        .iter_mut()
                        .filter(|(_, root, _, _)| root.id != *id)
                        .map(|(_, root, _, _)| root.id)
                        .min_by_key(|terrain_id| terrain_id.0);
                }

                info!("Удалён Terrain {:?}", id);
            }
        }
    }
}

fn validate_heightmap_import_params(
    min_height: f32,
    max_height: f32,
    cell_size: f32,
) -> Result<(), String> {
    if !min_height.is_finite() || !max_height.is_finite() {
        return Err("Границы высоты должны быть конечными числами".into());
    }

    if min_height > max_height {
        return Err("Минимальная высота не может быть больше максимальной".into());
    }

    if !cell_size.is_finite() || cell_size <= 0.0 {
        return Err("Некорректный размер чанка".into());
    }

    Ok(())
}
