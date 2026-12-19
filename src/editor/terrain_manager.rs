use bevy::prelude::*;
use std::path::PathBuf;
use crate::engine::terrain::importer::GrayscaleGrid;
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
    CreateGrid3x3 {
        id: TerrainId,
        center: IVec2,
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
    mut meshes: ResMut<Assets<Mesh>>,
    material: Res<TerrainMaterial>,
    chunks: Query<&TerrainChunk>,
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
                let Some((root_entity, terrain_settings)) = roots
                    .iter()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, settings, _)| (entity, settings.clone()))
                    else {
                        warn!("Terrain {:?} не найден", id);
                        continue;
                    };

                if !min_height.is_finite()
                    || !max_height.is_finite()
                    || min_height > max_height
                    || *min_height < -terrain_settings.max_height
                    || *max_height > terrain_settings.max_height
                {
                    warn!("Некорректный диапазон высот Heightmap");
                    continue;
                }

                if chunks.iter().any(|chunk| {
                    chunk.terrain_id == *id && chunk.coord == *coord
                }) {
                    warn!("Terrain chunk {:?} уже существует", coord);
                    continue;
                }

                let grid = match GrayscaleGrid::from_image_file(path) {
                    Ok(grid) => grid,
                    Err(error) => {
                        error!("Ошибка импорта Heightmap: {}", error);
                        continue;
                    }
                };

                let mut heightmap = match TerrainHeightmap::try_new_flat(
                    terrain_settings.chunk_resolution,
                    settings.space.cell_edge_length,
                    terrain_settings.max_height,
                ) {
                    Ok(heightmap) => heightmap,
                    Err(error) => {
                        error!("Не удалось создать Heightmap: {}", error);
                        continue;
                    }
                };

                let resolution = heightmap.resolution;

                for z in 0..resolution {
                    for x in 0..resolution {
                        let u = x as f32 / (resolution - 1) as f32;
                        let v = z as f32 / (resolution - 1) as f32;

                        let sample = grid.sample_bilinear(u, v);
                        let height = min_height + sample * (max_height - min_height);

                        heightmap.set(x, z, height);
                    }
                }

                match spawn_chunk_entity(
                    &mut commands,
                    &mut meshes,
                    material.0.clone(),
                    root_entity,
                    *id,
                    *coord,
                    heightmap,
                ) {
                    Ok(_) => info!("Heightmap импортирован в чанк {:?}", coord),
                    Err(error) => error!("Ошибка создания чанка: {}", error),
                }
            }
            TerrainManagerCommand::CreateChunk {
                id,
                coord,
                generate_hills,
            } => {
                let Some((root_entity, terrain_settings)) = roots
                    .iter()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, settings, _)| (entity, settings.clone()))
                    else {
                        warn!("Terrain {:?} не найден", id);
                        continue;
                    };

                spawn_editor_chunk(
                    &mut commands,
                    &mut meshes,
                    &material,
                    &chunks,
                    root_entity,
                    *id,
                    &terrain_settings,
                    *coord,
                    settings.space.cell_edge_length,
                    *generate_hills,
                );
            }

            TerrainManagerCommand::CreateGrid3x3 {
                id,
                center,
                generate_hills,
            } => {
                let Some((root_entity, terrain_settings)) = roots
                    .iter()
                    .find(|(_, root, _, _)| root.id == *id)
                    .map(|(entity, _, settings, _)| (entity, settings.clone()))
                    else {
                        warn!("Terrain {:?} не найден", id);
                        continue;
                    };

                for z in -1..=1 {
                    for x in -1..=1 {
                        let coord = IVec2::new(
                            center.x.saturating_add(x),
                            center.y.saturating_add(z),
                        );

                        spawn_editor_chunk(
                            &mut commands,
                            &mut meshes,
                            &material,
                            &chunks,
                            root_entity,
                            *id,
                            &terrain_settings,
                            coord,
                            settings.space.cell_edge_length,
                            *generate_hills,
                        );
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
    existing_chunks: &Query<&TerrainChunk>,
    root_entity: Entity,
    terrain_id: TerrainId,
    settings: &TerrainSettings,
    coord: IVec2,
    chunk_size: f32,
    generate_hills: bool,
) {
    if existing_chunks.iter().any(|chunk| {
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

    match spawn_chunk_entity(
        commands,
        meshes,
        material.0.clone(),
        root_entity,
        terrain_id,
        coord,
        heightmap,
    ) {
        Ok(_) => info!("Создан Terrain chunk {:?}", coord),
        Err(error) => error!("Ошибка создания Terrain chunk: {}", error),
    }
}
