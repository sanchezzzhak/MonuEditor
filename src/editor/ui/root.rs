
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use super::{
    chrome,
    content_drawer,
    dock_ui,
    status_bar,
    theme::MonuPalette,
    workspace,
};

use crate::editor::selection::EditorSelection;
use crate::editor::ui::theme;
use crate::editor::viewport::{ViewportArea, ViewportInteraction};

pub(super) fn draw_editor_ui(
    mut contexts: EguiContexts,
    mut interaction: ResMut<ViewportInteraction>,
    mut viewport_area: ResMut<ViewportArea>,
    mut selection: ResMut<EditorSelection>,
    mut workspaces: ResMut<workspace::WorkspaceManager>,
    mut global_windows: ResMut<workspace::GlobalEditorWindows>,
    mut bookmarks: ResMut<status_bar::CameraBookmarks>,
    camera_query: Query<
    (&Transform, &big_space::prelude::CellCoord),
    With<crate::editor::camera::FlyCamera>,
    >,
    mut asset_commands: MessageWriter<crate::editor::commands::AssetCommand>,
    mut camera_commands: MessageWriter<crate::editor::commands::EditorCommand>,
    mut performance: Local<status_bar::PerformanceStats>,
    tasks: Res<crate::engine::core::BackgroundTasks>,
    settings: Res<crate::engine::settings::LevelSettings>,
    keys: Res<ButtonInput<KeyCode>>,
    storage: Res<crate::engine::assets::AssetStorage>,
    registry: Res<crate::engine::assets::AssetRegistry>,
    dock_style: Res<theme::EditorDockStyle>,
) -> Result {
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
                            chrome::draw_top_menu(ui);
                            chrome::draw_toolbar(
                                ui,
                                &mut interaction,
                                &mut selection,
                            );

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

                                    dock_ui::show_workspace_dock(
                                        ui,
                                        &mut workspaces,
                                        &mut selection,
                                        &mut interaction,
                                        &mut viewport_area,
                                        &dock_style.0,
                                    );
                                },
                            );

                            let camera = camera_query.iter().next();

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
