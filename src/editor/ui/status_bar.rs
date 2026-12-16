
use bevy::prelude::*;
use bevy::math::DVec3;
use big_space::prelude::CellCoord;
use bevy_egui::egui;

use crate::editor::commands::EditorCommand;
use crate::engine::core::BackgroundTasks;
use crate::engine::settings::LevelSettings;

#[derive(Debug, Clone, Copy)]
pub struct CameraBookmark {
    pub world_pos: DVec3,
    pub rotation: Quat,
}

#[derive(Resource)]
pub struct CameraBookmarks {
    pub slots: [Option<CameraBookmark>; 10],
}

impl Default for CameraBookmarks {
    fn default() -> Self {
        Self { slots: [None; 10] }
    }
}

#[derive(Default)]
pub struct PerformanceStats {
    pub fps: f64,
    pub frame_ms: f64,
}

pub fn draw_status_bar(
    ui: &mut egui::Ui,
    active_mode: &str,
    settings: &LevelSettings,
    tasks: &BackgroundTasks,
    bookmarks: &mut CameraBookmarks,
    camera: Option<(&Transform, &CellCoord)>,
    commands: &mut MessageWriter<EditorCommand>,
    performance: &PerformanceStats,
    content_open: bool,
    scene_dirty: bool,
) -> bool {
    let tasks = tasks.snapshot();
    let mut toggle_content = false;

    if !tasks.is_empty() {
        ui.ctx().request_repaint();
    }

    egui::Frame::new()
        .fill(egui::Color32::from_rgb(18, 20, 24))
        .stroke(egui::Stroke::new(
            1.0,
            egui::Color32::from_rgb(48, 53, 63),
        ))
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_height(24.0);

            ui.horizontal_centered(|ui| {


                if ui.selectable_label(
                    content_open,
                    "Content Drawer",
                )
                    .on_hover_text("Открыть / скрыть Content Drawer")
                    .clicked()
                {
                    toggle_content = true;
                }

                ui.separator();

                ui.colored_label(
                    egui::Color32::from_rgb(100, 210, 130),
                    "● Ready",
                );
                ui.separator();

                if scene_dirty {
                    ui.colored_label(
                        egui::Color32::from_rgb(235, 170, 70),
                        "● Unsaved",
                    )
                        .on_hover_text("Есть несохранённые изменения сцены");
                } else {
                    ui.colored_label(
                        egui::Color32::from_rgb(100, 210, 130),
                        "● Saved",
                    )
                        .on_hover_text("Все изменения сцены сохранены");
                }


                ui.separator();
                ui.label(format!("Mode: {active_mode}"));
                ui.separator();

                ui.label(format!(
                    "World: {:.1} km²",
                    settings.space.total_area_km2()
                ));

                ui.separator();

                draw_bookmarks(
                    ui,
                    bookmarks,
                    settings,
                    camera,
                    commands,
                );

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        draw_performance(ui, performance);
                        ui.separator();
                        draw_tasks(ui, &tasks);
                    },
                );
            });
        });

    toggle_content
}

fn draw_bookmarks(
    ui: &mut egui::Ui,
    bookmarks: &mut CameraBookmarks,
    settings: &LevelSettings,
    camera: Option<(&Transform, &CellCoord)>,
    commands: &mut MessageWriter<EditorCommand>,
) {
    ui.label("📍");

    for slot in [1, 2, 3, 4, 5, 6, 7, 8, 9, 0] {
        let bookmark = bookmarks.slots[slot];
        let occupied = bookmark.is_some();

        let button = egui::Button::new(
            egui::RichText::new(slot.to_string())
            .small()
            .strong()
            .color(if occupied {
                egui::Color32::WHITE
            } else {
                egui::Color32::GRAY
            }),
        )
            .fill(if occupied {
                egui::Color32::from_rgb(190, 112, 20)
            } else {
                egui::Color32::from_rgb(38, 42, 50)
            })
            .min_size(egui::vec2(19.0, 18.0));

        let response = ui.add(button);

        let hover = if let Some(bookmark) = bookmark {
            format!(
                "Закладка [{slot}]\nX: {:.1} Y: {:.1} Z: {:.1}\nЛКМ — перейти\nShift+ЛКМ — перезаписать\nПКМ — удалить",
                bookmark.world_pos.x,
                bookmark.world_pos.y,
                bookmark.world_pos.z,
            )
        } else {
            format!(
                "Пустой слот [{slot}]\nЛКМ — сохранить позицию камеры"
            )
        };

        response.clone().on_hover_text(hover);

        if response.clicked() {
            let overwrite = ui.input(|input| input.modifiers.shift);

            if overwrite || !occupied {
                if let Some((transform, cell)) = camera {
                    let world_pos = settings.space.to_world_pos(
                        *cell,
                        transform.translation,
                    );

                    bookmarks.slots[slot] = Some(CameraBookmark {
                        world_pos,
                        rotation: transform.rotation,
                    });
                }
            } else if let Some(bookmark) = bookmark {
                commands.write(EditorCommand::SetCameraTransform {
                    world_pos: bookmark.world_pos,
                    rotation: bookmark.rotation,
                });
            }
        }

        if response.secondary_clicked() {
            bookmarks.slots[slot] = None;
        }
    }
}

fn draw_tasks(
    ui: &mut egui::Ui,
    tasks: &[crate::engine::core::tasks::TaskEntry],
) {
    let count = tasks.len();

    let average = if count == 0 {
        0.0
    } else {
        tasks.iter().map(|task| task.progress).sum::<f32>()
        / count as f32
    };

    let color = if count > 0 {
        egui::Color32::from_rgb(224, 138, 30)
    } else {
        egui::Color32::GRAY
    };

    let response = ui.add(
        egui::Button::new(
            egui::RichText::new(format!("⚙ {count}"))
            .small()
            .strong()
            .color(color),
        )
    ).on_hover_text("Активные фоновые задачи");

    egui::Popup::from_toggle_button_response(&response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(300.0);
            ui.strong("Фоновые задачи");
            ui.separator();

            if tasks.is_empty() {
                ui.weak("Нет активных задач");
            } else {
                for (index, task) in tasks.iter().enumerate() {
                    ui.add(
                        egui::ProgressBar::new(task.progress)
                        .desired_width(280.0)
                        .text(format!(
                            "{}. {} — {:.0}%",
                            index + 1,
                            task.title,
                            task.progress * 100.0,
                        )),
                    );
                }
            }
        });

    let label = if let Some(first) = tasks.first() {
        if count > 1 {
            format!("{} (+{})", first.title, count - 1)
        } else {
            first.title.clone()
        }
    } else {
        "Idle".to_string()
    };

    ui.add(
        egui::ProgressBar::new(average)
        .desired_width(145.0)
        .text(label),
    );
}

fn draw_performance(
    ui: &mut egui::Ui,
    stats: &PerformanceStats,
) {
    let color = if stats.fps >= 55.0 {
        egui::Color32::from_rgb(100, 210, 130)
    } else if stats.fps >= 30.0 {
        egui::Color32::from_rgb(224, 138, 30)
    } else {
        egui::Color32::from_rgb(235, 90, 90)
    };

    ui.colored_label(color, format!("FPS: {:.0}", stats.fps));
    ui.separator();
    ui.label(format!("Frame: {:.2} ms", stats.frame_ms));
}


pub(super) fn handle_camera_bookmark_shortcuts(
    ctx: &egui::Context,
    keys: &ButtonInput<KeyCode>,
    camera_query: &Query<
    (&Transform, &CellCoord),
    With<crate::editor::camera::FlyCamera>,
    >,
    settings: &LevelSettings,
    bookmarks: &mut CameraBookmarks,
    camera_commands: &mut MessageWriter<EditorCommand>,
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

                bookmarks.slots[slot] = Some(CameraBookmark {
                    world_pos,
                    rotation: transform.rotation,
                });
            }
        } else if let Some(bookmark) = bookmarks.slots[slot] {
            camera_commands.write(EditorCommand::SetCameraTransform {
                world_pos: bookmark.world_pos,
                rotation: bookmark.rotation,
            });
        }
    }
}

pub(super) fn update_performance_stats(
    ctx: &egui::Context,
    performance: &mut PerformanceStats,
) {
    let delta = ctx.input(|i| i.stable_dt) as f64;

    if delta > 0.0 {
        performance.frame_ms = delta * 1000.0;
        performance.fps = 1.0 / delta;
    }
}
