use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::editor::localization::language::Language;
use crate::engine::terrain::TerrainDisplayMode;
const SETTINGS_FILE: &str = "monu_editor_settings.ron";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EditorPreferences {
    #[serde(default)]
    pub ui_language: Language,

    #[serde(default)]
    pub tooltip_language: Language,
    #[serde(default)]
    pub terrain_display_mode: TerrainDisplayMode,
}

impl Default for EditorPreferences {
    fn default() -> Self {
        Self {
            ui_language: Language::Russian,
            tooltip_language: Language::Russian,
            terrain_display_mode: TerrainDisplayMode::Editor,
        }
    }
}

#[derive(Resource)]
pub struct EditorPreferencesState {
    pub preferences: EditorPreferences,
    pub config_path: PathBuf,
    pub setup_open: bool,
    pub load_error: Option<String>,
    pub save_error: Option<String>,
}

impl Default for EditorPreferencesState {
    fn default() -> Self {
        let config_path = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|p| p.join(SETTINGS_FILE)))
            .unwrap_or_else(|| PathBuf::from(SETTINGS_FILE));

        match fs::read_to_string(&config_path) {
            Ok(content) => {
                match ron::from_str::<EditorPreferences>(&content) {
                    Ok(preferences) => Self {
                        preferences,
                        config_path,
                        setup_open: false,
                        load_error: None,
                        save_error: None,
                    },
                    Err(error) => Self {
                        preferences: EditorPreferences::default(),
                        config_path,
                        setup_open: true,
                        load_error: Some(format!(
                            "Не удалось прочитать настройки: {error}"
                        )),
                        save_error: None,
                    },
                }
            }

            Err(error) => {
                let load_error = if error.kind() == std::io::ErrorKind::NotFound {
                    None
                } else {
                    Some(format!(
                        "Не удалось открыть файл настроек: {error}"
                    ))
                };

                Self {
                    preferences: EditorPreferences::default(),
                    config_path,
                    setup_open: true,
                    load_error,
                    save_error: None,
                }
            }
        }
    }
}

impl EditorPreferencesState {
    pub fn save(&mut self) -> Result<(), String> {
        let content = ron::ser::to_string_pretty(
            &self.preferences,
            ron::ser::PrettyConfig::default(),
        )
            .map_err(|error| error.to_string())?;

        fs::write(&self.config_path, content)
            .map_err(|error| error.to_string())?;

        self.setup_open = false;
        self.load_error = None;
        self.save_error = None;

        Ok(())
    }
}

pub fn draw_setup_dialog(
    ctx: &bevy_egui::egui::Context,
    state: &mut EditorPreferencesState,
) {
    use bevy_egui::egui;

    if !state.setup_open {
        return;
    }

    let russian = state.preferences.ui_language == Language::Russian;

    let title = if russian {
        "Добро пожаловать в Monu Editor"
    } else {
        "Welcome to Monu Editor"
    };

    let mut save_requested = false;

    egui::Window::new(title)
        .id(egui::Id::new("monu_first_run_setup"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);

            ui.label(if russian {
                "Выберите язык интерфейса:"
            } else {
                "Select interface language:"
            });

            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut state.preferences.ui_language,
                    Language::Russian,
                    "Русский",
                );

                ui.selectable_value(
                    &mut state.preferences.ui_language,
                    Language::English,
                    "English",
                );
            });

            ui.add_space(12.0);

            ui.label(if russian {
                "Выберите язык подсказок:"
            } else {
                "Select tooltip language:"
            });

            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut state.preferences.tooltip_language,
                    Language::Russian,
                    "Русский",
                );

                ui.selectable_value(
                    &mut state.preferences.tooltip_language,
                    Language::English,
                    "English",
                );
            });

            ui.add_space(16.0);

            if let Some(error) = &state.load_error {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    error,
                );
            }

            if let Some(error) = &state.save_error {
                ui.colored_label(
                    egui::Color32::LIGHT_RED,
                    error,
                );
            }

            ui.separator();

            if ui.button(if russian {
                "Продолжить"
            } else {
                "Continue"
            }).clicked() {
                save_requested = true;
            }
        });

    if save_requested {
        if let Err(error) = state.save() {
            state.save_error = Some(format!(
                "Не удалось сохранить настройки: {error}"
            ));
        }
    }
}
