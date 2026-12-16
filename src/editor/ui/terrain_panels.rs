
use bevy_egui::egui;
use crate::editor::sculpting::{TerrainBrush, TerrainBrushMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};

pub(super) fn draw_terrain_tools(
    ui: &mut egui::Ui,
    brush: &mut TerrainBrush,
    interaction: &mut ViewportInteraction,
) {
    panel_heading(ui, "TERRAIN TOOLS");

    let active = interaction.active_tool == ActiveViewportTool::TerrainSculpt;

    if ui.selectable_label(active, "Sculpt mode").clicked() {
        interaction.active_tool = if active {
            ActiveViewportTool::SelectAndTransform
        } else {
            ActiveViewportTool::TerrainSculpt
        };
    }

    ui.checkbox(&mut brush.enabled, "Enable brush");

    ui.separator();
    ui.label("Brush mode");

    ui.horizontal_wrapped(|ui| {
        for (mode, label) in [
            (TerrainBrushMode::Raise, "Raise"),
            (TerrainBrushMode::Lower, "Lower"),
            (TerrainBrushMode::Smooth, "Smooth"),
            (TerrainBrushMode::Flatten, "Flatten"),
        ] {
            ui.selectable_value(&mut brush.mode, mode, label);
        }
    });

    ui.separator();

    ui.label(format!("Radius: {:.1}", brush.radius));
    ui.add(egui::Slider::new(&mut brush.radius, 1.0..=500.0));

    ui.label(format!("Strength: {:.1}", brush.strength));
    ui.add(egui::Slider::new(&mut brush.strength, 0.1..=100.0));

    ui.label(format!("Falloff: {:.2}", brush.falloff));
    ui.add(egui::Slider::new(&mut brush.falloff, 0.1..=5.0));

    if brush.mode == TerrainBrushMode::Flatten {
        ui.separator();
        ui.label(format!("Target height: {:.1}", brush.target_height));
        ui.add(egui::Slider::new(
            &mut brush.target_height,
            -1000.0..=1000.0,
        ));
    }

    ui.separator();
    ui.weak("Paint, holes and erosion are not connected yet.");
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
