use bevy::log::{Level, LogPlugin};
use bevy::prelude::*;
use bevy::transform::TransformPlugin;
use big_space::prelude::*;

use crate::engine::interaction::ViewportInteractionPlugin;
use crate::engine::project::ProjectPersistencePlugin;
use crate::engine::history::EditorHistoryPlugin;
use crate::engine::selection::EditorSelectionPlugin;
use crate::engine::camera::EditorCameraPlugin;
use crate::engine::commands::EditorCommandsPlugin;
use crate::engine::gizmos::EditorGizmosPlugin;
use crate::engine::generators::CaveGeneratorPlugin;
use crate::engine::settings::{LevelSettings, LevelSettingsPlugin};
use crate::engine::terrain::{spawn_terrain_root, ActiveTerrain, TerrainId, TerrainPlugin};
use crate::engine::environment::{EnvironmentCamera, MonuEnvironmentPlugin};
use crate::engine::camera::FlyCamera;
use bevy::core_pipeline::prepass::DepthPrepass;
use crate::engine::world::WorldPlugin;
use crate::engine::ENGINE_VERSION;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::asset::{AssetPlugin, UnapprovedPathMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppConfig {
    Game,
    Editor,
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct ModeResource(pub AppConfig);

#[derive(Component)]
pub struct WorldGridRoot;

pub struct MonuApp;

impl MonuApp {
    pub fn new(mode: AppConfig) -> App {
        let mut app = App::new();

        app.add_plugins((
            DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: format!("Monu Engine v{ENGINE_VERSION} [{mode:?}]"),
                    resolution: (1600, 900).into(),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                unapproved_path_mode: UnapprovedPathMode::Deny,
                ..default()
            })
            .set(LogPlugin {
                level: Level::INFO,
                filter: "wgpu=error,naga=warn".into(),
                ..default()
            })
            .disable::<TransformPlugin>(),
            BigSpaceDefaultPlugins,
        ))
            .init_resource::<crate::engine::tasks::BackgroundTasks>()
            .insert_resource(ModeResource(mode))
            .add_plugins((
                LevelSettingsPlugin,
                EditorCommandsPlugin,
                TerrainPlugin,
                WorldPlugin,
                EditorCameraPlugin,
                EditorSelectionPlugin,
                CaveGeneratorPlugin,
                ProjectPersistencePlugin,
                EditorHistoryPlugin,
                ViewportInteractionPlugin,
                crate::engine::materials::UniversalMaterialPlugin,
                MonuEnvironmentPlugin,
            ));

        match mode {
            AppConfig::Game => {}
            AppConfig::Editor => {
                app.init_resource::<crate::engine::terrain::TerrainDisplayMode>()
                    .add_plugins(
                        bevy::pbr::wireframe::WireframePlugin::new(
                            bevy::render::RenderDebugFlags::default(),
                        ),
                    )
                    .add_plugins(EditorGizmosPlugin)
                    .add_systems(Startup, spawn_editor_scene);
            }
        }

        app
    }
}

fn spawn_editor_scene(
    mut commands: Commands,
    config: Res<ModeResource>,
    settings: Res<LevelSettings>,
    mut active_terrain: ResMut<ActiveTerrain>,
) {
    let mut world_root = None;

    commands.spawn_big_space(
        Grid::new(
            settings.space.cell_edge_length,
            settings.space.switching_threshold,
        ),
        |root| {
            let entity = root.id();

            root.insert((
                Name::new("WorldGridRoot"),
                WorldGridRoot,
                InheritedVisibility::default(),
            ));

            world_root = Some(entity);
        },
    );

    let world_root = world_root.expect("WorldGridRoot was not created");

    // Базовый Terrain. Пока редактор работает с одним ландшафтом.
    let terrain_id = TerrainId(1);

    spawn_terrain_root(
        &mut commands,
        world_root,
        terrain_id,
        "Terrain_001",
        settings.space.cell_edge_length,
        settings.space.switching_threshold,
    );

    active_terrain.select(terrain_id);

    commands.entity(world_root).with_children(|root| {
        let env = &settings.env;

        let mut cam_cmds = root.spawn((
            Name::new("EditorCamera"),
            FlyCamera::default(),
            Transform::from_xyz(0.0, 5.0, 12.0)
            .looking_at(Vec3::ZERO, Vec3::Y),
            CellCoord::default(),
            FloatingOrigin,
            Camera3d::default(),
            EnvironmentCamera,
            DepthPrepass,
            bevy::render::view::Msaa::Off,
            Tonemapping::AcesFitted,
        ));

        if env.bloom_intensity > 0.001 {
            cam_cmds.insert(Bloom {
                intensity: env.bloom_intensity,
                ..Bloom::NATURAL
            });
        }

        if env.ssao_enabled {
            cam_cmds.insert(ScreenSpaceAmbientOcclusion::default());
        }
    });

    info!(
        "Editor scene ready ({:?}), active Terrain: {:?}",
        config.0,
        terrain_id
    );
}
