
use bevy::log::{Level, LogPlugin};
use bevy::prelude::*;
use bevy::transform::TransformPlugin;
use big_space::prelude::*;

use crate::interaction::ViewportInteractionPlugin;
use crate::project::ProjectPersistencePlugin;
use crate::history::EditorHistoryPlugin;
use crate::selection::EditorSelectionPlugin;
use crate::camera::EditorCameraPlugin;
use crate::commands::EditorCommandsPlugin;
use crate::gizmos::EditorGizmosPlugin;
use crate::generators::CaveGeneratorPlugin;
use crate::settings::{LevelSettings, LevelSettingsPlugin};
use crate::terrain::{spawn_terrain_root, ActiveTerrain, TerrainId, TerrainPlugin};
use crate::world::{WorldGridRoot, WorldPlugin, WorldStreamFocus};
use crate::ENGINE_VERSION;

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::asset::{AssetPlugin, UnapprovedPathMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppConfig {
    Game,
    Editor,
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct ModeResource(pub AppConfig);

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
            .init_resource::<crate::tasks::BackgroundTasks>()
            .insert_resource(ModeResource(mode))
            .add_plugins((
                LevelSettingsPlugin,
                EditorCommandsPlugin,
                TerrainPlugin,
                WorldPlugin,
                EditorCameraPlugin,
                CaveGeneratorPlugin,
                ProjectPersistencePlugin,
                EditorHistoryPlugin,
                crate::materials::UniversalMaterialPlugin,
            ));

        match mode {
            AppConfig::Game => {
                app.add_systems(Startup, spawn_default_level);
            }
            AppConfig::Editor => {
                app.add_plugins((
                    EditorGizmosPlugin,
                    EditorSelectionPlugin,
                    ViewportInteractionPlugin,
                ))
                    .add_systems(Startup, spawn_editor_scene);
            }
        }

        app
    }
}

fn spawn_default_level(mut commands: Commands) {
    commands.spawn((
        Name::new("Sun"),
        DirectionalLight {
            illuminance: 30000.0,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(
            EulerRot::XYZ,
            -0.8,
            -0.5,
            0.0,
        )),
    ));
}

fn spawn_editor_scene(
    mut commands: Commands,
    config: Res<ModeResource>,
    settings: Res<LevelSettings>,
    mut active_terrain: ResMut<ActiveTerrain>,
) {
    let world_root = commands
        .spawn((
            Name::new("WorldGridRoot"),
            WorldGridRoot,
            BigSpace::default(),
            Grid::new(
                settings.space.cell_edge_length,
                settings.space.switching_threshold,
            ),
        ))
        .id();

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
            crate::camera::FlyCamera::default(),
            WorldStreamFocus,
            Transform::from_xyz(0.0, 5.0, 12.0),
            CellCoord::default(),
            FloatingOrigin,
            Camera3d::default(),
            bevy::render::view::Msaa::Off,
            Tonemapping::AcesFitted,
            DistanceFog {
                color: env.fog_linear_color(),
                falloff: FogFalloff::Linear {
                    start: env.fog_start,
                    end: env.fog_end,
                },
                directional_light_color: Color::linear_rgba(1.0, 0.94, 0.84, 0.35),
                directional_light_exponent: 12.0,
            },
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

        root.spawn((
            Name::new("EditorSun"),
            DirectionalLight {
                illuminance: settings.env.sun_illuminance,
                shadow_maps_enabled: true,
                ..default()
            },
            Transform::from_rotation(Quat::from_euler(
                EulerRot::YXZ,
                settings.env.sun_yaw_deg.to_radians(),
                settings.env.sun_pitch_deg.to_radians(),
                0.0,
            )),
            CellCoord::default(),
        ));
    });

    info!(
        "Editor scene ready ({:?}), active Terrain: {:?}",
        config.0,
        terrain_id
    );
}
