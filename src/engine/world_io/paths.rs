use bevy::prelude::Resource;
use std::path::{Path, PathBuf};

use super::ProjectManifest;

/// Пути активного проекта Monu.
#[derive(Resource, Debug, Clone)]
pub struct ProjectPaths {
    root: PathBuf,
    worlds_dir: PathBuf,
    assets_dir: PathBuf,
    settings_dir: PathBuf,
}

impl ProjectPaths {
    /// Создаёт пути со стандартной структурой проекта.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            worlds_dir: PathBuf::from("Worlds"),
            assets_dir: PathBuf::from("Assets"),
            settings_dir: PathBuf::from("Settings"),
        }
    }

    /// Файл содержимого сцены.
    pub fn scene_file(&self, world_name: &str) -> PathBuf {
        self.world_dir(world_name).join("scene.ron")
    }

    /// Создаёт пути на основе манифеста проекта.
    pub fn from_manifest(
        root: impl Into<PathBuf>,
        manifest: &ProjectManifest,
    ) -> Self {
        Self {
            root: root.into(),
            worlds_dir: PathBuf::from(&manifest.worlds_dir),
            assets_dir: PathBuf::from(&manifest.assets_dir),
            settings_dir: PathBuf::from(&manifest.settings_dir),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn project_manifest(&self) -> PathBuf {
        self.root.join("project.monu")
    }

    pub fn settings_dir(&self) -> PathBuf {
        self.root.join(&self.settings_dir)
    }

    pub fn level_settings(&self) -> PathBuf {
        self.settings_dir().join("level_settings.json")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join(&self.assets_dir)
    }

    pub fn worlds_dir(&self) -> PathBuf {
        self.root.join(&self.worlds_dir)
    }

    pub fn world_dir(&self, world_name: &str) -> PathBuf {
        self.worlds_dir().join(world_name)
    }

    pub fn world_manifest(&self, world_name: &str) -> PathBuf {
        self.world_dir(world_name).join("world.monu")
    }

    pub fn terrain_dir(&self, world_name: &str) -> PathBuf {
        self.world_dir(world_name).join("Terrain")
    }

    pub fn entities_dir(&self, world_name: &str) -> PathBuf {
        self.world_dir(world_name).join("Entities")
    }

    pub fn is_valid(&self) -> bool {
        self.project_manifest().is_file()
    }
}
