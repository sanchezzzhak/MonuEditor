
pub mod camera;
pub mod commands;
pub mod gizmos;
pub mod history;
pub mod selection;
pub mod viewport;
pub mod asset_import;
pub mod sculpting;
pub mod ui;
pub mod terrain_manager;

use camera::FlyCamera;
use big_space::prelude::{
    FloatingOrigin,
    Grid,
};
use big_space::commands::BigSpaceCommands;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::render::view::Msaa;
use crate::editor;
use crate::editor::ui::{status_bar, workspace};
use crate::engine::core::world::{
    WorldGridRoot,
    WorldStreamFocus,
};
use crate::engine::settings::LevelSettings;

use ui::EditorUiPlugin;

use sculpting::{
    ActiveTerrain,
    TerrainBrush,
};
use sculpting::sculpt::{
    update_terrain_sculpting,
    TerrainSculptStroke,
};
use bevy::prelude::*;
use asset_import::AssetImportPlugin;
use camera::EditorCameraPlugin;
use commands::EditorCommand;
use gizmos::EditorGizmosPlugin;
use history::EditorHistoryPlugin;
use selection::EditorSelectionPlugin;
use viewport::cursor::ViewportCursorPlugin;
use commands::ProjectCommand;
use commands::AssetCommand;
use crate::engine::assets::{
    detect_asset_kind,
    AssetRegistry,
    AssetStorage,
};
use bevy::ecs::message::{MessageCursor, Messages};
use crate::engine::scene::ProjectSession;

#[derive(Resource, Default)]
struct ProjectCommandCursor(MessageCursor<ProjectCommand>);

/// Главный плагин редактора Monu.
/// Подключается только в бинарнике monu_editor.
pub struct MonuEditorPlugin;

impl Plugin for MonuEditorPlugin {
    fn build(&self, app: &mut App) {
        app
            .init_resource::<ProjectCommandCursor>()
            .init_resource::<workspace::WorkspaceManager>()
            .init_resource::<sculpting::TerrainCutTool>()
            .init_resource::<sculpting::TerrainPaintBrush>()
            .init_resource::<TerrainBrush>()
            .init_resource::<ActiveTerrain>()
            .init_resource::<TerrainSculptStroke>()
            .init_resource::<status_bar::CameraBookmarks>()
            .init_resource::<workspace::GlobalEditorWindows>()
            .init_resource::<editor::viewport::ViewportArea>()
            .init_resource::<terrain_manager::TerrainSeamRebuildQueue>()
            .init_resource::<terrain_manager::TerrainChunkCreationQueue>()
            .add_message::<terrain_manager::TerrainManagerCommand>()
            .add_message::<EditorCommand>()
            .add_message::<ProjectCommand>()
            .add_message::<AssetCommand>()
            .add_systems(Startup, spawn_editor_scene)
            .add_systems(
                Update,
                (
                    handle_project_commands,
                    handle_asset_commands,
                    terrain_manager::process_terrain_seam_rebuilds,
                    terrain_manager::process_terrain_chunk_creation_queue,
                    terrain_manager::handle_terrain_manager_commands,
                    sculpting::paint::handle_terrain_paint_commands,
                    sculpting::paint::update_terrain_painting,
                    update_terrain_sculpting,
                    sculpting::cut::update_terrain_cut_tool,

                ),
            )
            .add_plugins((
                EditorCameraPlugin,
                EditorGizmosPlugin,
                EditorHistoryPlugin,
                EditorSelectionPlugin,
                ViewportCursorPlugin,
                AssetImportPlugin,
                EditorUiPlugin,
            ));
    }
}

fn handle_project_commands(world: &mut World) {
    let commands = world.resource_scope(
        |world, mut cursor: Mut<ProjectCommandCursor>| {
            cursor
            .0
            .read(world.resource::<Messages<ProjectCommand>>())
            .cloned()
            .collect::<Vec<_>>()
        },
    );

    for command in commands {
        let result = {
            let mut session = ProjectSession::new(world);

            match &command {
                ProjectCommand::CreateProject { root, name } => {
                    session.create_project(root.clone(), name.clone())
                }

                ProjectCommand::OpenProject { root } => {
                    session.open_project(root.clone()).map(|_| ())
                }

                ProjectCommand::CloseProject => {
                    session.close_project()
                }

                ProjectCommand::SaveProject
                    | ProjectCommand::SaveWorld => {
                        session.save()
                    }

                ProjectCommand::CreateWorld { name } => {
                    session.create_world(name)
                }

                ProjectCommand::OpenWorld { name } => {
                    session.switch_world(name).map(|_| ())
                }
            }
        };

        match result {
            Ok(()) => info!("Project command completed: {command:?}"),
            Err(error) => error!("Project command failed: {error}"),
        }
    }
}

fn handle_asset_commands(
    mut messages: MessageReader<AssetCommand>,
    storage: Res<AssetStorage>,
    mut registry: ResMut<AssetRegistry>,
) {
    for command in messages.read() {
        match command {
            AssetCommand::Reimport { id } => {
                match storage.reimport(&mut registry, *id) {
                    Ok(()) => {
                        info!("Asset reimported: {:?}", id);
                    }
                    Err(error) => {
                        error!(
                            "Asset reimport failed {:?}: {}",
                            id,
                            error
                        );
                    }
                }
            }
            AssetCommand::ImportFile { source_path, kind } => {
                let asset_kind = kind.unwrap_or_else(|| {
                    detect_asset_kind(source_path)
                });

                match storage.import_file(
                    &mut registry,
                    source_path,
                    asset_kind,
                ) {
                    Ok(id) => {
                        info!(
                            "Asset imported: {:?}, kind: {:?}, path: {}",
                            id,
                            asset_kind,
                            source_path.display()
                        );
                    }
                    Err(error) => {
                        error!(
                            "Asset import failed: {}: {}",
                            source_path.display(),
                            error
                        );
                    }
                }
            }
        }
    }
}


fn spawn_editor_scene(
    mut commands: Commands,
    settings: Res<LevelSettings>,
) {
    commands.spawn_big_space(
        Grid::new(
            settings.space.cell_edge_length,
            settings.space.switching_threshold,
        ),
        |root| {
            // Помечаем сам корень BigSpace.
            root.insert((
                Name::new("WorldGridRoot"),
                WorldGridRoot,
            ));

            // Камера редактора.
            root.spawn_spatial((
                Name::new("EditorCamera"),
                FlyCamera::default(),
                WorldStreamFocus,
                Transform::from_xyz(0.0, 5.0, 12.0),
                FloatingOrigin,
                Camera3d::default(),
                Msaa::Off,
                Tonemapping::AcesFitted,
            ));

            // Солнце.
            root.spawn_spatial((
                Name::new("EditorSun"),
                DirectionalLight {
                    illuminance: settings.env.sun_illuminance,
                    ..default()
                },
                Transform::from_rotation(Quat::from_euler(
                    EulerRot::YXZ,
                    settings.env.sun_yaw_deg.to_radians(),
                    settings.env.sun_pitch_deg.to_radians(),
                    0.0,
                )),
            ));
        },
    );

    info!("Editor scene initialized");
}

