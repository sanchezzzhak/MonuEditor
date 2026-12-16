pub mod dock;
pub mod workspace;
pub mod dock_ui;
pub mod dock_panels;
pub mod world_panels;
pub mod asset_panels;
pub mod terrain_panels;
pub mod entity_panels;
pub mod status_bar;
pub mod theme;
pub mod chrome;
pub mod content_drawer;

use bevy::prelude::*;
use bevy_egui::{
    egui,
    EguiContexts,
    EguiPlugin,
    EguiPrimaryContextPass,
    EguiGlobalSettings,
    PrimaryEguiContext,
};

use theme::MonuPalette;
use crate::editor::selection::EditorSelection;
use crate::editor::viewport::{ViewportArea, ViewportInteraction};

pub struct EditorUiPlugin;

impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<workspace::WorkspaceManager>()
            .init_resource::<status_bar::CameraBookmarks>()
            .init_resource::<workspace::GlobalEditorWindows>()
            .add_plugins(EguiPlugin::default())
            .add_systems(PreStartup, disable_auto_egui_context)
            .add_systems(Update, attach_primary_egui_context)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    theme::setup_editor_theme.run_if(run_once),
                    draw_editor_ui,
                )
                .chain(),
            );
    }
}

/// Не позволяем Egui самостоятельно выбирать камеру.
fn disable_auto_egui_context(
    mut settings: ResMut<EguiGlobalSettings>,
) {
    settings.auto_create_primary_context = false;
}

/// Привязываем Egui к основной камере редактора.
fn attach_primary_egui_context(
    mut commands: Commands,
    cameras: Query<Entity, Added<crate::editor::camera::FlyCamera>>,
) {
    for entity in &cameras {
        commands.entity(entity).insert(PrimaryEguiContext);
    }
}

fn draw_editor_ui(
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
    mut camera_commands: MessageWriter<crate::editor::commands::EditorCommand>,
    mut performance: Local<status_bar::PerformanceStats>,
    tasks: Res<crate::engine::core::BackgroundTasks>,
    settings: Res<crate::engine::settings::LevelSettings>,
    keys: Res<ButtonInput<KeyCode>>,
) -> Result {
    let ctx = contexts.ctx_mut()?;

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
                            chrome::draw_toolbar(ui, &mut interaction, &mut selection);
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
                                        &mut *selection,
                                        &mut *interaction,
                                        &mut *viewport_area,
                                    );
                                },
                            );

                            let camera = camera_query.iter().next();

                            egui::Frame::new()
                                .fill(MonuPalette::BG_DARKEST)
                                .show(ui, |ui| {
                                    if let Some(browser) =
                                        global_windows.content_browsers.first_mut()
                                    {
                                        status_bar::draw_status_bar(
                                            ui,
                                            workspaces.active.title(),
                                            &settings,
                                            &tasks,
                                            &mut bookmarks,
                                            camera,
                                            &mut camera_commands,
                                            &performance,
                                            &mut browser.open,
                                        );
                                    }
                                });
                        },
                    );
                });
        });

    content_drawer::draw(ctx, &mut global_windows);

    interaction.pointer_over_ui =
        ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();

    Ok(())
}
