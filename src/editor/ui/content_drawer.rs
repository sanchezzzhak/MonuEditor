
use bevy_egui::egui;

use super::theme::MonuPalette;
use super::workspace::GlobalEditorWindows;

pub(super) fn draw(
    ctx: &egui::Context,
    global_windows: &mut GlobalEditorWindows,
) {
    let toggle_drawer = ctx.input_mut(|input| {
        input.consume_key(egui::Modifiers::CTRL, egui::Key::Space)
    });

    let Some(browser) = global_windows.content_browsers.first_mut() else {
        return;
    };

    if toggle_drawer {
        browser.open = !browser.open;
    }

    let target_progress = if browser.open { 1.0 } else { 0.0 };

    let drawer_progress = ctx.animate_value_with_time(
        egui::Id::new("monu_content_drawer_animation"),
        target_progress,
        0.20,
    );

    if (drawer_progress - target_progress).abs() > 0.01 {
        ctx.request_repaint();
    }

    if drawer_progress <= 0.001 {
        return;
    }

    let drawer_size = egui::vec2(
        ctx.content_rect().width(),
        browser.drawer_height,
    );

    let drawer_response = egui::Area::new(
        egui::Id::new("monu_content_drawer"),
    )
        .anchor(
            egui::Align2::CENTER_BOTTOM,
            egui::vec2(
                0.0,
                -24.0 + browser.drawer_height * (1.0 - drawer_progress),
            ),
        )
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(MonuPalette::BG_PANEL)
                .stroke(egui::Stroke::new(1.0, MonuPalette::ACCENT))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_size(drawer_size);
                    ui.set_max_size(drawer_size);

                    let (handle_rect, handle_response) = ui
                        .allocate_exact_size(
                            egui::vec2(ui.available_width(), 7.0),
                            egui::Sense::drag(),
                        );

                    if handle_response.dragged() {
                        browser.drawer_height = (
                            browser.drawer_height
                            - handle_response.drag_delta().y
                        )
                            .clamp(160.0, 700.0);
                    }

                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(
                            handle_rect.center(),
                            egui::vec2(48.0, 3.0),
                        ),
                        2.0,
                        MonuPalette::MUTED,
                    );

                    ui.horizontal(|ui| {
                        ui.strong("CONTENT DRAWER");
                        ui.separator();
                        ui.label(browser.current_path.display().to_string());

                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("✕").clicked() {
                                    browser.open = false;
                                }

                                let pin_text = if browser.pinned {
                                    "📌 Закреплено"
                                } else {
                                    "Закрепить"
                                };

                                if ui
                                    .selectable_label(browser.pinned, pin_text)
                                    .clicked()
                                {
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
                            ui.weak("AssetRegistry integration will follow.");
                        },
                    );
                });
        });

    let clicked_outside = ctx.input(|input| {
        input.pointer.any_click()
        && input
        .pointer
        .interact_pos()
        .is_some_and(|pos| {
            !drawer_response.response.rect.contains(pos)
        })
    });

    if clicked_outside
        && drawer_progress >= 0.99
        && !browser.pinned
    {
        browser.open = false;
    }
}

