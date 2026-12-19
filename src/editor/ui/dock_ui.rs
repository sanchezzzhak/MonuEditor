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
    paint_brush: &'a mut crate::editor::sculpting::TerrainPaintBrush,
    cut_tool: &'a mut crate::editor::sculpting::TerrainCutTool,
    material_lib: &'a crate::engine::materials::MaterialLibrary,
    camera: Option<(
        bevy::transform::components::Transform,
        big_space::prelude::CellCoord,
    )>,
    chunks_q: &'a Query<
    'w,
    's,
    (
        &'static crate::engine::terrain::TerrainChunk,
        &'static crate::engine::terrain::TerrainHeightmap,
    ),
    >,
    preview_state: &'a mut super::heightmap_preview::HeightmapPreviewState,
    chunk_coords: Vec<bevy::math::IVec2>,
    settings: &'a crate::engine::settings::LevelSettings,
    camera_commands: &'a mut MessageWriter<'w, crate::editor::commands::EditorCommand>,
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
                if let Some((_, cam_cell)) = &self.camera {
                    super::terrain_panels::draw_heightmap_preview(
                        ui,
                        self.active_terrain.id,
                        cam_cell.clone(),
                        self.chunks_q,
                        self.preview_state,
                    );
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.weak("Camera unavailable.");
                    });
                }
            }

            EditorTab::Navigation => {
                if let Some((cam_tf, cam_cell)) = &self.camera {
                    super::terrain_panels::draw_navigation(
                        ui,
                        self.settings,
                        self.camera_commands,
                        &self.chunk_coords,
                        cam_tf.clone(),
                        cam_cell.clone(),
                    );
                } else {
                    ui.centered_and_justified(|ui| {
                        ui.weak("Camera unavailable.");
                    });
                }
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


pub fn show_workspace_dock<'a, 'w, 's>(
    ui: &mut egui::Ui,
    workspaces: &mut WorkspaceManager,
    selection: &'a mut EditorSelection,
    interaction: &'a mut ViewportInteraction,
    viewport_area: &'a mut ViewportArea,
    project_manager: &'a ProjectManager,
    project_commands: &'a mut MessageWriter<'w, ProjectCommand>,
    style: &Style,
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
    terrain_commands: &'a mut MessageWriter<
    'w,
    crate::editor::terrain_manager::TerrainManagerCommand,
    >,
    paint_brush: &'a mut crate::editor::sculpting::TerrainPaintBrush,
    cut_tool: &'a mut crate::editor::sculpting::TerrainCutTool,
    material_lib: &'a crate::engine::materials::MaterialLibrary,
    camera: Option<(
        &bevy::transform::components::Transform,
        &big_space::prelude::CellCoord,
    )>,
    chunks_q: &'a Query<
    'w,
    's,
    (
        &'static crate::engine::terrain::TerrainChunk,
        &'static crate::engine::terrain::TerrainHeightmap,
    ),
    >,
    preview_state: &'a mut super::heightmap_preview::HeightmapPreviewState,
    settings: &'a crate::engine::settings::LevelSettings,
    camera_commands: &'a mut MessageWriter<
    'w,
    crate::editor::commands::EditorCommand,
    >,
) {
    let chunk_coords: Vec<bevy::math::IVec2> = chunks_q
        .iter()
        .filter(|(chunk, _)| {
            active_terrain.id.is_none_or(|id| chunk.terrain_id == id)
        })
        .map(|(chunk, _)| chunk.coord)
        .collect();

    let camera = camera.map(|(transform, cell)| {
        (transform.clone(), cell.clone())
    });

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
        paint_brush,
        cut_tool,
        material_lib,
        camera,
        chunks_q,
        preview_state,
        chunk_coords,
        settings,
        camera_commands,
    };

    DockArea::new(dock)
        .style(style.clone())
        .show_inside(ui, &mut viewer);
}

