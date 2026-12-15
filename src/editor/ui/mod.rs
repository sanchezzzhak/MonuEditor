
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};

use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};

pub struct EditorUiPlugin;

impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(EguiPlugin::default())
            .add_systems(EguiPrimaryContextPass, draw_editor_ui);
    }
}

fn draw_editor_ui(
    mut contexts: EguiContexts,
    mut interaction: ResMut<ViewportInteraction>,
    mut selection: ResMut<EditorSelection>,
) -> Result {
    let ctx = contexts.ctx_mut()?;

    let screen_size = ctx.content_rect().size();

    egui::Area::new(egui::Id::new("monu_editor_root"))
        .fixed_pos(egui::Pos2::ZERO)
        .default_size(screen_size)
        .show(ctx, |ui| {
            ui.set_min_size(screen_size);
        
    egui::Panel::top("monu_top_bar")
        .exact_size(34.0)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.heading("MONU");
                ui.separator();

                ui.menu_button("File", |ui| {
                    ui.label("Project commands");
                    ui.label("Save project — coming soon");
                });

                ui.menu_button("Edit", |ui| {
                    ui.label("Undo / Redo — coming soon");
                });

                ui.menu_button("Window", |ui| {
                    ui.label("Editor panels");
                });

                ui.menu_button("Help", |ui| {
                    ui.label("Monu Editor");
                });

                ui.separator();

                if ui.button("Save").clicked() {
                    info!("Save requested");
                }

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label("MONU ENGINE");
                    },
                );
            });
        });

    egui::Panel::top("monu_toolbar")
        .exact_size(38.0)
        .show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.label("Transform:");

                if ui.selectable_label(
                    selection.gizmo_mode == GizmoMode::Select,
                    "Select",
                ).clicked() {
                    selection.gizmo_mode = GizmoMode::Select;
                    interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                }

                if ui.selectable_label(
                    selection.gizmo_mode == GizmoMode::Translate,
                    "Move",
                ).clicked() {
                    selection.gizmo_mode = GizmoMode::Translate;
                    interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                }

                if ui.selectable_label(
                    selection.gizmo_mode == GizmoMode::Rotate,
                    "Rotate",
                ).clicked() {
                    selection.gizmo_mode = GizmoMode::Rotate;
                    interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                }

                if ui.selectable_label(
                    selection.gizmo_mode == GizmoMode::Scale,
                    "Scale",
                ).clicked() {
                    selection.gizmo_mode = GizmoMode::Scale;
                    interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                }

                ui.separator();
                ui.label("Terrain:");

                if ui.selectable_label(
                    interaction.active_tool == ActiveViewportTool::TerrainSculpt,
                    "Sculpt",
                ).clicked() {
                    interaction.active_tool = ActiveViewportTool::TerrainSculpt;
                }

                if ui.selectable_label(
                    interaction.active_tool == ActiveViewportTool::TerrainHoles,
                    "Holes",
                ).clicked() {
                    interaction.active_tool = ActiveViewportTool::TerrainHoles;
                }

                if ui.selectable_label(
                    interaction.active_tool == ActiveViewportTool::TerrainPaint,
                    "Paint",
                ).clicked() {
                    interaction.active_tool = ActiveViewportTool::TerrainPaint;
                }

                ui.separator();

                if ui.selectable_label(
                    interaction.active_tool == ActiveViewportTool::Place3DCursor,
                    "3D Cursor",
                ).clicked() {
                    interaction.active_tool = ActiveViewportTool::Place3DCursor;
                }
            });
        });

    egui::Panel::left("monu_hierarchy")
        .default_size(235.0)
        .resizable(true)
        .show(ui, |ui| {
            ui.heading("Hierarchy");
            ui.separator();

            ui.horizontal(|ui| {
                ui.label("Scene");
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label("+");
                    },
                );
            });

            ui.indent("scene_tree", |ui| {
                egui::CollapsingHeader::new("World")
                    .default_open(true)
                    .show(ui, |ui| {
                        ui.label("Terrain");
                        ui.label("Objects");
                        ui.label("Lights");
                        ui.label("Cameras");
                    });
            });

            ui.separator();
            ui.label("Selection");

            if let Some(entity) = selection.primary {
                ui.label(format!("Entity: {entity:?}"));
                ui.label(format!("Selected: {}", selection.entities.len()));
            } else {
                ui.weak("Nothing selected");
            }
        });
  

    egui::Panel::right("monu_inspector")
        .default_size(285.0)
        .resizable(true)
        .show(ui, |ui| {
            ui.heading("Inspector");
            ui.separator();

            if let Some(entity) = selection.primary {
                ui.label("Selected entity");
                ui.monospace(format!("{entity:?}"));

                ui.separator();
                ui.collapsing("Transform", |ui| {
                    ui.weak("Transform properties will be connected next.");
                });

                ui.collapsing("Components", |ui| {
                    ui.weak("Component inspection will be added later.");
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.weak("Select an object in the viewport.");
                });
            }
        });

    egui::Panel::bottom("monu_bottom_panel")
        .resizable(true)
        .default_size(190.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Content Browser");
                ui.separator();
                ui.label("Project");
                ui.label("Assets");
            });

            ui.separator();

            ui.horizontal_wrapped(|ui| {
                ui.group(|ui| {
                    ui.set_min_size(egui::vec2(90.0, 65.0));
                    ui.vertical_centered(|ui| {
                        ui.label("Folder");
                        ui.label("Scenes");
                    });
                });

                ui.group(|ui| {
                    ui.set_min_size(egui::vec2(90.0, 65.0));
                    ui.vertical_centered(|ui| {
                        ui.label("Folder");
                        ui.label("Terrain");
                    });
                });

                ui.group(|ui| {
                    ui.set_min_size(egui::vec2(90.0, 65.0));
                    ui.vertical_centered(|ui| {
                        ui.label("Folder");
                        ui.label("Materials");
                    });
                });

                ui.group(|ui| {
                    ui.set_min_size(egui::vec2(90.0, 65.0));
                    ui.vertical_centered(|ui| {
                        ui.label("Folder");
                        ui.label("Models");
                    });
                });
            });

            ui.separator();

            egui::CollapsingHeader::new("Output")
                .default_open(false)
                .show(ui, |ui| {
                    ui.weak("Editor output will appear here.");
                });
        });
    });

    interaction.pointer_over_ui =
        ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();

    Ok(())
}
