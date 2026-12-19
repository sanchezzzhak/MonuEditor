use bevy_egui::egui;
use egui_dock::{DockArea, Style, TabViewer};
use super::workspace::{EditorTab, WorkspaceManager};
use crate::engine::world_io::ProjectManager;
use crate::editor::commands::ProjectCommand;
use bevy::prelude::{Query, MessageWriter};
use crate::editor::selection::{EditorSelection};
use crate::editor::viewport::{
    ViewportArea,
    ViewportInteraction,
};

struct MonuTabViewer<'a, 'w, 's> {
    selection: &'a mut EditorSelection,
    interaction: &'a mut ViewportInteraction,
    viewport_area: &'a mut ViewportArea,
    project_manager: &'a ProjectManager,
    project_commands: &'a mut MessageWriter<'w, ProjectCommand>,
    brush: &'a mut crate::editor::sculpting::TerrainBrush,
    terrain_roots: &'a Query<
    'w,
    's,
    (
        &'static crate::engine::terrain::TerrainRoot,
        &'static crate::engine::terrain::TerrainSettings,
    ),
    >,
    active_terrain: &'a crate::editor::sculpting::ActiveTerrain,
    terrain_commands: &'a mut MessageWriter<'w, crate::editor::terrain_manager::TerrainManagerCommand>,
    paint_brush: &mut crate::editor::sculpting::TerrainPaintBrush,
    cut_tool: &mut crate::editor::sculpting::TerrainCutTool,
    material_lib: &crate::engine::materials::MaterialLibrary,
    cam_cell: big_space::prelude::CellCoord,
    chunks_q: &Query<'_, '_, (&crate::engine::terrain::TerrainChunk, &crate::engine::terrain::TerrainHeightmap)>,
    preview_state: &mut super::heightmap_preview::HeightmapPreviewState,
    chunk_coords: [bevy::math::IVec2],
    settings: &crate::engine::settings::LevelSettings,
    camera_commands: &mut MessageWriter<'_, crate::editor::commands::EditorCommand>,
    cam_tf: bevy::transform::components::Transform,
}

impl egui_dock::TabViewer for MonuTabViewer<'_, '_, '_> {
    type Tab = EditorTab;

    fn clear_background(&self, tab: &Self::Tab) -> bool {
        !matches!(tab, EditorTab::Viewport)
    }

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::new(("monu_editor_tab", *tab as u8))
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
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
                super::world_panels::draw_output(ui);
            }

            EditorTab::LevelManager => {
                super::world_panels::draw_level_manager(
                    ui,
                    self.project_manager,
                    self.project_commands,
                );
            }

            EditorTab::TerrainTools => {
                super::terrain_panels::draw_terrain_tools(
                    ui,
                    self.brush,
                    self.cut_tool,
                    self.interaction
                )
            }

            EditorTab::TerrainManager => {
                super::terrain_panels::draw_terrain_manager(
                    ui,
                    self.terrain_roots,
                    self.active_terrain,
                    self.terrain_commands,
                );
            }

            EditorTab::CaveEditor => {
                super::terrain_panels::draw_cave_editor(ui);
            }


            EditorTab::WorldOutliner => {
                super::entity_panels::draw_world_outliner(
                    ui,
                    self.selection,
                );
            }

            EditorTab::Details => {
                super::entity_panels::draw_details(
                    ui,
                    self.selection,
                );
            }

            EditorTab::WorldSettings => {
                super::world_panels::draw_world_settings(ui);
            }

            EditorTab::MaskEditor => {
                super::terrain_panels::draw_mask_editor(
                    ui, self.interaction,
                    self.paint_brush,
                    self.active_terrain,
                    self.material_lib,
                    self.terrain_commands
                )
            }

            EditorTab::HeightmapPreview => {
                super::terrain_panels::draw_heightmap_preview(
                    ui,
                    self.active_terrain.id,
                    self.cam_cell,
                    self.chunks_q,
                    self.preview_state,
                );
            }

            EditorTab::Navigation => {
                super::terrain_panels::draw_navigation(
                    ui,
                    self.settings,
                    self.camera_commands,
                    &self.chunk_coords,
                    self.cam_tf,
                    self.cam_cell,
                );
            }

            EditorTab::PrefabStage => {
                super::asset_panels::draw_prefab_stage(ui);
            }

            EditorTab::PrefabOutliner => {
                super::asset_panels::draw_prefab_outliner(ui);
            }

            EditorTab::PrefabDetails => {
                super::asset_panels::draw_prefab_details(ui);
            }

            EditorTab::MaterialGraph => {
                super::asset_panels::draw_material_graph(ui);
            }

            EditorTab::MaterialParameters => {
                super::asset_panels::draw_material_parameters(ui);
            }

            EditorTab::MaterialPreview => {
                super::asset_panels::draw_material_preview(ui);
            }

            EditorTab::MaterialOutput => {
                super::asset_panels::draw_material_output(ui);
            }

            EditorTab::AnimationGraph => {
                super::asset_panels::draw_animation_graph(ui);
            }

            EditorTab::AnimationTimeline => {
                super::asset_panels::draw_animation_timeline(ui);
            }

            EditorTab::Skeleton => {
                super::asset_panels::draw_skeleton(ui);
            }
        }
    }
}


pub fn show_workspace_dock<'a, 'w>(
    ui: &mut egui::Ui,
    workspaces: &mut WorkspaceManager,
    selection: &mut EditorSelection,
    interaction: &mut ViewportInteraction,
    viewport_area: &mut ViewportArea,
    project_manager: &'a ProjectManager,
    project_commands: &'a mut MessageWriter<'w, ProjectCommand>,
    style: &Style,
    brush: &mut crate::editor::sculpting::TerrainBrush,
    terrain_roots: &Query<'w, 'w,
    (
        &'static crate::engine::terrain::TerrainRoot,
        &'static crate::engine::terrain::TerrainSettings,
    )>,
    active_terrain: &'a crate::editor::sculpting::ActiveTerrain,
    terrain_commands: &'a mut MessageWriter<'w, crate::editor::terrain_manager::TerrainManagerCommand>,
) {
    let dock = workspaces.active_dock_mut();

    let mut viewer = MonuTabViewer {
        selection,
        interaction,
        viewport_area,
        project_manager,
        project_commands,
        brush,
        terrain_roots,
        active_terrain,
        terrain_commands,
        paint_brush: todo!(),
        cut_tool: todo!(),
        material_lib: todo!(),
        cam_cell: todo!(),
        chunks_q: todo!(),
        preview_state: todo!(),
        chunk_coords: todo!(),
        settings: todo!(),
        camera_commands: todo!(),
        cam_tf: todo!(),
    };

    DockArea::new(dock)
        .style(style.clone())
        .show_inside(ui, &mut viewer);
}

