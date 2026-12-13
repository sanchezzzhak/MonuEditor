pub mod preferences;
use bevy::prelude::*;
use monu_engine::settings::LevelSettings;
use crate::commands::EditorCommand;

const SETTINGS_FILE: &str = "level_settings.json";

pub struct EditorSettingsPlugin;

impl Plugin for EditorSettingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, handle_settings_commands);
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
