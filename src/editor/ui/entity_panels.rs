
use bevy_egui::egui;

use crate::editor::selection::EditorSelection;

pub(super) fn draw_world_outliner(
    ui: &mut egui::Ui,
    selection: &EditorSelection,
) {
    panel_heading(ui, "WORLD OUTLINER");

    ui.horizontal(|ui| {
        ui.label("Search");
        ui.text_edit_singleline(&mut String::new());
    });

    ui.separator();

    ui.collapsing("World", |ui| {
        ui.label("Terrain");
        ui.label("Objects");
        ui.label("Lights");
        ui.label("Cameras");
    });

    if let Some(entity) = selection.primary {
        ui.separator();
        ui.label(format!("Selected: {entity:?}"));
    }
}

pub(super) fn draw_details(
    ui: &mut egui::Ui,
    selection: &EditorSelection,
) {
    panel_heading(ui, "DETAILS");

    if let Some(entity) = selection.primary {
        ui.monospace(format!("{entity:?}"));
        ui.separator();

        ui.collapsing("Transform", |ui| {
            ui.weak("Transform properties will be connected.");
        });

        ui.collapsing("Components", |ui| {
            ui.weak("Component inspector will be connected.");
        });
    } else {
        ui.weak("Select an object in World Outliner.");
    }
}

fn panel_heading(
    ui: &mut egui::Ui,
    title: &str,
) {
    ui.label(
        egui::RichText::new(title)
        .strong()
        .size(11.0)
        .color(egui::Color32::from_rgb(145, 153, 165)),
    );
    ui.separator();
}
