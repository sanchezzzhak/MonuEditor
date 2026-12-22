use crate::editor::state::{CameraBookmark, EditorMode, EditorTab, EditorUiState, WorkspaceKind};
use crate::editor::theme::MonuPalette;
use super::rock_modal::RockGeneratorModalState;

use bevy::math::DVec3;
use bevy::prelude::*;
use egui_dock::DockState;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use crate::engine::camera::FlyCamera;
use crate::engine::commands::EditorCommand;
use crate::engine::settings::{WorldSpaceSettings};
use crate::engine::terrain::TerrainCommand;
use crate::engine::CellCoord;
use crate::engine::history::HistoryCommand; 
use super::EditorFrameContext;
use crate::editor::theme::icons::{svg_icon, EditorIcons};

pub(super) fn draw_top_bar_exclusive(
    ui: &mut egui::Ui,
    frame: &mut EditorFrameContext,
    cam: &mut FlyCamera,
) {
    let ui_state = &mut frame.ui_state;
    let dock_state = &mut frame.dock_state;
    let localization = &frame.localization;
    let settings = &frame.settings;
    let chunk_coords = &frame.chunk_coords;
    let cmds = &mut frame.pending_cmds;
    let terrain_cmds = &mut frame.pending_terrain_cmds;
    let cam_tf = frame.cam_tf;
    let cam_cell = frame.cam_cell;
    let rock_modal = &mut frame.rock_modal;
    let project_cmds = &mut frame.pending_project_cmds;
    let can_undo = frame.can_undo;
    let can_redo = frame.can_redo;
    let history_cmds = &mut frame.pending_history_cmds;

    // ЭТАЖ 1: Главное меню
    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::Image::new(EditorIcons::MONU_LOGO)
                    .fit_to_exact_size(egui::vec2(26.0, 20.0)),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("MONU EDITOR")
                    .strong()
                    .size(14.5)
                    .color(MonuPalette::TEXT_PRIMARY),
                );
                ui.add_space(4.0);

                draw_main_menus(
                    ui,
                    ui_state,
                    dock_state,
                    cmds,
                    project_cmds,
                    rock_modal,
                    localization,
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("● Engine Ready")
                        .small()
                        .color(Color32::from_rgb(100, 210, 130)),
                    );
                    ui.separator();

                    egui::Frame::new()
                        .fill(MonuPalette::BG_WIDGET)
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("🗺 {}", settings.level_name))
                                .small()
                                .strong()
                                .color(MonuPalette::TEXT_PRIMARY),
                            );
                        });
                });

                if ui_state.show_create_level_dialog {
                    let mut name = ui_state.new_level_name.clone();
                    let mut create_requested = false;
                    let mut cancel_requested = false;

                    egui::Window::new("Create Level")
                        .collapsible(false)
                        .resizable(false)
                        .default_width(320.0)
                        .open(&mut ui_state.show_create_level_dialog)
                        .show(ui.ctx(), |ui| {
                            ui.label("Level name:");

                            let response = ui.add(
                                egui::TextEdit::singleline(&mut name)
                                .desired_width(f32::INFINITY)
                                .hint_text("NewLevel"),
                            );

                            response.request_focus();

                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                if ui.button("Create").clicked() {
                                    create_requested = true;
                                }

                                if ui.button("Cancel").clicked() {
                                    cancel_requested = true;
                                }
                            });

                            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                create_requested = true;
                            }

                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel_requested = true;
                            }
                        });

                    ui_state.new_level_name = name;

                    if create_requested {
                        let name = ui_state.new_level_name.trim();

                        if !name.is_empty() {
                            project_cmds.push(
                                crate::engine::project::ProjectCommand::CreateLevel(
                                    name.to_string(),
                                ),
                            );

                            ui_state.show_create_level_dialog = false;
                        }
                    }

                    if cancel_requested {
                        ui_state.show_create_level_dialog = false;
                    }
                }

            });
        });

    // ЭТАЖ 2: Тулбар
    egui::Frame::new()
        .fill(MonuPalette::BG_PANEL)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Сохранение
                if ui
                    .add(egui::Button::image(svg_icon(
                        EditorIcons::SAVE,
                        EditorIcons::SIZE_NORM,
                        false,
                    )))
                    .on_hover_text(localization.tooltip("editor.save_project"))
                    .clicked()
                {
                    project_cmds.push(
                        crate::engine::project::ProjectCommand::SaveCurrentProject
                    );
                }

                // Кнопки Undo / Redo
                if ui
                    .add_enabled(
                        can_undo,
                        egui::Button::image(svg_icon(
                            EditorIcons::UNDO,
                            EditorIcons::SIZE_NORM,
                            can_undo,
                        )),
                    )
                    .on_hover_text(localization.tooltip("editor.undo"))
                    .clicked()
                {
                    history_cmds.push(HistoryCommand::Undo);
                }
                if ui
                    .add_enabled(
                        can_redo,
                        egui::Button::image(svg_icon(
                            EditorIcons::REDO,
                            EditorIcons::SIZE_NORM,
                            can_redo,
                        )),
                    )
                    .on_hover_text(localization.tooltip("editor.redo"))
                    .clicked()
                {
                    history_cmds.push(HistoryCommand::Redo);
                }
                ui.separator();
                
                draw_add_menu(ui, localization, cmds);
                if ui
                    .add(egui::Button::image_and_text(
                        svg_icon(EditorIcons::GRID, EditorIcons::SIZE_SM, false),
                        localization.text("editor.grid"),
                    ))
                    .clicked()
                {
                    cmds.push(EditorCommand::ToggleGrid);
                }

                ui.separator();
                let camera_bookmark = CameraBookmark {
                    world_pos: settings.space.to_world_pos(cam_cell, cam_tf.translation),
                    rotation: cam_tf.rotation,
                };
                draw_mode_switcher(
                    ui,
                    ui_state,
                    dock_state,
                    localization,
                    camera_bookmark,
                    cmds,
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    draw_camera_coordinates(
                        ui,
                        localization,
                        &settings.space,
                        cmds,
                        terrain_cmds,
                        chunk_coords,
                        cam_tf,
                        cam_cell,
                    );
                    ui.separator();
                    draw_camera_speed(ui, localization, cam);
                });
            });
        });
}


fn draw_main_menu_section_file(
    ui: &mut egui::Ui,
    ui_state: &mut EditorUiState,
    _dock_state: &mut DockState<EditorTab>,
    _cmds: &mut Vec<EditorCommand>,
    project_cmds: &mut Vec<crate::engine::project::ProjectCommand>,
    _rock_modal: &mut RockGeneratorModalState,
    localization: &crate::editor::localization::Localization,
) {
    ui.menu_button(localization.text("editor.file"), |ui| {
        if ui.button(localization.text("editor.save_project")).clicked() {
            project_cmds.push(crate::engine::project::ProjectCommand::SaveCurrentProject);
            ui.close();
        }

        if ui.button(localization.text("editor.save_project_as")).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("my_level.ron")
                .add_filter("Monu Level Project", &["ron"])
                .save_file()
            {
                project_cmds.push(crate::engine::project::ProjectCommand::SaveProjectAs(path));
            }
            ui.close();
        }

        if ui.button(localization.text("editor.open_project")).clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Monu Level Project", &["ron"])
                .pick_file()
            {
                project_cmds.push(crate::engine::project::ProjectCommand::LoadProjectFrom(path));
            }
            ui.close();
        }
        ui.separator();

        if ui.button(localization.text("editor.create_level")).clicked() {
            ui_state.new_level_name.clear();
            ui_state.show_create_level_dialog = true;
            ui.close();
        }
    });
}

fn draw_main_menu_section_window(
    ui: &mut egui::Ui,
    ui_state: &mut EditorUiState,
    dock_state: &mut DockState<EditorTab>,
    _cmds: &mut Vec<EditorCommand>,
    _project_cmds: &mut Vec<crate::engine::project::ProjectCommand>,
    _rock_modal: &mut RockGeneratorModalState,
    localization: &crate::editor::localization::Localization
) {
    ui.menu_button(localization.text("editor.window"), |ui| {
        for tab in EditorTab::ALL {
            let is_open = dock_state.find_tab(&tab).is_some();
            let prefix = if is_open { "✔ " } else { "    " };
            if ui.button(format!("{prefix}{}", localization.text(tab.loc_key()))).clicked() {
                EditorUiState::open_or_focus_in_dock(dock_state, tab);
                ui.close();
            }
        }
        ui.separator();
        if ui.button(localization.text("editor.reset_workspace")).clicked() {
            *dock_state = crate::editor::workspaces::build_default_workspace(ui_state.active_mode);
            ui.close();
        }
    });
}


fn draw_main_menus(
    ui: &mut egui::Ui,
    ui_state: &mut EditorUiState,
    dock_state: &mut DockState<EditorTab>,
    _cmds: &mut Vec<EditorCommand>,
    project_cmds: &mut Vec<crate::engine::project::ProjectCommand>,
    rock_modal: &mut RockGeneratorModalState,
    localization: &crate::editor::localization::Localization,
) {
    
    draw_main_menu_section_file(ui, ui_state, dock_state, _cmds, project_cmds, rock_modal, localization);

    ui.menu_button(localization.text("editor.edit"), |ui| {
        if ui.button("🌍 World Settings").clicked() {
            EditorUiState::open_or_focus_in_dock(dock_state, EditorTab::WorldSettings);
            ui.close();
        }
    });

    draw_main_menu_section_window(ui, ui_state, dock_state, _cmds, project_cmds, rock_modal, localization);

    ui.menu_button(localization.text("editor.tools"), |ui| {
        if ui.button("🏔 Landscape Sculpting").clicked() {
            ui_state.active_mode = EditorMode::Terrain;
            EditorUiState::open_or_focus_in_dock(dock_state, EditorTab::Tools);
            ui.close();
        }

        if ui.button("🪨 Генератор камней / скал...").clicked() {
            rock_modal.open = true;
            ui.close();
        }

        ui.weak("🗺 2D Map Generator (в разработке)");
        ui.weak("🌿 Foliage Scatter (в разработке)");
    });

    ui.menu_button(localization.text("editor.help"), |ui| {
        ui.strong("Управление камерой:");
        ui.label("ПКМ + WASD — полёт");
        ui.label("Shift — ускорение");
        ui.label("Space / Ctrl — вверх / вниз");
    });
}

fn draw_mode_switcher(
    ui: &mut egui::Ui,
    ui_state: &mut EditorUiState,
    dock_state: &mut DockState<EditorTab>,
    localization: &crate::editor::localization::Localization,
    camera_bookmark: CameraBookmark,
    cmds: &mut Vec<EditorCommand>,
) {
    ui.horizontal(|ui| {
        let level_active = ui_state.active_workspace == WorkspaceKind::Level;
        let prefab_active = ui_state.active_workspace == WorkspaceKind::Prefab;

        if ui.selectable_label(level_active, localization.text("workspace.level")).clicked() {
            if let Some(camera) = ui_state.switch_workspace(
                dock_state,
                WorkspaceKind::Level,
                camera_bookmark,
            ) {
                cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: camera.world_pos,
                    rotation: camera.rotation,
                });
            }
        }

        if ui.selectable_label(prefab_active, localization.text("workspace.prefab")).clicked() {
            if let Some(camera) = ui_state.switch_workspace(
                dock_state,
                WorkspaceKind::Prefab,
                camera_bookmark,
            ) {
                cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: camera.world_pos,
                    rotation: camera.rotation,
                });
            }
        }
        ui.separator();

        for mode in EditorMode::ALL {
            let is_active = ui_state.active_mode == mode;
            let label = localization.text(mode.loc_key());
            let icon = svg_icon(mode.icon(), EditorIcons::SIZE_SM, is_active);

            let btn = if is_active {
                egui::Button::image_and_text(
                    icon,
                    RichText::new(label).strong().color(Color32::WHITE),
                )
                .fill(MonuPalette::ACCENT_FILL)
                .corner_radius(CornerRadius::same(5))
            } else {
                egui::Button::image_and_text(
                    icon,
                    RichText::new(label).color(MonuPalette::TEXT_MUTED),
                )
                .fill(MonuPalette::BG_DARKEST)
                .corner_radius(CornerRadius::same(5))
            };

            if ui.add_sized([92.0, 24.0], btn).clicked()
                && ui_state.active_mode != mode
            {
                if ui_state.active_workspace == WorkspaceKind::Prefab {
                    if let Some(camera) = ui_state.switch_workspace(
                        dock_state,
                        WorkspaceKind::Level,
                        camera_bookmark,
                    ) {
                        cmds.push(EditorCommand::SetCameraTransform {
                            world_pos: camera.world_pos,
                            rotation: camera.rotation,
                        });
                    }
                }

                let old_mode = ui_state.active_mode;
                let prev_dock = std::mem::replace(
                    dock_state,
                    ui_state
                    .workspaces
                    .remove(&mode)
                    .unwrap_or_else(|| crate::editor::workspaces::build_default_workspace(mode)),
                );

                ui_state.workspaces.insert(old_mode, prev_dock);
                ui_state.active_mode = mode;
            }
        }
    });
}

fn draw_add_menu(
    ui: &mut egui::Ui,
    localization: &crate::editor::localization::Localization,
    cmds: &mut Vec<EditorCommand>,
) {
    ui.menu_button(localization.text("editor.add"), |ui| {
        if ui.button("Cube").clicked() {
            cmds.push(EditorCommand::SpawnCube {
                name: "Cube".into(),
                size: Vec3::ONE,
                pos: Vec3::new(0.0, 0.5, 0.0),
            });
            ui.close();
        }
        if ui.button("Ground Plane (64m)").clicked() {
            cmds.push(EditorCommand::SpawnPlane { size: 64.0 });
            ui.close();
        }
    });
}

fn draw_camera_speed(
    ui: &mut egui::Ui,
    localization: &crate::editor::localization::Localization,
    cam: &mut FlyCamera,
) {
    let settings_btn = egui::Button::image(svg_icon(
        EditorIcons::SETTINGS,
        EditorIcons::SIZE_SM,
        false,
    ));

    let resp = ui
        .add(settings_btn)
        .on_hover_text(localization.tooltip("camera.settings"));

    egui::Popup::menu(&resp).show(|ui| {
        ui.strong(localization.text("camera.presets"));
        ui.horizontal(|ui| {
            for (label, val) in [
                ("1 m/s", 1.0),
                ("5 m/s", 5.0),
                ("25 m/s", 25.0),
                ("100 m/s", 100.0),
                ("500 m/s", 500.0),
            ] {
                if ui.selectable_label(cam.speed == val, label).clicked() {
                    cam.speed = val;
                }
            }
        });
        ui.separator();
        ui.add(
            egui::Slider::new(&mut cam.sprint_multiplier, 1.5..=10.0)
            .text(localization.text("camera.sprint_multiplier")),
        );
        ui.add(
            egui::Slider::new(&mut cam.sensitivity, 0.0005..=0.01)
            .text(localization.text("camera.sensitivity")),
        );
    });

    ui.add(
        egui::DragValue::new(&mut cam.speed)
        .range(0.5..=2000.0)
        .speed(0.5)
        .suffix(" m/s"),
    );
    ui.add(svg_icon(EditorIcons::CAMERA, EditorIcons::SIZE_NORM, false));
}


fn draw_camera_coordinates(
    ui: &mut egui::Ui,
    localization: &crate::editor::localization::Localization,
    space: &WorldSpaceSettings,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
    chunk_coords: &[IVec2],
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    if ui
        .add(egui::Button::image(svg_icon(
            EditorIcons::COMPASS,
            EditorIcons::SIZE_SM,
            false,
        )))
        .on_hover_text(localization.tooltip("editor.return_origin"))
        .clicked()
    {
        cmds.push(EditorCommand::SetCameraWorldPos(DVec3::new(0.0, 5.0, 12.0)));
    }

    let mut world_pos = space.to_world_pos(cam_cell, cam_tf.translation);

    let resp_z = ui.add(
        egui::DragValue::new(&mut world_pos.z)
        .speed(1.0)
        .max_decimals(1)
        .prefix("Z: ")
        .suffix("m"),
    );
    let resp_y = ui.add(
        egui::DragValue::new(&mut world_pos.y)
        .speed(1.0)
        .max_decimals(1)
        .prefix("Y: ")
        .suffix("m"),
    );
    let resp_x = ui.add(
        egui::DragValue::new(&mut world_pos.x)
        .speed(1.0)
        .max_decimals(1)
        .prefix("X: ")
        .suffix("m"),
    );

    if resp_x.changed() || resp_y.changed() || resp_z.changed() {
        cmds.push(EditorCommand::SetCameraWorldPos(world_pos));
    }

    draw_sector_navigation_menu(
        ui,
        localization,
        space,
        cmds,
        terrain_cmds,
        chunk_coords,
        cam_tf,
        cam_cell,
    );
}

fn draw_sector_navigation_menu(
    ui: &mut egui::Ui,
    localization: &crate::editor::localization::Localization,
    space: &WorldSpaceSettings,
    cmds: &mut Vec<EditorCommand>,
    terrain_cmds: &mut Vec<TerrainCommand>,
    chunk_coords: &[IVec2],
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    let half_x = (space.world_grid_size[0] as i64) / 2;
    let half_z = (space.world_grid_size[1] as i64) / 2;
    let in_bounds = cam_cell.x.abs() <= half_x && cam_cell.z.abs() <= half_z;

    let (pin_color, label_text) = if in_bounds {
        let col = Color32::from_rgb(110, 210, 140);
        (
            col,
            RichText::new(format!("[{}, {}] ▾", cam_cell.x, cam_cell.z)).color(col),
        )
    } else {
        let col = Color32::from_rgb(255, 110, 90);
        (
            col,
            RichText::new(format!("[{}, {}] OUT ▾", cam_cell.x, cam_cell.z)).color(col),
        )
    };

    let pin_icon = egui::Image::new(EditorIcons::MAP_PIN)
        .fit_to_exact_size(egui::vec2(EditorIcons::SIZE_SM, EditorIcons::SIZE_SM))
        .tint(pin_color);

    let sector_btn = ui.add(egui::Button::image_and_text(pin_icon, label_text));

    egui::Popup::menu(&sector_btn).show(|ui| {
        ui.strong(localization.text("nav.sector_title"));
        ui.separator();

        let mut target_x = cam_cell.x;
        let mut target_z = cam_cell.z;
        ui.horizontal(|ui| {
            ui.label(localization.text("nav.sector"));
            let ch_x = ui.add(egui::DragValue::new(&mut target_x).prefix("X: "));
            let ch_z = ui.add(egui::DragValue::new(&mut target_z).prefix("Z: "));
            if ch_x.changed() || ch_z.changed() {
                let edge = space.cell_edge_length as f64;
                cmds.push(EditorCommand::SetCameraWorldPos(DVec3::new(
                    target_x as f64 * edge,
                    cam_tf.translation.y as f64,
                    target_z as f64 * edge,
                )));
            }
        });

        ui.add_space(6.0);
        ui.weak(localization.text("nav.sector_hint"));

        let gx = space.world_grid_size[0].min(16) as i32;
        let gz = space.world_grid_size[1].min(16) as i32;
        let start_x = -(gx / 2);
        let start_z = -(gz / 2);

        egui::Grid::new("sector_picker_grid")
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for iz in start_z..(start_z + gz) {
                    for ix in start_x..(start_x + gx) {
                        let coord = IVec2::new(ix, iz);
                        let is_current = cam_cell.x == ix as i64 && cam_cell.z == iz as i64;
                        let has_chunk = chunk_coords.contains(&coord);
                        let fill = if is_current {
                            MonuPalette::ACCENT
                        } else if has_chunk {
                            Color32::from_rgb(55, 135, 75)
                        } else {
                            MonuPalette::BG_DARKEST
                        };

                        let btn = egui::Button::new(
                            RichText::new(format!("{ix},{iz}")).size(9.0).color(Color32::WHITE),
                        )
                            .fill(fill)
                            .min_size(egui::vec2(28.0, 22.0));

                        let resp = ui.add(btn).on_hover_text(format!(
                            "{} [{ix}, {iz}]{}",
                            localization.text("nav.sector").trim_end_matches(':'),
                            if has_chunk { " (чанк создан)" } else { " (пусто)" }
                        ));

                        if resp.clicked() {
                            let edge = space.cell_edge_length as f64;
                            cmds.push(EditorCommand::SetCameraWorldPos(DVec3::new(
                                ix as f64 * edge,
                                cam_tf.translation.y as f64,
                                iz as f64 * edge,
                            )));
                            ui.close();
                        } else if resp.secondary_clicked() && !has_chunk {
                            terrain_cmds.push(TerrainCommand::CreateChunk {
                                coord,
                                resolution: 129,
                            });
                        }
                    }
                    ui.end_row();
                }
            });
    });
}
