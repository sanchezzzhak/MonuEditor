use bevy::{
    asset::{AssetPlugin, UnapprovedPathMode},
    log::{Level, LogPlugin},
    prelude::*,
    transform::TransformPlugin,
};
use big_space::prelude::BigSpaceDefaultPlugins;

pub mod assets;
pub mod core;
pub mod materials;
pub mod scene;
pub mod settings;
pub mod terrain;
pub mod world_io;

pub use core::BackgroundTasks;

use materials::UniversalMaterialPlugin;
use settings::LevelSettingsPlugin;
use terrain::TerrainRuntimePlugin;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppConfig {
    Game,
    Editor,
}

#[derive(Resource, Debug, Clone, Copy)]
pub struct ModeResource(pub AppConfig);

/// Основные runtime-системы Monu.
/// Не содержит инструментов редактора.
pub struct MonuRuntimePlugin;

impl Plugin for MonuRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BackgroundTasks>()
            .add_plugins((
                LevelSettingsPlugin,
                TerrainRuntimePlugin,
                UniversalMaterialPlugin,
            ));
    }
}

/// Удобная точка создания приложения Monu.
pub struct MonuApp;

impl MonuApp {
    pub fn new(mode: AppConfig) -> App {
        let mut app = App::new();

        app.add_plugins((
            DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: format!("Monu v{} [{mode:?}]", crate::MONU_VERSION),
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
            MonuRuntimePlugin,
        ));

        app.insert_resource(ModeResource(mode));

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
            illuminance: 30_000.0,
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
