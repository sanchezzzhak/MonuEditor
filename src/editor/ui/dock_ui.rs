use bevy_egui::egui;
use egui_dock::{DockArea, Style, TabViewer};

use super::theme::MonuPalette;
use super::workspace::{EditorTab, WorkspaceManager};

use crate::editor::selection::{EditorSelection};
use crate::editor::viewport::{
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
                super::dock_panels::draw_viewport(
                    ui,
                    self.selection,
                    self.interaction,
                    self.viewport_area,
                );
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
                super::terrain_panels::draw_terrain_tools(ui);
            }

            EditorTab::TerrainManager => {
                super::terrain_panels::draw_terrain_manager(ui);
            }

            EditorTab::CaveEditor => {
                super::terrain_panels::draw_cave_editor(ui);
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
                super::terrain_panels::draw_mask_editor(ui);
            }

            EditorTab::HeightmapPreview => {
                super::terrain_panels::draw_heightmap_preview(ui);
            }

            EditorTab::Navigation => {
                super::terrain_panels::draw_navigation(ui);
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
