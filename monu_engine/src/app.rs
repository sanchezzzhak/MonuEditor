
use bevy::asset::{AssetPlugin, UnapprovedPathMode};
use bevy::log::{Level, LogPlugin};
use bevy::prelude::*;
use bevy::transform::TransformPlugin;
use big_space::prelude::*;

use crate::materials::UniversalMaterialPlugin;
use crate::project::ProjectPersistencePlugin;
use crate::settings::LevelSettingsPlugin;
use crate::terrain::TerrainRuntimePlugin;
use crate::world::WorldPlugin;
use crate::ENGINE_VERSION;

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
                TerrainRuntimePlugin,
                WorldPlugin,
                ProjectPersistencePlugin,
                UniversalMaterialPlugin,
            ));

        if mode == AppConfig::Game {
            app.add_systems(Startup, spawn_default_level);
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

