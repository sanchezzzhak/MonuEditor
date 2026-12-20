
use bevy::prelude::World;
use bevy_egui::egui;
use crate::engine::project::{
    ActiveLevel,
    ProjectCommand,
    ProjectDescriptor,
    WorldStreamState,
};
use std::fs;

/// Окно управления уровнями проекта.
pub fn draw_exclusive(
    ui: &mut egui::Ui,
    world: &World,
    pending_commands: &mut Vec<ProjectCommand>,
) {
    ui.heading("Level Manager");
    ui.separator();

    // Получаем путь открытого проекта.
    let project_file = world
        .get_resource::<WorldStreamState>()
        .and_then(|state| state.current_project_file.clone());

    let Some(project_file) = project_file else {
        ui.weak("Сначала открой или создай проект.");
        return;
    };

    // Получаем ID активного уровня.
    let active_level_id = world
        .get_resource::<ActiveLevel>()
        .map(|level| level.id);

    // Читаем список уровней из главного дескриптора проекта.
    let project_text = match fs::read_to_string(&project_file) {
        Ok(text) => text,
        Err(err) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                format!("Не удалось прочитать проект: {err}"),
            );
            return;
        }
    };

    let descriptor = match ron::from_str::<ProjectDescriptor>(&project_text) {
        Ok(descriptor) => descriptor,
        Err(err) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                format!("Ошибка дескриптора проекта: {err}"),
            );
            return;
        }
    };

    ui.horizontal(|ui| {
        ui.label("Проект:");
        ui.strong(&descriptor.name);
    });

    ui.horizontal(|ui| {
        ui.label("Всего уровней:");
        ui.strong(descriptor.levels.len().to_string());
    });

    ui.separator();

    if descriptor.levels.is_empty() {
        ui.weak("В проекте пока нет уровней.");
        return;
    }

    for level in &descriptor.levels {
        let is_active = Some(level.id) == active_level_id;
        let is_base = level.id == descriptor.base_level_id;

        egui::Frame::group(ui.style())
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.strong(&level.name);

                            if is_active {
                                ui.colored_label(
                                    egui::Color32::LIGHT_GREEN,
                                    "ACTIVE",
                                );
                            }

                            if is_base {
                                ui.colored_label(
                                    egui::Color32::LIGHT_BLUE,
                                    "BASE",
                                );
                            }
                        });

                        ui.small(format!("ID: {:016x}", level.id.0));
                        ui.small(format!(
                            "Манифест: {}",
                            level.manifest.display()
                        ));
                    });

                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            if is_active {
                                ui.add_enabled(
                                    false,
                                    egui::Button::new("Открыт"),
                                );
                            } else if ui.button("Открыть").clicked() {
                                pending_commands.push(
                                    ProjectCommand::SwitchLevel(level.id),
                                );
                            }
                        },
                    );
                });
            });

        ui.add_space(4.0);
    }
}
