
pub mod language;

use std::collections::HashMap;

use bevy::prelude::Resource;
use serde::Deserialize;

use crate::editor::settings::preferences::EditorPreferences;

pub use language::Language;

#[derive(Debug, Deserialize, Default)]
struct TranslationCatalog {
    #[serde(default)]
    ui: HashMap<String, String>,
    #[serde(default)]
    tooltips: HashMap<String, String>,
}

/// Активные переводы интерфейса и подсказок.
#[derive(Resource, Clone)]
pub struct Localization {
    ui_language: Language,
    tooltip_language: Language,
    ui: HashMap<String, String>,
    tooltips: HashMap<String, String>,
}

impl Default for Localization {
    fn default() -> Self {
        let catalog = load_catalog(Language::Russian);

        Self {
            ui_language: Language::Russian,
            tooltip_language: Language::Russian,
            ui: catalog.ui.clone(),
            tooltips: catalog.tooltips,
        }
    }
}

impl Localization {
    /// Обновляет словари, если пользователь изменил языковые настройки.
    pub fn apply_preferences(&mut self, preferences: &EditorPreferences) {
        if self.ui_language != preferences.ui_language {
            let catalog = load_catalog(preferences.ui_language);
            self.ui = catalog.ui;
            self.ui_language = preferences.ui_language;
        }

        if self.tooltip_language != preferences.tooltip_language {
            let catalog = load_catalog(preferences.tooltip_language);
            self.tooltips = catalog.tooltips;
            self.tooltip_language = preferences.tooltip_language;
        }
    }

    /// Возвращает перевод элемента интерфейса.
    pub fn text<'a>(&'a self, key: &'a str) -> &'a str {
        self.ui
        .get(key)
        .map(String::as_str)
        .unwrap_or(key)
    }

    /// Возвращает перевод подсказки.
    pub fn tooltip<'a>(&'a self, key: &'a str) -> &'a str {
        self.tooltips
        .get(key)
        .map(String::as_str)
        .unwrap_or(key)
    }

    pub fn ui_language(&self) -> Language {
        self.ui_language
    }

    pub fn tooltip_language(&self) -> Language {
        self.tooltip_language
    }
}

fn load_catalog(language: Language) -> TranslationCatalog {
    let source = match language {
        Language::Russian => include_str!("translations/ru.ron"),
        Language::English => include_str!("translations/en.ron"),
    };

    match ron::from_str(source) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::error!("Ошибка загрузки словаря локализации: {error}");
            TranslationCatalog::default()
        }
    }
}
