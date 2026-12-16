
use bevy_egui::egui;
use crate::engine::world_io::ProjectManager;
use crate::editor::commands::ProjectCommand;
use super::theme::MonuPalette;
use bevy::prelude::{Query, MessageWriter};
use crate::editor::sculpting::ActiveTerrain;
use crate::editor::terrain_manager::TerrainManagerCommand;
use crate::engine::terrain::{TerrainRoot, TerrainSettings};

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

    let worlds_result = projects.list_worlds();
    let existing_worlds = worlds_result.as_deref().unwrap_or(&[]);

    draw_create_world_form(ui, existing_worlds, commands);

    let active_world = project
        .active_world
        .as_ref()
        .map(|world| world.name.as_str());

    draw_worlds_list(ui, worlds_result, active_world, commands);

    ui.separator();
    draw_active_world_footer(ui, active_world);
}

fn draw_create_world_form(
    ui: &mut egui::Ui,
    existing_worlds: &[String],
    commands: &mut MessageWriter<ProjectCommand>,
) {
    let new_world_id = ui.make_persistent_id("level_manager_new_world_name");

    let mut new_world_name = ui
        .ctx()
        .data(|data| data.get_temp::<String>(new_world_id))
        .unwrap_or_default();

    ui.horizontal(|ui| {
        let input_response = ui.add(
            egui::TextEdit::singleline(&mut new_world_name)
            .hint_text("New world name")
            .desired_width(160.0),
        );

        let trimmed = new_world_name.trim();
        let can_create = !trimmed.is_empty()
            && validate_world_name(trimmed, existing_worlds).is_none();

        let enter_pressed = input_response.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let create_clicked = ui
            .add_enabled(can_create, egui::Button::new("+ Create"))
            .clicked();

        if can_create && (create_clicked || enter_pressed) {
            commands.write(ProjectCommand::CreateWorld {
                name: trimmed.to_owned(),
            });
            new_world_name.clear();
        }
    });

    if let Some(error) = validate_world_name(new_world_name.trim(), existing_worlds) {
        ui.colored_label(egui::Color32::LIGHT_RED, error);
    }

    ui.ctx().data_mut(|data| {
        data.insert_temp(new_world_id, new_world_name);
    });
}


fn validate_world_name(
    trimmed_name: &str,
    existing_worlds: &[String],
) -> Option<&'static str> {
    if trimmed_name.is_empty() {
        return None;
    }

    const FORBIDDEN_CHARS: [char; 9] = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if trimmed_name.chars().any(|c| FORBIDDEN_CHARS.contains(&c)) {
        return Some("Name contains invalid characters.");
    }

    if existing_worlds
        .iter()
        .any(|w| w.eq_ignore_ascii_case(trimmed_name))
    {
        return Some("World with this name already exists.");
    }

    None
}

fn draw_worlds_list(
    ui: &mut egui::Ui,
    worlds_result: Result<Vec<String>, String>, // замените тип ошибки на ваш, если отличается
    active_world: Option<&str>,
    commands: &mut MessageWriter<ProjectCommand>,
) {
    match worlds_result {
        Ok(worlds) => {
            if worlds.is_empty() {
                ui.weak("No worlds found.");
                return;
            }

            for world in worlds {
                let is_active = active_world == Some(world.as_str());

                if ui.selectable_label(is_active, &world).clicked() && !is_active {
                    commands.write(ProjectCommand::OpenWorld { name: world });
                }
            }
        }
        Err(error) => {
            ui.colored_label(egui::Color32::LIGHT_RED, error);
        }
    }
}

fn draw_active_world_footer(ui: &mut egui::Ui, active_world: Option<&str>) {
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
