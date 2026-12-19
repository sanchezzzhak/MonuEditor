pub mod assets;
pub mod core;
pub mod materials;
pub mod settings;
pub mod terrain;
pub mod world_io;
pub mod scene;

use bevy::{
    asset::{AssetPlugin, UnapprovedPathMode},
    log::{Level, LogPlugin},
    prelude::*,
    transform::TransformPlugin,
};
use big_space::prelude::BigSpaceDefaultPlugins;
use assets::{
    AssetRegistry,
    AssetStorage,
    AssetWatcherPlugin,
};
use world_io::ProjectManager;
use core::world::WorldPlugin;
use materials::UniversalMaterialPlugin;
use settings::LevelSettingsPlugin;
use terrain::TerrainRuntimePlugin;
use scene::SceneIdentityPlugin;
pub use core::BackgroundTasks;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppConfig {
    Game,
    Editor,
}



#[derive(Resource, Debug, Clone, Copy)]
pub struct ModeResource(pub AppConfig);

pub struct MonuRuntimePlugin;

impl Plugin for MonuRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BackgroundTasks>()
            .init_resource::<ProjectManager>()
            .init_resource::<AssetRegistry>()
            .init_resource::<AssetStorage>()
            .add_plugins((
                WorldPlugin,
                SceneIdentityPlugin,
                LevelSettingsPlugin,
                TerrainRuntimePlugin,
                UniversalMaterialPlugin,
                AssetWatcherPlugin,
            ))
            .add_systems(Update, sync_project_assets);
    }
}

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

/// Синхронизирует AssetStorage с активным проектом.
fn sync_project_assets(
    projects: Res<ProjectManager>,
    mut storage: ResMut<AssetStorage>,
    mut registry: ResMut<AssetRegistry>,
    mut last_path: Local<Option<PathBuf>>,
) {
    let next_path = projects
        .current()
        .map(|project| project.paths.assets_dir());

    if *last_path == next_path {
        return;
    }

    match next_path {
        Some(path) => {
            storage.set_content_dir(path.clone());
            registry.clear();

            match registry.rebuild(&path) {
                Ok(()) => {
                    info!(
                        "Asset Registry loaded: {} assets from {}",
                        registry.len(),
                        path.display()
                    );

                    let diagnostics = registry.validate_integrity();

                    for diagnostic in &diagnostics {
                        warn!("Asset validation: {}", diagnostic.message);
                    }

                    if diagnostics.is_empty() {
                        info!("Asset Registry validation passed");
                    } else {
                        warn!(
                            "Asset Registry validation found {} problems",
                            diagnostics.len()
                        );
                    }
                }
                Err(error) => {
                    error!("Asset Registry rebuild failed: {error}");
                    registry.clear();
                }
            }
        }

        None => {
            storage.clear();
            registry.clear();
            info!("Asset Storage cleared");
        }
    }

    *last_path = projects
        .current()
        .map(|project| project.paths.assets_dir());
}
