
use bevy_egui::egui;
use bevy::prelude::MessageWriter;
use crate::engine::world_io::ProjectManager;
use crate::editor::commands::ProjectCommand;
use super::theme::MonuPalette;

pub(super) fn draw_output(ui: &mut egui::Ui) {
    panel_heading(ui, "OUTPUT");
    ui.weak("Build messages, warnings and editor logs.");
}

pub(super) fn draw_level_manager(
    ui: &mut egui::Ui,
    projects: &ProjectManager,
    commands: &mut MessageWriter<ProjectCommand>,
) {
    panel_heading(ui, "LEVEL MANAGER");

    let Some(project) = projects.current() else {
        ui.weak("No project opened.");
        return;
    };

    ui.label(
        egui::RichText::new(format!("PROJECT: {}", project.manifest.name))
        .strong(),
    );

    ui.separator();
    ui.label("WORLDS");

    let active_world = project
        .active_world
        .as_ref()
        .map(|world| world.name.as_str());

    match projects.list_worlds() {
        Ok(worlds) => {
            if worlds.is_empty() {
                ui.weak("No worlds found.");
            }

            for world in worlds {
                let is_active = active_world == Some(world.as_str());

                if ui.selectable_label(is_active, &world).clicked()
                    && !is_active
                {
                    commands.write(ProjectCommand::OpenWorld {
                        name: world,
                    });
                }
            }
        }
        Err(error) => {
            ui.colored_label(
                egui::Color32::LIGHT_RED,
                error,
            );
        }
    }

    ui.separator();

    if let Some(active) = active_world {
        ui.label(format!("ACTIVE WORLD: {active}"));
    } else {
        ui.weak("No active world.");
    }
}

pub(super) fn draw_world_settings(ui: &mut egui::Ui) {
    panel_heading(ui, "WORLD SETTINGS");
    ui.weak("World configuration.");
}

fn panel_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
        .strong()
        .size(11.0)
        .color(MonuPalette::TEXT),
    );
    ui.separator();
}
