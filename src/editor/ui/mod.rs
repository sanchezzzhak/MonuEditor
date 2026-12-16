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
use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportArea, ViewportInteraction};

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

fn panel_frame() -> egui::Frame {
    egui::Frame::new()
    .fill(MonuPalette::BG_PANEL)
    .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
    .inner_margin(egui::Margin::same(8))
}


fn handle_camera_bookmark_shortcuts(
    ctx: &egui::Context,
    keys: &ButtonInput<KeyCode>,
    camera_query: &Query<
    (&Transform, &big_space::prelude::CellCoord),
    With<crate::editor::camera::FlyCamera>,
    >,
    settings: &crate::engine::settings::LevelSettings,
    bookmarks: &mut status_bar::CameraBookmarks,
    camera_commands: &mut MessageWriter<crate::editor::commands::EditorCommand>,
) {
    let ctrl = keys.pressed(KeyCode::ControlLeft)
        || keys.pressed(KeyCode::ControlRight);

    if !ctrl || ctx.egui_wants_keyboard_input() {
        return;
    }

    let shift = keys.pressed(KeyCode::ShiftLeft)
        || keys.pressed(KeyCode::ShiftRight);

    let shortcuts = [
        (KeyCode::Digit1, KeyCode::Numpad1, 1),
        (KeyCode::Digit2, KeyCode::Numpad2, 2),
        (KeyCode::Digit3, KeyCode::Numpad3, 3),
        (KeyCode::Digit4, KeyCode::Numpad4, 4),
        (KeyCode::Digit5, KeyCode::Numpad5, 5),
        (KeyCode::Digit6, KeyCode::Numpad6, 6),
        (KeyCode::Digit7, KeyCode::Numpad7, 7),
        (KeyCode::Digit8, KeyCode::Numpad8, 8),
        (KeyCode::Digit9, KeyCode::Numpad9, 9),
        (KeyCode::Digit0, KeyCode::Numpad0, 0),
    ];

    for (main_key, numpad_key, slot) in shortcuts {
        if !keys.just_pressed(main_key)
            && !keys.just_pressed(numpad_key)
        {
            continue;
        }

        if shift {
            if let Some((transform, cell)) = camera_query.iter().next() {
                let world_pos = settings.space.to_world_pos(
                    *cell,
                    transform.translation,
                );

                bookmarks.slots[slot] = Some(
                    status_bar::CameraBookmark {
                        world_pos,
                        rotation: transform.rotation,
                    },
                );
            }
        } else if let Some(bookmark) = bookmarks.slots[slot] {
            camera_commands.write(
                crate::editor::commands::EditorCommand::SetCameraTransform {
                    world_pos: bookmark.world_pos,
                    rotation: bookmark.rotation,
                },
            );
        }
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

    handle_camera_bookmark_shortcuts(
        ctx,
        &keys,
        &camera_query,
        &settings,
        &mut bookmarks,
        &mut camera_commands,
    );
    
    update_performance_stats(ctx, &mut performance);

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



fn update_performance_stats(
    ctx: &egui::Context,
    performance: &mut status_bar::PerformanceStats,
) {
    let delta = ctx.input(|i| i.stable_dt) as f64;
    if delta > 0.0 {
        performance.frame_ms = delta * 1000.0;
        performance.fps = 1.0 / delta;
    }
}

fn section_title(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
            .strong()
            .size(13.0)
            .color(MonuPalette::TEXT),
        );
    });
    ui.add_space(3.0);
    ui.separator();
}

fn draw_hierarchy(
    ui: &mut egui::Ui,
    selection: &EditorSelection,
) {
    section_title(ui, "Hierarchy");

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("SCENE")
            .small()
            .color(MonuPalette::MUTED),
        );

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let _ = ui.small_button("+");
            },
        );
    });

    ui.add_space(5.0);

    egui::CollapsingHeader::new(
        egui::RichText::new("World").strong(),
    )
        .default_open(true)
        .show(ui, |ui| {
            ui.indent("monu_world_tree", |ui| {
                hierarchy_item(ui, "Terrain", "Landscape");
                hierarchy_item(ui, "Objects", "Entities");
                hierarchy_item(ui, "Lights", "Lighting");
                hierarchy_item(ui, "Cameras", "View");
            });
        });

    ui.add_space(10.0);
    section_title(ui, "Selection");

    if let Some(entity) = selection.primary {
        ui.label(
            egui::RichText::new(format!("Entity {entity:?}"))
            .color(MonuPalette::ACCENT),
        );
        ui.label(
            egui::RichText::new(format!(
                "{} selected",
                selection.entities.len()
            ))
            .small()
            .color(MonuPalette::MUTED),
        );
    } else {
        ui.label(
            egui::RichText::new("Nothing selected")
            .color(MonuPalette::MUTED),
        );
    }
}

fn hierarchy_item(
    ui: &mut egui::Ui,
    label: &str,
    description: &str,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("◇")
            .color(MonuPalette::ACCENT),
        );
        ui.label(label);
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(description)
                    .small()
                    .color(MonuPalette::MUTED),
                );
            },
        );
    });
}

fn draw_inspector(
    ui: &mut egui::Ui,
    selection: &EditorSelection,
) {
    section_title(ui, "Inspector");

    if let Some(entity) = selection.primary {
        ui.label(
            egui::RichText::new(format!("{entity:?}"))
            .color(MonuPalette::ACCENT),
        );

        ui.add_space(8.0);

        egui::CollapsingHeader::new("Transform")
            .default_open(true)
            .show(ui, |ui| {
                ui.weak("Transform properties will be connected next.");
            });

        egui::CollapsingHeader::new("Components")
            .default_open(true)
            .show(ui, |ui| {
                ui.weak("Component inspection will be added later.");
            });
    } else {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new("◇")
                .size(28.0)
                .color(MonuPalette::MUTED),
            );
            ui.label(
                egui::RichText::new("No object selected")
                .color(MonuPalette::MUTED),
            );
            ui.label(
                egui::RichText::new(
                    "Select an object in the viewport.",
                )
                .small()
                .color(MonuPalette::MUTED),
            );
        });
    }
}

fn draw_content_browser(ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("CONTENT BROWSER")
            .strong()
            .color(MonuPalette::TEXT),
        );

        ui.separator();

        let _ = ui.selectable_label(true, "Project");
        let _ = ui.selectable_label(false, "Assets");

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new("Project / Content")
                    .small()
                    .color(MonuPalette::MUTED),
                );
            },
        );
    });

    ui.separator();

    ui.horizontal_wrapped(|ui| {
        folder_card(ui, "Scenes");
        folder_card(ui, "Terrain");
        folder_card(ui, "Materials");
        folder_card(ui, "Models");
    });

    ui.add_space(4.0);

    egui::CollapsingHeader::new(
        egui::RichText::new("Output")
        .color(MonuPalette::MUTED),
    )
        .default_open(false)
        .show(ui, |ui| {
            ui.weak("Editor output will appear here.");
        });
}

fn folder_card(
    ui: &mut egui::Ui,
    name: &str,
) {
    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
        .corner_radius(egui::CornerRadius::same(5))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2(82.0, 55.0));

            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("▰")
                    .size(21.0)
                    .color(MonuPalette::ACCENT),
                );

                ui.label(
                    egui::RichText::new(name)
                    .small()
                    .color(MonuPalette::TEXT),
                );
            });
        });
}
