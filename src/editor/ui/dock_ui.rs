use bevy_egui::egui;
use egui_dock::{DockArea, Style, TabViewer};

use super::theme::MonuPalette;
use super::workspace::{EditorTab, WorkspaceManager};

use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{
    ActiveViewportTool,
    ViewportArea,
    ViewportInteraction,
};

struct MonuTabViewer<'a> {
    selection: &'a mut EditorSelection,
    interaction: &'a mut ViewportInteraction,
    viewport_area: &'a mut ViewportArea,
}

impl TabViewer for MonuTabViewer<'_> {
    type Tab = EditorTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::new(("monu_editor_tab", *tab as u8))
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        if !matches!(*tab, EditorTab::Viewport) {
            ui.painter().rect_filled(
                ui.max_rect(),
                0.0,
                MonuPalette::BG_PANEL,
            );
        }
        match tab {
            EditorTab::Viewport => {
                let rect = ui.max_rect();

                self.viewport_area.rect = Some([
                    rect.left(),
                    rect.top(),
                    rect.right(),
                    rect.bottom(),
                ]);

                egui::Area::new(egui::Id::new("monu_viewport_tools"))
                    .fixed_pos(rect.left_top() + egui::vec2(12.0, 12.0))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(MonuPalette::BG_PANEL)
                            .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
                            .inner_margin(egui::Margin::same(5))
                            .corner_radius(egui::CornerRadius::same(5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    viewport_tool(
                                        ui,
                                        "Select",
                                        self.selection.gizmo_mode == GizmoMode::Select,
                                        || self.selection.gizmo_mode = GizmoMode::Select,
                                    );

                                    viewport_tool(
                                        ui,
                                        "Move",
                                        self.selection.gizmo_mode == GizmoMode::Translate,
                                        || self.selection.gizmo_mode = GizmoMode::Translate,
                                    );

                                    viewport_tool(
                                        ui,
                                        "Rotate",
                                        self.selection.gizmo_mode == GizmoMode::Rotate,
                                        || self.selection.gizmo_mode = GizmoMode::Rotate,
                                    );

                                    viewport_tool(
                                        ui,
                                        "Scale",
                                        self.selection.gizmo_mode == GizmoMode::Scale,
                                        || self.selection.gizmo_mode = GizmoMode::Scale,
                                    );
                                });
                            });
                    });

                self.interaction.active_tool = ActiveViewportTool::SelectAndTransform;
            }

            EditorTab::Output => {
                panel_heading(ui, "OUTPUT");
                ui.weak("Build messages, warnings and editor logs.");
            }

            EditorTab::LevelManager => {
                panel_heading(ui, "LEVEL MANAGER");
                ui.label("World");
                ui.label("Levels");
                ui.label("Streaming");
            }

            EditorTab::TerrainTools => {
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

            EditorTab::TerrainManager => {
                panel_heading(ui, "TERRAIN MANAGER");
                ui.label("Terrain_001");
                ui.separator();
                ui.label("Chunks");
                ui.label("Resolution");
                ui.label("Height");
                ui.label("Generation");
            }

            EditorTab::CaveEditor => {
                panel_heading(ui, "CAVE SCULPTOR");
                ui.weak("Cave editing tools.");
            }

            EditorTab::WorldOutliner => {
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

                if let Some(entity) = self.selection.primary {
                    ui.separator();
                    ui.label(format!("Selected: {entity:?}"));
                }
            }

            EditorTab::Details => {
                panel_heading(ui, "DETAILS");

                if let Some(entity) = self.selection.primary {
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

            EditorTab::WorldSettings => {
                panel_heading(ui, "WORLD SETTINGS");
                ui.weak("World configuration.");
            }

            EditorTab::MaskEditor => {
                panel_heading(ui, "MASK EDITOR");
                ui.horizontal_wrapped(|ui| {
                    for layer in ["Grass", "Rock", "Snow", "Sand"] {
                        let _ = ui.selectable_label(layer == "Rock", layer);
                    }
                });
                ui.separator();
                ui.weak("Mask painting controls.");
            }

            EditorTab::HeightmapPreview => {
                panel_heading(ui, "HEIGHTMAP PREVIEW");
                ui.centered_and_justified(|ui| {
                    ui.weak("No active heightmap.");
                });
            }

            EditorTab::Navigation => {
                panel_heading(ui, "NAVIGATION");
                ui.horizontal(|ui| {
                    let _ = ui.selectable_label(true, "NavMesh");
                    let _ = ui.selectable_label(false, "Links");
                    let _ = ui.selectable_label(false, "Areas");
                });
                ui.weak("Navigation preview.");
            }

            EditorTab::PrefabStage => {
                panel_heading(ui, "PREFAB VIEWPORT");
                ui.centered_and_justified(|ui| {
                    ui.weak("Prefab preview.");
                });
            }

            EditorTab::PrefabOutliner => {
                panel_heading(ui, "PREFAB OUTLINER");
                ui.label("Root");
                ui.label("Components");
            }

            EditorTab::PrefabDetails => {
                panel_heading(ui, "PREFAB DETAILS");
                ui.weak("Prefab properties.");
            }

            EditorTab::MaterialGraph => {
                panel_heading(ui, "MATERIAL GRAPH");
                ui.centered_and_justified(|ui| {
                    ui.weak("Material node editor.");
                });
            }

            EditorTab::MaterialParameters => {
                panel_heading(ui, "MATERIAL PARAMETERS");
                ui.weak("Material properties.");
            }

            EditorTab::MaterialPreview => {
                panel_heading(ui, "MATERIAL PREVIEW");
                ui.weak("Preview will be connected.");
            }

            EditorTab::MaterialOutput => {
                panel_heading(ui, "MATERIAL OUTPUT");
                ui.weak("Shader output.");
            }

            EditorTab::AnimationGraph => {
                panel_heading(ui, "ANIMATION GRAPH");
                ui.weak("Animation state graph.");
            }

            EditorTab::AnimationTimeline => {
                panel_heading(ui, "TIMELINE");
                ui.weak("Animation tracks.");
            }

            EditorTab::Skeleton => {
                panel_heading(ui, "SKELETON");
                ui.weak("Skeleton hierarchy.");
            }
        }
    }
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

pub fn show_workspace_dock(
    ui: &mut egui::Ui,
    workspaces: &mut WorkspaceManager,
    selection: &mut EditorSelection,
    interaction: &mut ViewportInteraction,
    viewport_area: &mut ViewportArea,
) {
    let dock = workspaces.active_dock_mut();

    let mut viewer = MonuTabViewer {
        selection,
        interaction,
        viewport_area,
    };

    DockArea::new(dock)
        .style(Style::from_egui(ui.style()))
        .show_inside(ui, &mut viewer);
}

fn viewport_tool(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    on_click: impl FnOnce(),
) {
    if ui.selectable_label(active, label).clicked() {
        on_click();
    }
}
