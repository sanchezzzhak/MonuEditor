pub mod environment;
pub mod space;
pub use environment::EnvironmentSettings;
pub use space::WorldSpaceSettings;

use crate::engine::commands::EditorCommand;
use bevy::prelude::*;
use big_space::prelude::Grid;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::post_process::bloom::Bloom;
use bevy::render::view::Msaa;

const SETTINGS_FILE: &str = "level_settings.json";

/// Главный ресурс настроек уровня
#[derive(Resource, Reflect, Serialize, Deserialize, Debug, Clone)]
#[reflect(Resource)]
pub struct LevelSettings {
    pub level_name: String,
    pub space: WorldSpaceSettings,
    pub env: EnvironmentSettings,
}

impl Default for LevelSettings {
    fn default() -> Self {
        Self {
            level_name: "Main_World".to_string(),
            space: WorldSpaceSettings::default(),
            env: EnvironmentSettings::default(),
        }
    }
}

impl LevelSettings {
    pub fn load_or_default(path: impl AsRef<Path>) -> Self {
        if let Ok(data) = fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&data) {
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }
}

pub struct LevelSettingsPlugin;

impl Plugin for LevelSettingsPlugin {
    fn build(&self, app: &mut App) {
        let loaded = LevelSettings::load_or_default(SETTINGS_FILE);
        app.register_type::<LevelSettings>()
            .insert_resource(loaded)
            .add_systems(Update, (apply_level_settings, handle_settings_commands));
    }
}

fn apply_level_settings(
    mut commands: Commands,
    settings: Res<LevelSettings>,
    mut cam_q: Query<(
        Entity,
        &mut Msaa,
        Option<&mut Bloom>,
        Option<&ScreenSpaceAmbientOcclusion>,
    )>,
    mut grid_q: Query<&mut Grid>,
) {
    if !settings.is_changed() {
        return;
    }

    for mut grid in &mut grid_q {
        *grid = Grid::new(
            settings.space.cell_edge_length,
            settings.space.switching_threshold,
        );
    }

    let target_msaa = match settings.env.msaa {
        environment::MsaaQuality::Off => Msaa::Off,
        environment::MsaaQuality::Sample2 => Msaa::Sample2,
        environment::MsaaQuality::Sample4 => Msaa::Sample4,
    };

    for (ent, mut msaa, bloom_opt, ssao_opt) in &mut cam_q {
        *msaa = target_msaa;

        if settings.env.bloom_intensity > 0.001 {
            if let Some(mut bloom) = bloom_opt {
                bloom.intensity = settings.env.bloom_intensity;
            } else {
                commands.entity(ent).insert(Bloom {
                    intensity: settings.env.bloom_intensity,
                    ..Bloom::NATURAL
                });
            }
        } else if bloom_opt.is_some() {
            commands.entity(ent).remove::<Bloom>();
        }

        if settings.env.ssao_enabled && ssao_opt.is_none() {
            commands.entity(ent).insert(ScreenSpaceAmbientOcclusion::default());
        } else if !settings.env.ssao_enabled && ssao_opt.is_some() {
            commands.entity(ent).remove::<ScreenSpaceAmbientOcclusion>();
        }
    }
}


fn handle_settings_commands(
    mut cmd_reader: MessageReader<EditorCommand>,
    mut settings: ResMut<LevelSettings>,
) {
    for cmd in cmd_reader.read() {
        match cmd {
            EditorCommand::SaveLevelSettings => {
                if let Err(err) = settings.save_to_file(SETTINGS_FILE) {
                    error!("Ошибка сохранения {SETTINGS_FILE}: {err}");
                } else {
                    info!("Настройки уровня сохранены в {SETTINGS_FILE}");
                }
            }
            EditorCommand::ReloadLevelSettings => {
                *settings = LevelSettings::load_or_default(SETTINGS_FILE);
                info!("Настройки уровня перезагружены");
            }
            _ => {}
        }
    }
}
