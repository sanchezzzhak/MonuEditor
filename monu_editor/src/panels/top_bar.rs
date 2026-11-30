use super::context::EditorCommands;
use crate::state::{EditorMode, EditorTab, EditorUiState};
use crate::theme::icons::{svg_icon, EditorIcons};
use crate::theme::MonuPalette;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use monu_engine::CellCoord;
use monu_engine::camera::FlyCamera;
use monu_engine::commands::EditorCommand;
use monu_engine::settings::WorldSpaceSettings;
use monu_engine::terrain::{TerrainChunk, TerrainCommand, TerrainHeightmap};

pub fn draw_top_bar(
    ui: &mut egui::Ui,
    ed: &mut EditorCommands,
    chunks: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    cam: &mut FlyCamera,
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    // ЭТАЖ 1: Главное меню
    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("▲ MONU")
                    .strong()
                    .size(14.0)
                    .color(MonuPalette::ACCENT),
                );
                ui.separator();

                draw_main_menus(ui, &mut ed.state, &mut ed.cmd);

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
                                RichText::new(format!("🗺 {}", ed.settings.level_name))
                                .small()
                                .strong()
                                .color(MonuPalette::TEXT_PRIMARY),
                            );
                        });
                });
            });
        });

    // ЭТАЖ 2: Тулбар
    egui::Frame::new()
        .fill(MonuPalette::BG_PANEL)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button("💾")
                    .on_hover_text("Сохранить настройки уровня")
                    .clicked()
                {
                    ed.cmd.write(EditorCommand::SaveLevelSettings);
                }

                draw_add_menu(ui, &mut ed.cmd);

                if ui.button("⊞ Grid").clicked() {
                    ed.cmd.write(EditorCommand::ToggleGrid);
                }

                ui.separator();
                draw_mode_switcher(ui, &mut ed.state);

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    draw_camera_coordinates(
                        ui,
                        &ed.settings.space,
                        &mut ed.cmd,
                        &mut ed.terrain_cmd,
                        chunks,
                        cam_tf,
                        cam_cell,
                    );
                    ui.separator();
                    draw_camera_speed(ui, cam);
                });
                
            });
        });
}

fn draw_main_menus(
    ui: &mut egui::Ui,
    ui_state: &mut EditorUiState,
    cmd_writer: &mut MessageWriter<EditorCommand>,
) {
    ui.menu_button("File", |ui| {
        if ui
            .add(egui::Button::image_and_text(
                svg_icon(EditorIcons::SAVE, EditorIcons::SIZE_NORM, false),
                "Save All",
            ))
            .clicked()
        {
            cmd_writer.write(EditorCommand::SaveLevelSettings);
            ui.close();
        }

        if ui.button("💾 Save Level Settings").clicked() {
            cmd_writer.write(EditorCommand::SaveLevelSettings);
            ui.close();
        }
        if ui.button("🔄 Reload Level Settings").clicked() {
            cmd_writer.write(EditorCommand::ReloadLevelSettings);
            ui.close();
        }
    });

    ui.menu_button("Edit", |ui| {
        if ui.button("🌍 World Settings").clicked() {
            ui_state.open_or_focus_tab(EditorTab::WorldSettings);
            ui.close();
        }
    });

    ui.menu_button("Window", |ui| {
        for tab in EditorTab::ALL {
            let is_open = ui_state.current_dock_mut().find_tab(&tab).is_some();
            let prefix = if is_open { "✔ " } else { "    " };
            if ui.button(format!("{prefix}{}", tab.label())).clicked() {
                ui_state.open_or_focus_tab(tab);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("↺ Reset Workspace").clicked() {
            ui_state.reset_current_workspace();
            ui.close();
        }
    });

    ui.menu_button("Tools", |ui| {
        if ui.button("🏔 Landscape Sculpting").clicked() {
            ui_state.active_mode = EditorMode::Terrain;
            ui_state.open_or_focus_tab(EditorTab::Tools);
            ui.close();
        }
        ui.weak("🗺 2D Map Generator (в разработке)");
        ui.weak("🌿 Foliage Scatter (в разработке)");
    });

    ui.menu_button("Help", |ui| {
        ui.strong("Управление камерой:");
        ui.label("ПКМ + WASD — полёт");
        ui.label("Shift — ускорение");
        ui.label("Space / Ctrl — вверх / вниз");
    });
}

fn draw_mode_switcher(ui: &mut egui::Ui, ui_state: &mut EditorUiState) {
    ui.horizontal(|ui| {
        for mode in EditorMode::ALL {
            let is_active = ui_state.active_mode == mode;

            let btn = if is_active {
                egui::Button::new(RichText::new(mode.label()).strong().color(Color32::WHITE))
                .fill(MonuPalette::BG_WIDGET_HOVER)
                .stroke(Stroke::new(1.5, MonuPalette::ACCENT))
                .corner_radius(CornerRadius::same(5))
            } else {
                egui::Button::new(RichText::new(mode.label()).color(MonuPalette::TEXT_MUTED))
                .fill(MonuPalette::BG_DARKEST)
                .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                .corner_radius(CornerRadius::same(5))
            };

            if ui.add_sized([92.0, 24.0], btn).clicked() {
                ui_state.active_mode = mode;
            }
        }
    });
}

fn draw_add_menu(ui: &mut egui::Ui, cmd_writer: &mut MessageWriter<EditorCommand>) {
    ui.menu_button("➕ Add", |ui| {
        if ui.button("Cube").clicked() {
            cmd_writer.write(EditorCommand::SpawnCube {
                name: "Cube".into(),
                size: Vec3::ONE,
                pos: Vec3::new(0.0, 0.5, 0.0),
            });
            ui.close();
        }
        if ui.button("Ground Plane (64m)").clicked() {
            cmd_writer.write(EditorCommand::SpawnPlane { size: 64.0 });
            ui.close();
        }
    });
}

fn draw_camera_speed(ui: &mut egui::Ui, cam: &mut FlyCamera) {
    ui.menu_button("⚙", |ui| {
        ui.strong("Camera Presets");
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
            egui::Slider::new(&mut cam.sprint_multiplier, 1.5..=10.0).text("Shift Multiplier"),
        );
        ui.add(
            egui::Slider::new(&mut cam.sensitivity, 0.0005..=0.01).text("Mouse Sensitivity"),
        );
    });

    ui.add(
        egui::DragValue::new(&mut cam.speed)
        .range(0.5..=2000.0)
        .speed(0.5)
        .suffix(" m/s"),
    );
    ui.label("🎥");
}

fn draw_camera_coordinates(
    ui: &mut egui::Ui,
    space: &WorldSpaceSettings,
    cmd: &mut MessageWriter<EditorCommand>,
    terrain_cmd: &mut MessageWriter<TerrainCommand>,
    chunks: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    if ui
        .button("⌖")
        .on_hover_text("Вернуться в центр мира (0, 5, 12)")
        .clicked()
    {
        cmd.write(EditorCommand::SetCameraWorldPos(DVec3::new(0.0, 5.0, 12.0)));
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
        cmd.write(EditorCommand::SetCameraWorldPos(world_pos));
    }

    let half_x = (space.world_grid_size[0] as i64) / 2;
    let half_z = (space.world_grid_size[1] as i64) / 2;
    let in_bounds = cam_cell.x.abs() <= half_x && cam_cell.z.abs() <= half_z;

    let label_text = if in_bounds {
        RichText::new(format!("📍 [{}, {}] ▾", cam_cell.x, cam_cell.z))
        .color(Color32::from_rgb(110, 210, 140))
    } else {
        RichText::new(format!("📍 [{}, {}] OUT ▾", cam_cell.x, cam_cell.z))
        .color(Color32::from_rgb(255, 110, 90))
    };

    // Интерактивное меню выбора секции
    ui.menu_button(label_text, |ui| {
        ui.strong("Навигация по секторам");
        ui.separator();

        // 1. Ручной ввод сектора
        let mut target_x = cam_cell.x;
        let mut target_z = cam_cell.z;
        ui.horizontal(|ui| {
            ui.label("Сектор:");
            let ch_x = ui.add(egui::DragValue::new(&mut target_x).prefix("X: "));
            let ch_z = ui.add(egui::DragValue::new(&mut target_z).prefix("Z: "));
            if ch_x.changed() || ch_z.changed() {
                let edge = space.cell_edge_length as f64;
                cmd.write(EditorCommand::SetCameraWorldPos(DVec3::new(
                    target_x as f64 * edge,
                    cam_tf.translation.y as f64,
                    target_z as f64 * edge,
                )));
            }
        });

        ui.add_space(6.0);
        ui.weak("ЛКМ — перелёт • ПКМ — создать чанк");
    

    /*
    let half_chunks_x = (space.world_grid_size[0] as i64) / 2;
    let half_chunks_z = (space.world_grid_size[1] as i64) / 2;
    let in_bounds = cam_cell.x.abs() <= half_chunks_x && cam_cell.z.abs() <= half_chunks_z;
    let chunk_text = format!("📍 [{}, {}]", cam_cell.x, cam_cell.z);

    if in_bounds {
        ui.colored_label(Color32::from_rgb(110, 210, 140), chunk_text);
    } else {
        ui.colored_label(
            Color32::from_rgb(255, 110, 90),
            format!("{chunk_text} OUT"),
        );
    }
    */

        // 2. Интерактивная сетка секторов (ограничим превью до 16x16 для удобства)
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
                        let has_chunk = chunks.iter().any(|(c, _)| c.coord == coord);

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
                            "Сектор [{ix}, {iz}]{}",
                            if has_chunk { " (чанк создан)" } else { " (пусто)" }
                        ));

                        if resp.clicked() {
                            let edge = space.cell_edge_length as f64;
                            cmd.write(EditorCommand::SetCameraWorldPos(DVec3::new(
                                ix as f64 * edge,
                                cam_tf.translation.y as f64,
                                iz as f64 * edge,
                            )));
                            ui.close();
                        } else if resp.secondary_clicked() && !has_chunk {
                            terrain_cmd.write(TerrainCommand::CreateChunk {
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
