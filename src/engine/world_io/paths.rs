use bevy::prelude::Resource;
use std::path::{Path, PathBuf};

/// Пути активного проекта Monu.
#[derive(Resource, Debug, Clone)]
pub struct ProjectPaths {
    root: PathBuf,
}

impl ProjectPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn project_manifest(&self) -> PathBuf {
        self.root.join("project.monu")
    }

    pub fn settings_dir(&self) -> PathBuf {
        self.root.join("Settings")
    }

    pub fn level_settings(&self) -> PathBuf {
        self.settings_dir().join("level_settings.json")
    }

    pub fn assets_dir(&self) -> PathBuf {
        self.root.join("Assets")
    }

    pub fn worlds_dir(&self) -> PathBuf {
        self.root.join("Worlds")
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
