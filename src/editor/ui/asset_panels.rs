
use bevy_egui::egui;

use super::theme::MonuPalette;

// ── Prefab ──────────────────────────────────────────

pub(super) fn draw_prefab_stage(ui: &mut egui::Ui) {
    panel_heading(ui, "PREFAB VIEWPORT");

    ui.centered_and_justified(|ui| {
        ui.weak("Prefab preview.");
    });
}

pub(super) fn draw_prefab_outliner(ui: &mut egui::Ui) {
    panel_heading(ui, "PREFAB OUTLINER");
    ui.label("Root");
    ui.label("Components");
}

pub(super) fn draw_prefab_details(ui: &mut egui::Ui) {
    panel_heading(ui, "PREFAB DETAILS");
    ui.weak("Prefab properties.");
}

// ── Materials ───────────────────────────────────────

pub(super) fn draw_material_graph(ui: &mut egui::Ui) {
    panel_heading(ui, "MATERIAL GRAPH");

    ui.centered_and_justified(|ui| {
        ui.weak("Material node editor.");
    });
}

pub(super) fn draw_material_parameters(ui: &mut egui::Ui) {
    panel_heading(ui, "MATERIAL PARAMETERS");
    ui.weak("Material properties.");
}

pub(super) fn draw_material_preview(ui: &mut egui::Ui) {
    panel_heading(ui, "MATERIAL PREVIEW");
    ui.weak("Preview will be connected.");
}

pub(super) fn draw_material_output(ui: &mut egui::Ui) {
    panel_heading(ui, "MATERIAL OUTPUT");
    ui.weak("Shader output.");
}

// ── Animation ───────────────────────────────────────

pub(super) fn draw_animation_graph(ui: &mut egui::Ui) {
    panel_heading(ui, "ANIMATION GRAPH");
    ui.weak("Animation state graph.");
}

pub(super) fn draw_animation_timeline(ui: &mut egui::Ui) {
    panel_heading(ui, "TIMELINE");
    ui.weak("Animation tracks.");
}

pub(super) fn draw_skeleton(ui: &mut egui::Ui) {
    panel_heading(ui, "SKELETON");
    ui.weak("Skeleton hierarchy.");
}

// ── Shared ──────────────────────────────────────────

fn panel_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
        .strong()
        .size(11.0)
        .color(MonuPalette::TEXT),
    );
    ui.separator();
}
