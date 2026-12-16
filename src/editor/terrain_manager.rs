use bevy::prelude::*;

use crate::editor::sculpting::ActiveTerrain;
use crate::engine::core::world::WorldGridRoot;
use crate::engine::settings::LevelSettings;
use crate::engine::terrain::{
    spawn_terrain_root,
    TerrainId,
    TerrainRoot,
    TerrainSettings,
};

#[derive(Message, Debug, Clone)]
pub enum TerrainManagerCommand {
    Create { name: String },
    Select { id: TerrainId },
    Rename { id: TerrainId, name: String },
    Delete { id: TerrainId },
    SetVisibility { id: TerrainId, visible: bool },
    UpdateSettings {id: TerrainId, settings: TerrainSettings},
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
) {
    for message in messages.read() {
        match message {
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
        }
    }
}
