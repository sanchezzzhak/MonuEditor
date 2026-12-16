
use bevy_egui::egui;

use super::theme::MonuPalette;

pub(super) fn draw_output(ui: &mut egui::Ui) {
    panel_heading(ui, "OUTPUT");
    ui.weak("Build messages, warnings and editor logs.");
}

pub(super) fn draw_level_manager(ui: &mut egui::Ui) {
    panel_heading(ui, "LEVEL MANAGER");
    ui.label("World");
    ui.label("Levels");
    ui.label("Streaming");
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
