
use bevy_egui::egui;
use egui_dock::{DockArea, Style, TabViewer};

use super::workspace::{EditorTab, WorkspaceManager};
use crate::editor::selection::EditorSelection;

struct MonuTabViewer<'a> {
    selection: &'a EditorSelection,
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
        match tab {
            EditorTab::Viewport => {
                ui.centered_and_justified(|ui| {
                    ui.label("3D Viewport");
                });
            }

            EditorTab::Hierarchy => {
                ui.heading("Hierarchy");
                ui.separator();

                ui.collapsing("World", |ui| {
                    ui.label("Terrain");
                    ui.label("Objects");
                    ui.label("Lights");
                    ui.label("Cameras");
                });

                ui.separator();

                if let Some(entity) = self.selection.primary {
                    ui.label(format!("Entity: {entity:?}"));
                    ui.label(format!(
                        "Selected: {}",
                        self.selection.entities.len()
                    ));
                } else {
                    ui.weak("Nothing selected");
                }
            }

            EditorTab::Inspector => {
                ui.heading("Inspector");
                ui.separator();

                if let Some(entity) = self.selection.primary {
                    ui.label("Selected entity");
                    ui.monospace(format!("{entity:?}"));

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
            }

            EditorTab::Output => {
                ui.heading("Output");
                ui.weak("Editor output will appear here.");
            }

            EditorTab::TerrainTools => {
                ui.heading("Terrain Tools");
                ui.label("Sculpt");
                ui.label("Smooth");
                ui.label("Flatten");
                ui.label("Paint");
            }

            EditorTab::TerrainLayers => {
                ui.heading("Terrain Layers");
                ui.weak("Terrain layer management will be connected here.");
            }

            EditorTab::Heightmap => {
                ui.heading("Heightmap");
                ui.weak("Heightmap tools will be connected here.");
            }

            EditorTab::MaterialGraph => {
                ui.heading("Material Graph");
                ui.weak("Node graph editor will be connected here.");
            }

            EditorTab::MaterialParameters => {
                ui.heading("Material Parameters");
                ui.weak("Material parameters will be connected here.");
            }

            EditorTab::MaterialPreview => {
                ui.heading("Material Preview");
                ui.weak("Material preview will be connected here.");
            }

            EditorTab::MaterialOutput => {
                ui.heading("Material Output");
                ui.weak("Shader output will be connected here.");
            }

            EditorTab::PrefabComponents => {
                ui.heading("Prefab Components");
                ui.weak("Prefab components will be connected here.");
            }

            EditorTab::PrefabParameters => {
                ui.heading("Prefab Parameters");
                ui.weak("Prefab parameters will be connected here.");
            }

            EditorTab::AnimationTimeline => {
                ui.heading("Animation Timeline");
                ui.weak("Animation timeline will be connected here.");
            }

            EditorTab::AnimationGraph => {
                ui.heading("Animation Graph");
                ui.weak("Animation graph will be connected here.");
            }

            EditorTab::Skeleton => {
                ui.heading("Skeleton");
                ui.weak("Skeleton hierarchy will be connected here.");
            }
        }
    }
}

pub fn show_workspace_dock(
    ui: &mut egui::Ui,
    workspaces: &mut WorkspaceManager,
    selection: &EditorSelection,
) {
    let dock = workspaces.active_dock_mut();

    let mut viewer = MonuTabViewer { selection };

    DockArea::new(dock)
        .style(Style::from_egui(ui.style()))
        .show_inside(ui, &mut viewer);
}

