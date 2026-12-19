
use bevy::prelude::*;
use bevy::ecs::system::SystemParam;
use bevy_egui::{egui, EguiContexts};
use super::{
    chrome,
    content_drawer,
    dock_ui,
    status_bar,
    theme::MonuPalette,
    workspace,
};
use crate::editor::sculpting::TerrainBrush;
use crate::editor::selection::EditorSelection;
use crate::editor::ui::theme;
use crate::editor::viewport::{ViewportArea, ViewportInteraction};

#[derive(SystemParam)]
pub(super) struct EditorUiParams<'w, 's> {
    contexts: EguiContexts<'w, 's>,
    interaction: ResMut<'w, ViewportInteraction>,
    viewport_area: ResMut<'w, ViewportArea>,
    selection: ResMut<'w, EditorSelection>,
    workspaces: ResMut<'w, workspace::WorkspaceManager>,
    global_windows: ResMut<'w, workspace::GlobalEditorWindows>,
    bookmarks: ResMut<'w, status_bar::CameraBookmarks>,
    camera_query: Query<
    'w,
    's,
    (
        &'static Transform,
        &'static big_space::prelude::CellCoord,
    ),
    With<crate::editor::camera::FlyCamera>,
    >,
    project_manager: Res<'w, crate::engine::world_io::ProjectManager>,
    project_commands: MessageWriter<'w, crate::editor::commands::ProjectCommand>,
    asset_commands: MessageWriter<'w, crate::editor::commands::AssetCommand>,
    camera_commands: MessageWriter<'w, crate::editor::commands::EditorCommand>,
    performance: Local<'s, status_bar::PerformanceStats>,
    tasks: Res<'w, crate::engine::core::BackgroundTasks>,
    settings: Res<'w, crate::engine::settings::LevelSettings>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    storage: Res<'w, crate::engine::assets::AssetStorage>,
    registry: Res<'w, crate::engine::assets::AssetRegistry>,
    dock_style: Res<'w, theme::EditorDockStyle>,
    scene_dirty: Res<'w, crate::engine::scene::SceneDirtyState>,
    brush: ResMut<'w, TerrainBrush>,
    terrain_roots: Query<'w, 's, (
        &'static crate::engine::terrain::TerrainRoot,
        &'static crate::engine::terrain::TerrainSettings,
    )>,
    active_terrain: Res<'w, crate::editor::sculpting::ActiveTerrain>,
    terrain_commands: MessageWriter< 'w, crate::editor::terrain_manager::TerrainManagerCommand>,
    cut_tool: ResMut<'w, crate::editor::sculpting::TerrainCutTool>,
    paint_brush: ResMut<'w, crate::editor::sculpting::TerrainPaintBrush>,
    preview_state: ResMut<'w, super::heightmap_preview::HeightmapPreviewState>,
    material_lib: Res<'w, crate::engine::materials::MaterialLibrary>,
    chunks_q: Query<'w, 's, (
        &'static crate::engine::terrain::TerrainChunk,
        &'static crate::engine::terrain::TerrainHeightmap
    )>,
}

pub(super) fn draw_editor_ui(params: EditorUiParams) -> Result {
    let EditorUiParams {
        mut contexts,
        mut interaction,
        mut viewport_area,
        mut selection,
        mut workspaces,
        mut global_windows,
        mut bookmarks,
        camera_query,
        project_manager,
        mut project_commands,
        mut asset_commands,
        mut camera_commands,
        mut performance,
        tasks,
        settings,
        keys,
        storage,
        registry,
        dock_style,
        scene_dirty,
        mut brush,
        terrain_roots,
        active_terrain,
        mut terrain_commands,
        chunks_q,
        material_lib,
        mut preview_state,
        mut paint_brush,
        mut cut_tool
    } = params;

    let ctx = contexts.ctx_mut()?;

    content_drawer::draw(
        ctx,
        &mut global_windows,
        storage.content_dir(),
        &registry,
        &mut asset_commands,
    );

    status_bar::handle_camera_bookmark_shortcuts(
        ctx,
        &keys,
        &camera_query,
        &settings,
        &mut bookmarks,
        &mut camera_commands,
    );

    status_bar::update_performance_stats(ctx, &mut performance);

    let screen_size = ctx.content_rect().size();

    egui::Area::new(egui::Id::new("monu_editor_root"))
        .fixed_pos(egui::Pos2::ZERO)
        .order(egui::Order::Background)
        .show(ctx, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin::ZERO)
                .show(ui, |ui| {
                    ui.set_min_size(screen_size);
                    ui.set_max_size(screen_size);

                    ui.with_layout(
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            
                            chrome::draw_top_menu(
                                ui,
                                &mut project_commands,
                            );

                            // chrome::draw_toolbar(
                            //     ui,
                            //     &mut interaction,
                            //     &mut selection,
                            // );

                            chrome::draw_workspace_bar(
                                ui,
                                &mut workspaces,
                                &mut global_windows,
                            );

                            let remaining = ui.available_size();
                            let status_height = 32.0;

                            let dock_size = egui::vec2(
                                remaining.x,
                                (remaining.y - status_height).max(0.0),
                            );

                            ui.allocate_ui_with_layout(
                                dock_size,
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_min_size(dock_size);
                                    viewport_area.rect = None;
                                    
                                    let camera = camera_query.iter().next();

                                    dock_ui::show_workspace_dock(
                                        ui,
                                        &mut workspaces,
                                        &mut selection,
                                        &mut interaction,
                                        &mut viewport_area,
                                        &project_manager,
                                        &mut project_commands,
                                        &dock_style.0,
                                        &mut brush,
                                        &terrain_roots,
                                        &active_terrain,
                                        &mut terrain_commands,
                                        &mut *paint_brush,
                                        &mut *cut_tool,
                                        &material_lib,
                                        camera,
                                        &chunks_q,
                                        &mut *preview_state,
                                        &settings,
                                        &mut camera_commands,
                                    );
                                },
                            );

                       

                            let content_open = global_windows
                                .content_browsers
                                .first()
                                .is_some_and(|browser| browser.open);

                            egui::Frame::new()
                                .fill(MonuPalette::BG_DARKEST)
                                .show(ui, |ui| {
                                    let toggle_content = status_bar::draw_status_bar(
                                        ui,
                                        workspaces.active.title(),
                                        &settings,
                                        &tasks,
                                        &mut bookmarks,
                                        camera,
                                        &mut camera_commands,
                                        &performance,
                                        content_open,
                                        scene_dirty.is_dirty(),
                                    );

                                    if toggle_content {
                                        if let Some(browser) =
                                            global_windows.content_browsers.first_mut()
                                        {
                                            browser.open = !browser.open;
                                        }
                                    }
                                });

                        },
                    );
                });
        });

    interaction.pointer_over_ui =
        ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();

    Ok(())
}
