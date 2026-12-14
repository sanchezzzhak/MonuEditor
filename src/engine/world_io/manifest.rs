use serde::{Deserialize, Serialize};

pub const PROJECT_FORMAT_VERSION: u32 = 1;
pub const WORLD_FORMAT_VERSION: u32 = 1;

/// Главный манифест проекта Monu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub format_version: u32,
    pub name: String,

    #[serde(default = "default_world")]
    pub default_world: String,

    #[serde(default = "default_worlds_dir")]
    pub worlds_dir: String,

    #[serde(default = "default_assets_dir")]
    pub assets_dir: String,

    #[serde(default = "default_settings_dir")]
    pub settings_dir: String,
}

impl Default for ProjectManifest {
    fn default() -> Self {
        Self {
            format_version: PROJECT_FORMAT_VERSION,
            name: "New Project".into(),
            default_world: default_world(),
            worlds_dir: default_worlds_dir(),
            assets_dir: default_assets_dir(),
            settings_dir: default_settings_dir(),
        }
    }
}

/// Манифест отдельного мира.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldManifest {
    pub format_version: u32,
    pub name: String,

    #[serde(default = "default_terrain_dir")]
    pub terrain_dir: String,

    #[serde(default = "default_entities_dir")]
    pub entities_dir: String,
}

impl WorldManifest {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            format_version: WORLD_FORMAT_VERSION,
            name: name.into(),
            terrain_dir: default_terrain_dir(),
            entities_dir: default_entities_dir(),
        }
    }
}

fn default_world() -> String {
    "Main_World".into()
}

fn default_worlds_dir() -> String {
    "Worlds".into()
}

fn default_assets_dir() -> String {
    "Assets".into()
}

fn default_settings_dir() -> String {
    "Settings".into()
}

fn default_terrain_dir() -> String {
    "Terrain".into()
}

fn default_entities_dir() -> String {
    "Entities".into()
}
