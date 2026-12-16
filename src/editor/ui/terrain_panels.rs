
use bevy_egui::egui;

pub(super) fn draw_terrain_tools(ui: &mut egui::Ui) {
    panel_heading(ui, "TERRAIN TOOLS");
    ui.label("Sculpt");
    ui.label("Smooth");
    ui.label("Flatten");
    ui.label("Erosion");
    ui.separator();
    ui.label("Paint");
    ui.label("Holes");
    ui.label("Selection");
}

pub(super) fn draw_terrain_manager(ui: &mut egui::Ui) {
    panel_heading(ui, "TERRAIN MANAGER");
    ui.label("Terrain_001");
    ui.separator();
    ui.label("Chunks");
    ui.label("Resolution");
    ui.label("Height");
    ui.label("Generation");
}

pub(super) fn draw_cave_editor(ui: &mut egui::Ui) {
    panel_heading(ui, "CAVE SCULPTOR");
    ui.weak("Cave editing tools.");
}

pub(super) fn draw_mask_editor(ui: &mut egui::Ui) {
    panel_heading(ui, "MASK EDITOR");
    ui.horizontal_wrapped(|ui| {
        for layer in ["Grass", "Rock", "Snow", "Sand"] {
            let _ = ui.selectable_label(layer == "Rock", layer);
        }
    });
    ui.separator();
    ui.weak("Mask painting controls.");
}

pub(super) fn draw_heightmap_preview(ui: &mut egui::Ui) {
    panel_heading(ui, "HEIGHTMAP PREVIEW");
    ui.centered_and_justified(|ui| {
        ui.weak("No active heightmap.");
    });
}

pub(super) fn draw_navigation(ui: &mut egui::Ui) {
    panel_heading(ui, "NAVIGATION");
    ui.horizontal(|ui| {
        let _ = ui.selectable_label(true, "NavMesh");
        let _ = ui.selectable_label(false, "Links");
        let _ = ui.selectable_label(false, "Areas");
    });
    ui.weak("Navigation preview.");
}

fn panel_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
        .strong()
        .size(11.0)
        .color(egui::Color32::from_rgb(145, 153, 165)),
    );
    ui.separator();
}
