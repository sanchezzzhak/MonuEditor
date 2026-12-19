use bevy::prelude::*;
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
};

use crate::engine::terrain::importer::{
    TerrainImportRequest,
    TerrainImportTarget,
};
use crate::editor::sculpting::ActiveTerrain;
use crate::engine::core::world::WorldGridRoot;
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::{
    spawn_terrain_root,
    TerrainId,
    TerrainRoot,
    TerrainSettings,
};
use crate::engine::terrain::{
    generator,
    spawn_chunk_entity,
    TerrainChunk,
    TerrainHeightmap,
    TerrainMaterial,
};

/// Очередь создания чанков редактора.
/// Не является частью runtime-движка.
#[derive(Resource, Default)]
pub struct TerrainChunkCreationQueue {
    items: VecDeque<QueuedTerrainChunk>,
    pending: HashSet<(TerrainId, IVec2)>,
}

struct QueuedTerrainChunk {
    terrain_id: TerrainId,
    coord: IVec2,
    generate_hills: bool,
}

impl TerrainChunkCreationQueue {
    fn enqueue(
        &mut self,
        terrain_id: TerrainId,
        coord: IVec2,
        generate_hills: bool,
    ) {
        if self.pending.insert((terrain_id, coord)) {
            self.items.push_back(QueuedTerrainChunk {
                terrain_id,
                coord,
                generate_hills,
            });
        }
    }
}

#[derive(Resource, Default)]
pub struct TerrainSeamRebuildQueue {
    pending: Vec<(TerrainId, IVec2)>,
}

#[derive(Message, Debug, Clone)]
pub enum TerrainManagerCommand {
    Create { name: String },
    Select { id: TerrainId },
    Rename { id: TerrainId, name: String },
    Delete { id: TerrainId },
    SetVisibility { id: TerrainId, visible: bool },
    UpdateSettings {id: TerrainId, settings: TerrainSettings},
    CreateChunk {
        id: TerrainId,
        coord: IVec2,
        generate_hills: bool,
    },
    CreateGrid {
        id: TerrainId,
        min: IVec2,
        size: UVec2,
        generate_hills: bool,
    },
    ImportHeightmapToChunk {
        id: TerrainId,
        coord: IVec2,
        path: PathBuf,
        min_height: f32,
        max_height: f32,
    },
    AutoPaintLayers { id: TerrainId },
    ClearLayerWeights { id: TerrainId },
    ImportHeightmapToWorld {
        id: TerrainId,
        path: PathBuf,
        min_height: f32,
        max_height: f32,
    },
}

/// Выполняет команды управления ландшафтами редактора.
pub fn handle_terrain_manager_commands(
    mut commands: Commands,
    mut messages: MessageReader<TerrainManagerCommand>,
    mut roots: Query<(
        Entity,
        &mut TerrainRoot,
        &mut TerrainSettings,
        &mut Name,
    )>,
    world_roots: Query<Entity, With<WorldGridRoot>>,
    settings: Res<LevelSettings>,
    mut active: ResMut<ActiveTerrain>,
    chunks: Query<&TerrainChunk>,
    mut creation_queue: ResMut<TerrainChunkCreationQueue>,
    mut import_requests: MessageWriter<TerrainImportRequest>,
) {
    for message in messages.read() {
        match message {

            TerrainManagerCommand::ImportHeightmapToChunk {
                id,
                coord,
                path,
                min_height,
                max_height,
            } => {
                if !roots.iter().any(|(_, root, _, _)| root.id == *id) {
                    warn!("Terrain {:?} не найден", id);
                    continue;
                }

                import_requests.write(TerrainImportRequest {
                    terrain_id: *id,
                    target: TerrainImportTarget::Chunk { coord: *coord },
                    path: path.clone(),
                    min_height: *min_height,
                    max_height: *max_height,
                });
            }

            TerrainManagerCommand::ImportHeightmapToWorld {
                id,
                path,
                min_height,
                max_height,
            } => {
                if !roots.iter().any(|(_, root, _, _)| root.id == *id) {
                    warn!("Terrain {:?} не найден", id);
                    continue;
                }

                import_requests.write(TerrainImportRequest {
                    terrain_id: *id,
                    target: TerrainImportTarget::World,
                    path: path.clone(),
                    min_height: *min_height,
                    max_height: *max_height,
                });
            }

            TerrainManagerCommand::CreateChunk {
                id,
                coord,
                generate_hills,
            } => {
                if !roots.iter().any(|(_, root, _, _)| root.id == *id) {
                    warn!("Terrain {:?} не найден", id);
                    continue;
                }

                if chunks.iter().any(|chunk| {
                    chunk.terrain_id == *id && chunk.coord == *coord
                }) {
                    info!("Terrain chunk {:?} уже существует", coord);
                    continue;
                }

                creation_queue.enqueue(*id, *coord, *generate_hills);
            }

            TerrainManagerCommand::CreateGrid {
                id,
                min,
                size,
                generate_hills,
            } => {
                if size.x == 0 || size.y == 0
                    || size.x > 256 || size.y > 256
                {
                    warn!("Некорректный размер сетки Terrain");
                    continue;
                }

                let Some((root_entity, terrain_settings)) = roots
                    .iter()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, settings, _)| (entity, settings.clone()))
                    else {
                        warn!("Terrain {:?} не найден", id);
                        continue;
                    };

                for z in 0..size.y {
                    for x in 0..size.x {
                        let Some(cx) = min.x.checked_add(x as i32) else {
                            continue;
                        };
                        let Some(cz) = min.y.checked_add(z as i32) else {
                            continue;
                        };

                        let coord = IVec2::new(cx, cz);

                        if chunks.iter().any(|chunk| {
                            chunk.terrain_id == *id && chunk.coord == coord
                        }) {
                            continue;
                        }

                        creation_queue.enqueue(*id, coord, *generate_hills);
                    }
                }
            }
            
            TerrainManagerCommand::UpdateSettings { id, settings } => {
                if let Err(error) = settings.validate() {
                    warn!("Terrain {:?}: {}", id, error);
                    continue;
                }

                for (_, root, mut current_settings, _) in &mut roots {
                    if root.id == *id {
                        *current_settings = settings.clone();
                        break;
                    }
                }
            }

            TerrainManagerCommand::Create { name } => {
                let Some(parent) = world_roots.iter().next() else {
                    warn!("Нельзя создать Terrain: WorldGridRoot не найден");
                    continue;
                };

                let next_id = roots
                    .iter()
                    .map(|(_, root, _, _)| root.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                let id = TerrainId(next_id);

                spawn_terrain_root(
                    &mut commands,
                    parent,
                    id,
                    name.clone(),
                    settings.space.cell_edge_length,
                    settings.space.switching_threshold,
                );

                active.select(id);
                info!("Создан Terrain: {} ({})", name, id.0);
            }

            TerrainManagerCommand::Select { id } => {
                if roots.iter().any(|(_, root, _, _)| root.id == *id) {
                    active.select(*id);
                }
            }

            TerrainManagerCommand::Rename { id, name } => {
                if name.trim().is_empty() {
                    continue;
                }

                for (_, mut root, _, mut entity_name) in &mut roots {
                    if root.id == *id {
                        root.name = name.clone();
                        entity_name.set(name.clone());
                        break;
                    }
                }
            }

            TerrainManagerCommand::SetVisibility { id, visible } => {
                for (_, mut root, _, _) in &mut roots {
                    if root.id == *id {
                        root.visible = *visible;
                        break;
                    }
                }
            }

            TerrainManagerCommand::Delete { id } => {
                let entity = roots
                    .iter()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, _, _)| entity);

                if let Some(entity) = entity {
                    commands.entity(entity).despawn();

                    if active.is_active(*id) {
                        active.clear();
                    }
                }
            }

            TerrainManagerCommand::AutoPaintLayers { .. }
                | TerrainManagerCommand::ClearLayerWeights { .. } => {}
        }
    }
}

fn spawn_editor_chunk(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &TerrainMaterial,
    existing_chunks: &mut Query<(
        Entity,
        &TerrainChunk,
        &mut TerrainHeightmap,
        &Mesh3d,
    )>,
    seam_queue: &mut TerrainSeamRebuildQueue,
    root_entity: Entity,
    terrain_id: TerrainId,
    settings: &TerrainSettings,
    coord: IVec2,
    chunk_size: f32,
    generate_hills: bool,
) {
    if existing_chunks.iter().any(|(_, chunk, _, _)| {
        chunk.terrain_id == terrain_id && chunk.coord == coord
    }) {
        info!("Terrain chunk {:?} уже существует", coord);
        return;
    }

    if let Err(error) = settings.validate() {
        warn!("Некорректные настройки Terrain: {}", error);
        return;
    }

    let mut heightmap = match TerrainHeightmap::try_new_flat(
        settings.chunk_resolution,
        chunk_size,
        settings.max_height,
    ) {
        Ok(heightmap) => heightmap,
        Err(error) => {
            error!("Не удалось создать Heightmap: {}", error);
            return;
        }
    };

    if generate_hills {
        generator::generate_hills(
            &mut heightmap,
            coord,
            chunk_size,
            settings.generation_seed,
            settings.generation_amplitude,
        );
    }

    generator::stitch_new_chunk_with_neighbors(
        terrain_id,
        coord,
        &mut heightmap,
        existing_chunks,
    );

    match spawn_chunk_entity(
        commands,
        meshes,
        material.0.clone(),
        root_entity,
        terrain_id,
        coord,
        heightmap,
    ) {
        Ok(_) => {
            seam_queue.pending.push((terrain_id, coord));
            info!("Создан Terrain chunk {:?}", coord);
        }
        Err(error) => error!("Ошибка создания Terrain chunk: {}", error),
    }
}

/// Создаёт не более одного чанка за кадр.
pub fn process_terrain_chunk_creation_queue(
    mut commands: Commands,
    mut queue: ResMut<TerrainChunkCreationQueue>,
    mut seam_queue: ResMut<TerrainSeamRebuildQueue>,
    roots: Query<(Entity, &TerrainRoot, &TerrainSettings)>,
    settings: Res<LevelSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<TerrainMaterial>,
    mut chunks: Query<(
        Entity,
        &TerrainChunk,
        &mut TerrainHeightmap,
        &Mesh3d,
    )>,
) {
    let Some(item) = queue.items.pop_front() else {
        return;
    };

    if let Some((root_entity, terrain_settings)) = roots
        .iter()
        .find(|(_, root, _)| root.id == item.terrain_id)
        .map(|(entity, _, settings)| (entity, settings.clone()))
    {
        spawn_editor_chunk(
            &mut commands,
            &mut meshes,
            &material,
            &mut chunks,
            &mut seam_queue,
            root_entity,
            item.terrain_id,
            &terrain_settings,
            item.coord,
            settings.space.cell_edge_length,
            item.generate_hills,
        );
    } else {
        warn!(
            "Terrain {:?} удалён до создания чанка {:?}",
            item.terrain_id,
            item.coord
        );
    }

    queue.pending.remove(&(item.terrain_id, item.coord));
}

pub fn process_terrain_seam_rebuilds(
    mut queue: ResMut<TerrainSeamRebuildQueue>,
    chunks: Query<(&TerrainChunk, &TerrainHeightmap, &Mesh3d)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let pending = std::mem::take(&mut queue.pending);

    for (terrain_id, coord) in pending {
        let snapshot: Vec<_> = chunks
            .iter()
            .filter(|(chunk, _, _)| chunk.terrain_id == terrain_id)
            .map(|(chunk, heightmap, mesh)| {
                (chunk.coord, heightmap, mesh.0.clone())
            })
            .collect();

        let targets = HashSet::from([coord]);

        generator::rebuild_meshes_seamless(
            &targets,
            &snapshot,
            &mut meshes,
        );
    }
}
