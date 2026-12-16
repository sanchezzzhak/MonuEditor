
use std::fs;
use std::path::{Component, Path, PathBuf};
use crate::engine::assets::AssetRegistry;
use bevy_egui::egui;

pub(super) fn draw_directory(
    ui: &mut egui::Ui,
    content_root: Option<&Path>,
    current_path: &Path,
    search: &str,
    registry: &AssetRegistry,
    selected_asset: &mut Option<crate::engine::assets::AssetId>,
) -> Option<PathBuf> {
    let Some(content_root) = content_root else {
        ui.weak("Откройте проект, чтобы просматривать его ресурсы.");
        return None;
    };

    // Не допускаем выхода за пределы Content.
    if current_path.components().any(
        |component| !matches!(component, Component::Normal(_))
    ) {
        ui.colored_label(
            egui::Color32::LIGHT_RED,
            "Недопустимый путь папки.",
        );
        return None;
    }

    let directory = content_root.join(current_path);

    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(error) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                format!("Не удалось прочитать папку: {error}"),
            );
            return None;
        }
    };

    let filter = search.trim().to_lowercase();
    let mut folders = Vec::new();
    let mut files = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();

        let Ok(file_type) = entry.file_type() else {
            continue;
        };

        let name = entry.file_name().to_string_lossy().to_string();

        if name.ends_with(".meta.ron")
            || (!filter.is_empty()
                && !name.to_lowercase().contains(&filter))
        {
            continue;
        }

        if file_type.is_dir() {
            folders.push((name, path));
        } else if file_type.is_file() {
            files.push((name, path));
        }
    }

    folders.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    files.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));

    let mut next_path = None;

    ui.horizontal_wrapped(|ui| {
        if !current_path.as_os_str().is_empty()
            && ui.button("⬆ ..").clicked()
        {
            next_path = Some(
                current_path
                .parent()
                .unwrap_or_else(|| Path::new(""))
                .to_path_buf(),
            );
        }

        for (name, path) in &folders {
            if ui.button(format!("📁 {name}")).clicked() {
                if let Ok(relative) = path.strip_prefix(content_root) {
                    next_path = Some(relative.to_path_buf());
                }
            }
        }
    });

    ui.separator();

    if files.is_empty() && folders.is_empty() {
        ui.weak("Папка пуста.");
    } else {
        ui.vertical(|ui| {
            for (name, path) in &files {
                let Some(relative_path) = path.strip_prefix(content_root).ok() else {
                    continue;
                };

                if let Some(id) = registry.id_for_path(relative_path) {
                    if let Some(record) = registry.get(id) {
                        let label = format!(
                            "📄 {}  ·  {:?}",
                            name,
                            record.metadata.kind,
                        );

                        let response = ui
                            .selectable_label(*selected_asset == Some(id), label)
                            .on_hover_text(format!("AssetId: {:032x}", id.0));

                        if response.clicked() {
                            *selected_asset = Some(id);
                        }
                    }
                } else {
                    ui.horizontal(|ui| {
                        ui.label(format!("📄 {name}"));
                        ui.weak("Не зарегистрирован");
                    });
                }
            }
        });
    }

    next_path
}
