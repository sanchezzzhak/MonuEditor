use crate::editor::state::{CameraBookmark, EditorMode};
use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use crate::engine::commands::EditorCommand;
use crate::engine::settings::LevelSettings;
use crate::engine::tasks::TaskEntry;
use crate::engine::CellCoord;
use super::EditorFrameContext;
/// Отрисовывает нижнюю строку состояния (status bar) редактора.
///
/// Отображает статус готовности, текущий режим работы, общую площадь мира,
/// панель закладок камеры, а также прогресс фоновых задач и метрики производительности (FPS / Frame time).
///
/// # Arguments
///
/// * `ui` — контекст интерфейса `egui` для отрисовки панели.
/// * `active_mode` — текущий активный режим редактирования.
/// * `settings` — настройки уровня (используются для расчёта площади мира и перевода координат камеры).
/// * `fps` — текущее количество кадров в секунду.
/// * `frame_ms` — время отрисовки последнего кадра в миллисекундах.
/// * `tasks` — список активных фоновых задач для отображения прогресса.
/// * `bookmarks` — массив из 10 слотов закладок камеры (индексы `0..=9`).
/// * `cam_tf` — локальная трансформация камеры внутри текущего чанка/ячейки.
/// * `cam_cell` — координаты ячейки мира (`CellCoord`), в которой находится камера.
/// * `cmds` — очередь команд редактора, куда добавляются события (например, перемещение камеры к закладке).

pub(super) fn draw_status_bar_exclusive(
    ui: &mut egui::Ui,
    frame: &mut EditorFrameContext,
) {
    let active_mode = frame.ui_state.active_mode;
    let settings = &frame.settings;
    let fps = frame.fps;
    let frame_ms = frame.frame_ms;
    let tasks = &frame.active_tasks;
    let bookmarks = &mut frame.ui_state.bookmarks;
    let cam_tf = frame.cam_tf;
    let cam_cell = frame.cam_cell;
    let cmds = &mut frame.pending_cmds;
    let drawer_open = &mut frame.browser_state.drawer_open;
    
    if !tasks.is_empty() {
        ui.ctx().request_repaint();
    }

    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {

                let btn_text = if *drawer_open {
                    RichText::new("📦 Content Drawer").color(MonuPalette::ACCENT).strong()
                } else {
                    RichText::new("📦 Content Drawer").color(MonuPalette::TEXT_PRIMARY)
                };
                if ui
                    .selectable_label(*drawer_open, btn_text)
                    .on_hover_text("Открыть / скрыть браузер контента (Ctrl + Space)")
                    .clicked()
                {
                    *drawer_open = !*drawer_open;
                }
                ui.separator();

                draw_status_ready(ui);
                ui.separator();

                draw_mode(ui, active_mode);
                ui.separator();
                draw_world_size(ui, settings);
                ui.separator();

                draw_camera_bookmarks(ui, bookmarks, settings, cam_tf, cam_cell, cmds);
                
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    draw_perf_metrics(ui, fps, frame_ms);
                    ui.separator();
                    draw_tasks_widget(ui, tasks);
                });
            });
        });
}

/// Отображает общую площадь игрового мира в квадратных километрах.
fn draw_world_size(ui: &mut egui::Ui, settings: &LevelSettings){
    ui.label(
        RichText::new(format!("World: {:.1} km²", settings.space.total_area_km2()))
        .small()
        .color(MonuPalette::TEXT_MUTED),
    );
}

/// Отображает индикатор текущего состояния движка/редактора.
fn draw_status_ready(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("● Ready")
        .small()
        .color(Color32::from_rgb(100, 210, 130)),
    );
}

/// Отображает название активного режима редактирования.
fn draw_mode(ui: &mut egui::Ui, active_mode: EditorMode) {
    ui.label(
        RichText::new(format!("Mode: {}", active_mode.label()))
        .small()
        .color(MonuPalette::TEXT_MUTED),
    );
}

/// Отрисовывает виджет фоновых задач: общий прогресс-бар и кнопку-счётчик
/// с всплывающим списком всех активных процессов.
fn draw_tasks_widget(ui: &mut egui::Ui, tasks: &[TaskEntry]) {
    let count = tasks.len();
    let avg_progress = if count == 0 {
        0.0
    } else {
        tasks.iter().map(|t| t.progress).sum::<f32>() / count as f32
    };

    // Кликабельная кнопка-счётчик задач с поповером
    let badge_color = if count > 0 {
        MonuPalette::ACCENT
    } else {
        MonuPalette::TEXT_MUTED
    };

    let btn = egui::Button::new(
        RichText::new(format!("⚙ {count}"))
        .small()
        .strong()
        .color(badge_color),
    )
        .fill(MonuPalette::BG_WIDGET)
        .corner_radius(CornerRadius::same(4))
        .min_size(egui::vec2(34.0, 16.0));

    let resp = ui
        .add(btn)
        .on_hover_text("Активные фоновые задачи (нажмите для просмотра)");

    egui::Popup::from_toggle_button_response(&resp)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(290.0);
            ui.strong("Фоновые задачи");
            ui.separator();

            if tasks.is_empty() {
                ui.weak("Нет активных задач");
            } else {
                for (idx, task) in tasks.iter().enumerate() {
                    let pct = (task.progress * 100.0).round() as u32;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{}.", idx + 1))
                            .strong()
                            .color(MonuPalette::ACCENT),
                        );
                        ui.add(
                            egui::ProgressBar::new(task.progress)
                            .desired_width(250.0)
                            .text(format!("{} {}%", task.title, pct))
                            .fill(MonuPalette::ACCENT_FILL),
                        );
                    });
                    ui.add_space(3.0);
                }
            }
        });
    
    let bar_text = if let Some(first) = tasks.first() {
        let pct = (avg_progress * 100.0).round() as u32;
        if count > 1 {
            format!("{} (+{}) {}%", first.title, count - 1, pct)
        } else {
            format!("{} {}%", first.title, pct)
        }
    } else {
        "Idle".to_string()
    };

    let bar = egui::ProgressBar::new(avg_progress)
        .desired_width(150.0)
        .text(RichText::new(bar_text).small())
        .fill(if count > 0 {
            MonuPalette::ACCENT_FILL
        } else {
            MonuPalette::BG_WIDGET
        });

    ui.add(bar);
}

/// Отображает счётчик кадров в секунду (FPS) с цветовой индикацией
/// и время отрисовки одного кадра в миллисекундах.
fn draw_perf_metrics(ui: &mut egui::Ui, fps: f64, frame_ms: f64) {
    let fps_color = if fps >= 55.0 {
        Color32::from_rgb(100, 210, 130)
    } else if fps >= 30.0 {
        MonuPalette::ACCENT
    } else {
        Color32::from_rgb(235, 90, 90)
    };

    ui.label(
        RichText::new(format!("FPS: {:.0}", fps))
        .small()
        .strong()
        .color(fps_color),
    );
    ui.separator();
    ui.label(
        RichText::new(format!("Frame: {:.2} ms", frame_ms))
        .small()
        .color(MonuPalette::TEXT_MUTED),
    );
}

/// Отрисовывает панель закладок камеры (слоты 1..9, 0) по аналогии с брейкпоинтами в IDE.
///
/// Поддерживает сохранение/перезапись позиции камеры (ЛКМ по пустому слоту или Shift+ЛКМ),
/// телепортацию камеры (ЛКМ по занятому слоту) и очистку слота (ПКМ).
fn draw_camera_bookmarks(
    ui: &mut egui::Ui,
    bookmarks: &mut [Option<CameraBookmark>; 10],
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    cmds: &mut Vec<EditorCommand>,
) {
    ui.label(RichText::new("📍").small().color(MonuPalette::TEXT_MUTED));
    ui.spacing_mut().item_spacing.x = 2.0;

    // Порядок как на клавиатуре: 1..9, затем 0
    for slot in [1, 2, 3, 4, 5, 6, 7, 8, 9, 0] {
        let bm = bookmarks[slot];
        let is_set = bm.is_some();

        let btn = if is_set {
            egui::Button::new(
                RichText::new(format!("{slot}"))
                .small()
                .strong()
                .color(Color32::WHITE),
            )
            .fill(MonuPalette::ACCENT_FILL)
            .stroke(Stroke::new(1.0, MonuPalette::ACCENT))
            .corner_radius(CornerRadius::same(3))
            .min_size(egui::vec2(17.0, 16.0))
        } else {
            egui::Button::new(
                RichText::new(format!("{slot}"))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            )
            .fill(MonuPalette::BG_WIDGET)
            .stroke(Stroke::new(0.5, MonuPalette::BORDER))
            .corner_radius(CornerRadius::same(3))
            .min_size(egui::vec2(17.0, 16.0))
        };

        let hover = if let Some(b) = bm {
            format!(
                "Закладка [{slot}]\nX: {:.1}m, Y: {:.1}m, Z: {:.1}m\nЛКМ / Ctrl+{slot} — перейти\nShift+ЛКМ / Ctrl+Shift+{slot} — перезаписать\nПКМ — удалить",
                b.world_pos.x, b.world_pos.y, b.world_pos.z
            )
        } else {
            format!("Пустой слот [{slot}]\nCtrl+Shift+{slot} или Shift+ЛКМ — сохранить позицию камеры")
        };

        let resp = ui.add(btn).on_hover_text(hover);

        if resp.clicked() {
            if ui.input(|i| i.modifiers.shift) || !is_set {
                let world_pos = settings.space.to_world_pos(cam_cell, cam_tf.translation);
                bookmarks[slot] = Some(CameraBookmark {
                    world_pos,
                    rotation: cam_tf.rotation,
                });
            } else if let Some(b) = bm {
                cmds.push(EditorCommand::SetCameraTransform {
                    world_pos: b.world_pos,
                    rotation: b.rotation,
                });
            }
        } else if resp.secondary_clicked() && is_set {
            bookmarks[slot] = None;
        }
    }

    ui.spacing_mut().item_spacing.x = 6.0;
}
