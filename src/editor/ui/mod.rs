pub mod dock;
pub mod workspace;
pub mod dock_ui;
pub mod status_bar;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPlugin, EguiPrimaryContextPass};

use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};

pub struct EditorUiPlugin;

impl Plugin for EditorUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<workspace::WorkspaceManager>()
            .init_resource::<status_bar::CameraBookmarks>()
            .init_resource::<workspace::GlobalEditorWindows>()
            .add_plugins(EguiPlugin::default())
            .add_systems(EguiPrimaryContextPass, draw_editor_ui);
    }
}

struct MonuPalette;

impl MonuPalette {
    const BG_DARKEST: egui::Color32 = egui::Color32::from_rgb(18, 20, 24);
    const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(26, 29, 35);
    const BG_WIDGET: egui::Color32 = egui::Color32::from_rgb(38, 42, 50);
    const BG_HOVER: egui::Color32 = egui::Color32::from_rgb(50, 56, 67);
    const BORDER: egui::Color32 = egui::Color32::from_rgb(48, 53, 63);
    const TEXT: egui::Color32 = egui::Color32::from_rgb(225, 229, 236);
    const MUTED: egui::Color32 = egui::Color32::from_rgb(138, 145, 158);
    const ACCENT: egui::Color32 = egui::Color32::from_rgb(224, 138, 30);
    const ACCENT_FILL: egui::Color32 = egui::Color32::from_rgb(190, 112, 20);
}

fn apply_monu_theme(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();

    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(8);
    style.spacing.slider_width = 130.0;
    style.visuals = egui::Visuals::dark();

    let visuals = &mut style.visuals;

    visuals.window_fill = MonuPalette::BG_PANEL;
    visuals.panel_fill = MonuPalette::BG_PANEL;
    visuals.faint_bg_color = MonuPalette::BG_DARKEST;
    visuals.extreme_bg_color = MonuPalette::BG_DARKEST;
    visuals.window_stroke = egui::Stroke::new(1.0, MonuPalette::BORDER);

    visuals.widgets.noninteractive.bg_fill = MonuPalette::BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0, MonuPalette::TEXT);
    visuals.widgets.noninteractive.corner_radius =
        egui::CornerRadius::same(4);

    visuals.widgets.inactive.bg_fill = MonuPalette::BG_WIDGET;
    visuals.widgets.inactive.weak_bg_fill = MonuPalette::BG_WIDGET;
    visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.inactive.fg_stroke =
        egui::Stroke::new(1.0, MonuPalette::TEXT);
    visuals.widgets.inactive.corner_radius =
        egui::CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0, MonuPalette::ACCENT);
    visuals.widgets.hovered.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.hovered.corner_radius =
        egui::CornerRadius::same(4);

    visuals.widgets.active.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.bg_stroke =
        egui::Stroke::new(1.0, MonuPalette::ACCENT);
    visuals.widgets.active.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.active.corner_radius =
        egui::CornerRadius::same(4);

    visuals.selection.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.selection.stroke =
        egui::Stroke::new(1.0, egui::Color32::WHITE);

    ctx.set_global_style(style);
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
    mut selection: ResMut<EditorSelection>,
    mut workspaces: ResMut<workspace::WorkspaceManager>,
    mut global_windows: ResMut<workspace::GlobalEditorWindows>,
    mut bookmarks: ResMut<status_bar::CameraBookmarks>,
    mut camera_query: Query<(&Transform, &big_space::prelude::CellCoord), With<crate::editor::camera::FlyCamera>>,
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


    let delta = ctx.input(|i| i.stable_dt) as f64;
    if delta > 0.0 {
        performance.frame_ms = delta * 1000.0;
        performance.fps = 1.0 / delta;
    }    

    apply_monu_theme(ctx);

    let screen_size = ctx.content_rect().size();

    egui::Area::new(egui::Id::new("monu_editor_root"))
    .fixed_pos(egui::Pos2::ZERO)
    .order(egui::Order::Background)
    .show(ctx, |ui| {
        egui::Frame::new()
            .fill(MonuPalette::BG_DARKEST)
            .inner_margin(egui::Margin::ZERO)
            .show(ui, |ui| {
                ui.set_min_size(screen_size);
                ui.set_max_size(screen_size);

                ui.with_layout(
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    draw_top_menu(ui);
                    draw_toolbar(ui, &mut interaction, &mut selection);

                    // Workspace bar
                    egui::Frame::new()
                        .fill(MonuPalette::BG_PANEL)
                        .stroke(egui::Stroke::new(
                            1.0,
                            MonuPalette::BORDER,
                        ))
                        .inner_margin(egui::Margin::symmetric(10, 3))
                        .show(ui, |ui| {
                            ui.set_min_height(34.0);
                            ui.set_max_height(34.0);

                            ui.horizontal_centered(|ui| {
                                ui.label(
                                    egui::RichText::new("WORKSPACE")
                                    .small()
                                    .color(MonuPalette::MUTED),
                                );

                                ui.separator();

                                for kind in [
                                    workspace::WorkspaceKind::Level,
                                    workspace::WorkspaceKind::Terrain,
                                    workspace::WorkspaceKind::Material,
                                    workspace::WorkspaceKind::Prefab,
                                    workspace::WorkspaceKind::Animation,
                                ] {
                                    tool_button(
                                        ui,
                                        kind.title(),
                                        workspaces.active == kind,
                                        || workspaces.switch_to(kind),
                                    );
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(
                                        egui::Align::Center,
                                    ),
                                    |ui| {
                                        if let Some(browser) = global_windows.content_browsers.first_mut() {
                                            if ui.selectable_label(browser.open, "Content Drawer").clicked() {
                                                browser.open = !browser.open;
                                            }
                                        }
                                    },
                                );
                            });
                        });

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

                            dock_ui::show_workspace_dock(
                                ui,
                                &mut workspaces,
                                &selection,
                            );
                        },
                    );

                    let camera = camera_query.iter().next();

                    egui::Frame::new()
                        .fill(MonuPalette::BG_DARKEST)
                        .show(ui, |ui| {
                            if let Some(browser) = global_windows.content_browsers.first_mut() {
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

    // Независимые окна Content Browser
    // Ctrl + Space — открыть / скрыть Content Drawer.
    let toggle_drawer = ctx.input_mut(|input| {
        input.consume_key(
            egui::Modifiers::CTRL,
            egui::Key::Space,
        )
    });

    if toggle_drawer {
        if let Some(browser) = global_windows.content_browsers.first_mut() {
            browser.open = !browser.open;
        }
    }

    if let Some(browser) = global_windows.content_browsers.first_mut() {
        if browser.open {
            let drawer_size = egui::vec2(
                ctx.content_rect().width(),
                300.0,
            );

            let drawer_response = egui::Area::new(
                egui::Id::new("monu_content_drawer"),
            )
                .anchor(
                    egui::Align2::CENTER_BOTTOM,
                    egui::vec2(0.0, -24.0),
                )
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(MonuPalette::BG_PANEL)
                        .stroke(egui::Stroke::new(
                            1.0,
                            MonuPalette::ACCENT,
                        ))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_min_size(drawer_size);
                            ui.set_max_size(drawer_size);

                            ui.horizontal(|ui| {
                                ui.strong("CONTENT DRAWER");
                                ui.separator();

                                ui.label(
                                    browser.current_path.display().to_string(),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(
                                        egui::Align::Center,
                                    ),
                                    |ui| {
                                        if ui.button("✕").clicked() {
                                            browser.open = false;
                                        }

                                        let pin_text = if browser.pinned {
                                            "📌 Закреплено"
                                        } else {
                                            "Закрепить"
                                        };

                                        if ui.selectable_label(
                                            browser.pinned,
                                            pin_text,
                                        ).clicked() {
                                            browser.pinned = !browser.pinned;
                                        }
                                    },
                                );
                            });

                            ui.separator();

                            ui.horizontal(|ui| {
                                ui.label("Search:");
                                ui.text_edit_singleline(&mut browser.search);
                            });

                            ui.separator();

                            ui.horizontal_wrapped(|ui| {
                                for folder in [
                                    "Scenes",
                                    "Terrain",
                                    "Materials",
                                    "Models",
                                    "Textures",
                                    "Prefabs",
                                ] {
                                    ui.group(|ui| {
                                        ui.set_min_size(egui::vec2(100.0, 65.0));
                                        ui.vertical_centered(|ui| {
                                            ui.label("📁");
                                            ui.label(folder);
                                        });
                                    });
                                }
                            });

                            ui.with_layout(
                                egui::Layout::bottom_up(egui::Align::Min),
                                |ui| {
                                    ui.weak(
                                        "AssetRegistry integration will follow.",
                                    );
                                },
                            );
                        });
                });

            // Нен закреплённый Drawer закрывается при клике вне панели.
            let clicked_outside = ctx.input(|input| {
                input.pointer.any_click()
                && input.pointer.interact_pos().is_some_and(
                    |pos| !drawer_response.response.rect.contains(pos),
                )
            });

            if clicked_outside && !browser.pinned {
                browser.open = false;
            }
        }
    }

    interaction.pointer_over_ui =
        ctx.is_pointer_over_egui() || ctx.egui_wants_pointer_input();

    Ok(())
}

fn draw_top_menu(ui: &mut egui::Ui) {
    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_height(36.0);
            ui.set_max_height(36.0);

            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new("MONU")
                    .strong()
                    .size(16.0)
                    .color(MonuPalette::ACCENT),
                );

                ui.separator();

                ui.menu_button("File", |ui| {
                    ui.label("Project commands");
                    ui.separator();
                    ui.label("Save project — coming soon");
                });

                ui.menu_button("Edit", |ui| {
                    ui.label("Undo / Redo — coming soon");
                });

                ui.menu_button("Window", |ui| {
                    ui.label("Editor panels");
                });

                ui.menu_button("Help", |ui| {
                    ui.label("Monu Engine");
                });

                ui.separator();

                if ui.button("Save").clicked() {
                    info!("Save requested");
                }

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.label(
                            egui::RichText::new("MONU ENGINE")
                            .small()
                            .color(MonuPalette::MUTED),
                        );
                    },
                );
            });
        });
}

fn draw_toolbar(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    selection: &mut EditorSelection,
) {
    egui::Frame::new()
        .fill(MonuPalette::BG_PANEL)
        .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_height(42.0);
            ui.set_max_height(42.0);

            ui.horizontal_centered(|ui| {
                ui.label(
                    egui::RichText::new("TRANSFORM")
                    .small()
                    .color(MonuPalette::MUTED),
                );

                tool_button(
                    ui,
                    "Select",
                    selection.gizmo_mode == GizmoMode::Select,
                    || {
                        selection.gizmo_mode = GizmoMode::Select;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Move",
                    selection.gizmo_mode == GizmoMode::Translate,
                    || {
                        selection.gizmo_mode = GizmoMode::Translate;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Rotate",
                    selection.gizmo_mode == GizmoMode::Rotate,
                    || {
                        selection.gizmo_mode = GizmoMode::Rotate;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                tool_button(
                    ui,
                    "Scale",
                    selection.gizmo_mode == GizmoMode::Scale,
                    || {
                        selection.gizmo_mode = GizmoMode::Scale;
                        interaction.active_tool =
                            ActiveViewportTool::SelectAndTransform;
                    },
                );

                ui.separator();

                ui.label(
                    egui::RichText::new("TERRAIN")
                    .small()
                    .color(MonuPalette::MUTED),
                );

                tool_button(
                    ui,
                    "Sculpt",
                    interaction.active_tool == ActiveViewportTool::TerrainSculpt,
                    || interaction.active_tool = ActiveViewportTool::TerrainSculpt,
                );

                tool_button(
                    ui,
                    "Holes",
                    interaction.active_tool == ActiveViewportTool::TerrainHoles,
                    || interaction.active_tool = ActiveViewportTool::TerrainHoles,
                );

                tool_button(
                    ui,
                    "Paint",
                    interaction.active_tool == ActiveViewportTool::TerrainPaint,
                    || interaction.active_tool = ActiveViewportTool::TerrainPaint,
                );

                ui.separator();

                tool_button(
                    ui,
                    "3D Cursor",
                    interaction.active_tool == ActiveViewportTool::Place3DCursor,
                    || interaction.active_tool = ActiveViewportTool::Place3DCursor,
                );
            });
        });
}

fn tool_button(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    on_click: impl FnOnce(),
) {
    let response = ui.selectable_label(
        active,
        egui::RichText::new(label).size(12.0),
    );

    if response.clicked() {
        on_click();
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
                ui.small_button("+");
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

        ui.selectable_label(true, "Project");
        ui.selectable_label(false, "Assets");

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
