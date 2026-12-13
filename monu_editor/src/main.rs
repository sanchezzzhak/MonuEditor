//! Monu Editor — редактор уровней на базе Monu Engine.

mod terrain;
mod selection;
mod panels;
mod state;
mod theme;
mod workspaces;
mod preview;
mod localization;
mod settings;
mod camera;
mod commands;
mod generators;
mod gizmos;
mod history;
mod viewport;
mod world;
mod viewport_interaction;

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::pbr::{DistanceFog, FogFalloff, ScreenSpaceAmbientOcclusion};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use big_space::prelude::*;
use monu_engine::{
    app::AppConfig,
    settings::LevelSettings,
    world::{WorldGridRoot, WorldStreamFocus},
    MonuApp,
    terrain::{spawn_terrain_root, TerrainEditorPlugin, TerrainId},
};

use crate::{
    camera::{EditorCameraPlugin, FlyCamera},
    commands::EditorCommandsPlugin,
    generators::CaveGeneratorPlugin,
    gizmos::EditorGizmosPlugin,
    history::EditorHistoryPlugin,
    terrain::ActiveTerrain,
};



use panels::EditorUiPlugin;

fn main() {
    let mut app = MonuApp::new(AppConfig::Editor);
    app.add_plugins(EditorPlugin);
    app.run();
}

struct EditorPlugin;

impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            EditorUiPlugin,
            settings::EditorSettingsPlugin,
            preview::EditorPreviewPlugin,

            // Плагины, относящиеся непосредственно к редактору.
            EditorCameraPlugin,
            EditorCommandsPlugin,
            EditorHistoryPlugin,
            CaveGeneratorPlugin,
            TerrainEditorPlugin,
            terrain::TerrainToolsPlugin,
            EditorGizmosPlugin,
            selection::EditorSelectionPlugin,
            viewport_interaction::ViewportInteractionPlugin,
        ))
            .add_systems(Startup, (spawn_editor_scene, editor_startup_info))
            .add_systems(Update, hotkeys);
    }
}
fn spawn_editor_scene(
    mut commands: Commands,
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
            FlyCamera::default(),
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

    info!("Редакторская сцена создана, активный Terrain: {:?}", terrain_id);
}


fn editor_startup_info() {
    info!("Monu Editor запущен.");
}

fn hotkeys(keys: Res<ButtonInput<KeyCode>>, mut exit: MessageWriter<AppExit>) {
    if keys.just_pressed(KeyCode::Escape) {
        exit.write(AppExit::Success);
    }
}
