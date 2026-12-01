use crate::state::EditorMode;
use crate::theme::MonuPalette;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use monu_engine::tasks::TaskEntry;

pub fn draw_status_bar_exclusive(
    ui: &mut egui::Ui,
    active_mode: EditorMode,
    area_km2: f32,
    fps: f64,
    frame_ms: f64,
    tasks: &[TaskEntry],
) {
    if !tasks.is_empty() {
        ui.ctx().request_repaint();
    }

    egui::Frame::new()
        .fill(MonuPalette::BG_DARKEST)
        .stroke(Stroke::new(1.0, MonuPalette::BORDER))
        .inner_margin(egui::Margin::symmetric(10, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("● Ready")
                    .small()
                    .color(Color32::from_rgb(100, 210, 130)),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("Mode: {}", active_mode.label()))
                    .small()
                    .color(MonuPalette::TEXT_MUTED),
                );
                ui.separator();
                ui.label(
                    RichText::new(format!("World: {:.1} km²", area_km2))
                    .small()
                    .color(MonuPalette::TEXT_MUTED),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

                    ui.separator();
                    draw_tasks_widget(ui, tasks);

                });
            });
        });
}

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

