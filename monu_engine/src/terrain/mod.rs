pub mod generator;
pub mod heightmap;
pub mod importer;
use importer::{BrushStamp, GrayscaleGrid};
pub mod sculpt;
pub mod storage;
use std::path::PathBuf;
pub use heightmap::{NeighborHeights, TerrainHeightmap};
use crate::app::WorldGridRoot;
use crate::settings::LevelSettings;
use crate::world::LevelObject;
use bevy::prelude::*;
use big_space::prelude::CellCoord;
use std::collections::HashSet;

#[derive(Component)]
pub struct TerrainChunk {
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
    /// Предустановленные и импортированные трафареты кисти
    pub stamps: Vec<BrushStamp>,
    /// None = стандартная круглая кисть, Some(idx) = выбранный трафарет
    pub active_stamp: Option<usize>,
    /// Поворот трафарета в радианах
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
    CreateChunk { coord: IVec2, resolution: usize },
    CreateChunkGrid { min: IVec2, max: IVec2, resolution: usize },
    GenerateHills { seed: u32, amplitude: f32 },
    ResetFlat,
    StitchAllSeams,
    SaveAllChunks,
    LoadAllChunks,
    /// Импорт Heightmap в конкретный чанк
    ImportHeightmapToChunk {
        coord: IVec2,
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    /// Импорт большого Heightmap с автоматической нарезкой на всю сетку мира
    ImportHeightmapToWorld {
        path: PathBuf,
        min_height: f32,
        max_height: f32,
        resolution: usize,
    },
    /// Импорт новой маски-трафарета для кисти из PNG/JPG
    ImportBrushStamp {
        name: String,
        path: PathBuf,
    },
}

pub struct TerrainPlugin;

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerrainBrush>()
            .add_message::<TerrainCommand>()
            .add_systems(
                Update,
                (
                    handle_terrain_commands,
                    sculpt::update_terrain_sculpting,
                    sync_chunks_with_level_settings,
                ),
            );
    }
}

fn spawn_chunk_entity(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    root_entity: Entity,
    coord: IVec2,
    hm: TerrainHeightmap,
) {
    let mesh = meshes.add(hm.build_mesh(&NeighborHeights::default()));
    let mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.9,
        reflectance: 0.1,
        ..default()
    });

    let ent = commands
        .spawn((
            Name::new(format!("Terrain_[{}, {}]", coord.x, coord.y)),
            LevelObject,
            TerrainChunk { coord },
            hm,
            Mesh3d(mesh),
            MeshMaterial3d(mat),
            Transform::default(),
            CellCoord::new(coord.x as i64, 0, coord.y as i64),
        ))
        .id();

    commands.entity(root_entity).add_child(ent);
}

fn handle_terrain_commands(
    mut commands: Commands,
    mut reader: MessageReader<TerrainCommand>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    settings: Res<LevelSettings>,
    grid_root: Query<Entity, With<WorldGridRoot>>,
    mut chunks_q: Query<(Entity, &TerrainChunk, &mut TerrainHeightmap, &Mesh3d)>,
    mut brush: ResMut<TerrainBrush>
) {
    let Ok(root_entity) = grid_root.single() else {
        return;
    };

    for cmd in reader.read() {
        match cmd {
            TerrainCommand::ImportHeightmapToChunk {
                coord,
                path,
                min_height,
                max_height,
                resolution,
            } => match GrayscaleGrid::from_image_file(path) {
                Ok(grid) => {
                    for (ent, chunk, _, _) in &chunks_q {
                        if chunk.coord == *coord {
                            commands.entity(ent).despawn();
                        }
                    }
                    let res = resolution.max(&2);
                    let mut hm = TerrainHeightmap::new_flat(
                        *res,
                        settings.space.cell_edge_length,
                        max_height.abs().max(300.0)
                    );
                    let span = max_height - min_height;

                    for z in 0..*res {
                        for x in 0..*res {
                            let u = x as f32 / (*res - 1) as f32;
                            let v = z as f32 / (*res - 1) as f32;
                            let h = min_height + grid.sample_bilinear(u, v) * span;
                            hm.set(x, z, h);
                        }
                    }
                    spawn_chunk_entity(&mut commands, &mut meshes, &mut materials, root_entity, *coord, hm);
                    info!("Импортирован Heightmap в чанк [{}, {}]", coord.x, coord.y);
                }
                Err(err) => error!("Ошибка импорта Heightmap: {err}"),
            },

            TerrainCommand::ImportHeightmapToWorld {
                path,
                min_height,
                max_height,
                resolution,
            } => match GrayscaleGrid::from_image_file(path) {
                Ok(grid) => {
                    for (ent, _, _, _) in &chunks_q {
                        commands.entity(ent).despawn();
                    }
                    let [gx, gz] = settings.space.world_grid_size;
                    let half_x = (gx as i32) / 2;
                    let half_z = (gz as i32) / 2;
                    let res = (*resolution).max(2);
                    let span = max_height - min_height;

                    for iz in 0..gz {
                        for ix in 0..gx {
                            let coord = IVec2::new(ix as i32 - half_x, iz as i32 - half_z);
                            let mut hm = TerrainHeightmap::new_flat(
                                res,
                                settings.space.cell_edge_length,
                                max_height.abs().max(300.0)
                            );

                            for z in 0..res {
                                for x in 0..res {
                                    // Глобальные UV по всему миру [0.0 .. 1.0] — стыки чанков совпадут попиксельно!
                                    let u = (ix as f32 + x as f32 / (res - 1) as f32) / gx as f32;
                                    let v = (iz as f32 + z as f32 / (res - 1) as f32) / gz as f32;
                                    let h = min_height + grid.sample_bilinear(u, v) * span;
                                    hm.set(x, z, h);
                                }
                            }
                            spawn_chunk_entity(&mut commands, &mut meshes, &mut materials, root_entity, coord, hm);
                        }
                    }
                    info!("Импортирован мировой Heightmap на сетку {gx}x{gz}");
                }
                Err(err) => error!("Ошибка импорта мирового Heightmap: {err}"),
            },

            TerrainCommand::ImportBrushStamp { name, path } => match GrayscaleGrid::from_image_file(path) {
                Ok(mask) => {
                    brush.stamps.push(BrushStamp { name: name.clone(), mask });
                    brush.active_stamp = Some(brush.stamps.len() - 1);
                    info!("Добавлен трафарет кисти: {name}");
                }
                Err(err) => error!("Ошибка импорта маски кисти: {err}"),
            },

            TerrainCommand::CreateChunk { coord, resolution } => {
                for (ent, chunk, _, _) in &chunks_q {
                    if chunk.coord == *coord {
                        commands.entity(ent).despawn();
                    }
                }

                let mut hm = TerrainHeightmap::new_flat(
                    *resolution,
                    settings.space.cell_edge_length,
                    300.0,
                );
                generator::stitch_new_chunk_with_neighbors(*coord, &mut hm, &chunks_q);
                spawn_chunk_entity(&mut commands, &mut meshes, &mut materials, root_entity, *coord, hm);
            }

            TerrainCommand::CreateChunkGrid { min, max, resolution } => {
                for z in min.y..=max.y {
                    for x in min.x..=max.x {
                        let coord = IVec2::new(x, z);
                        if chunks_q.iter().any(|(_, c, _, _)| c.coord == coord) {
                            continue;
                        }
                        let mut hm = TerrainHeightmap::new_flat(
                            *resolution,
                            settings.space.cell_edge_length,
                            300.0,
                        );
                        generator::stitch_new_chunk_with_neighbors(coord, &mut hm, &chunks_q);
                        spawn_chunk_entity(
                            &mut commands,
                            &mut meshes,
                            &mut materials,
                            root_entity,
                            coord,
                            hm,
                        );
                    }
                }
            }

            TerrainCommand::GenerateHills { seed, amplitude } => {
                let chunk_size = settings.space.cell_edge_length;
                let mut all_coords = HashSet::new();
                for (_, chunk, mut hm, _) in &mut chunks_q {
                    generator::generate_hills(&mut hm, chunk.coord, chunk_size, *seed, *amplitude);
                    all_coords.insert(chunk.coord);
                }
                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();
                generator::rebuild_meshes_seamless(&all_coords, &snapshot, &mut meshes);
            }

            TerrainCommand::ResetFlat => {
                let mut all_coords = HashSet::new();
                for (_, chunk, mut hm, _) in &mut chunks_q {
                    hm.heights.fill(0.0);
                    all_coords.insert(chunk.coord);
                }
                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();
                generator::rebuild_meshes_seamless(&all_coords, &snapshot, &mut meshes);
            }

            TerrainCommand::StitchAllSeams => {
                let changed = generator::stitch_all_heights(&mut chunks_q);
                let snapshot: Vec<_> = chunks_q
                    .iter()
                    .map(|(_, c, hm, m)| (c.coord, &*hm, m.0.clone()))
                    .collect();
                generator::rebuild_meshes_seamless(&changed, &snapshot, &mut meshes);
            }

            TerrainCommand::SaveAllChunks => {
                let mut count = 0;
                for (_, chunk, hm, _) in &chunks_q {
                    if let Err(e) = storage::save_heightmap_binary(chunk.coord, hm) {
                        error!("Ошибка сохранения чанка [{}, {}]: {e}", chunk.coord.x, chunk.coord.y);
                    } else {
                        count += 1;
                    }
                }
                info!("Сохранено чанков ландшафта: {count}");
            }

            TerrainCommand::LoadAllChunks => {
                let Ok(loaded) = storage::load_all_heightmaps(settings.space.cell_edge_length) else {
                    warn!("Не удалось прочитать папку ландшафта");
                    continue;
                };
                for (ent, _, _, _) in &chunks_q {
                    commands.entity(ent).despawn();
                }
                let count = loaded.len();
                for (coord, hm) in loaded {
                    spawn_chunk_entity(&mut commands, &mut meshes, &mut materials, root_entity, coord, hm);
                }
                info!("Загружено чанков ландшафта: {count}");
            }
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
    let mut resized = HashSet::new();
    for (chunk, mut hm, _) in &mut chunks_q {
        if (hm.size_meters - target_size).abs() > f32::EPSILON {
            hm.size_meters = target_size;
            resized.insert(chunk.coord);
        }
    }

    if !resized.is_empty() {
        let snapshot: Vec<_> = chunks_q
            .iter()
            .map(|(c, hm, m)| (c.coord, &*hm, m.0.clone()))
            .collect();
        generator::rebuild_meshes_seamless(&resized, &snapshot, &mut meshes);
    }
}
