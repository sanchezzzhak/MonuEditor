use bevy::ecs::message::MessageWriter;
use bevy_egui::egui;
use std::path::{Path, PathBuf};
use super::theme::MonuPalette;
use super::workspace::GlobalEditorWindows;
use super::content_browser_view;
use crate::engine::assets::AssetRegistry;
use crate::editor::commands::AssetCommand;

pub(super) fn draw(
    ctx: &egui::Context,
    global_windows: &mut GlobalEditorWindows,
    content_dir: Option<&Path>,
    registry: &AssetRegistry,
    asset_commands: &mut MessageWriter<AssetCommand>,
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

    let mut next_path: Option<PathBuf> = None;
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

                    next_path = content_browser_view::draw_directory(
                        ui,
                        content_dir,
                        &browser.current_path,
                        &browser.search,
                        registry,
                        &mut browser.selected_asset,
                    );

                    ui.with_layout(
                        egui::Layout::bottom_up(egui::Align::Min),
                        |ui| {
                            ui.separator();

                            if let Some(id) = browser.selected_asset {
                                if let Some(record) = registry.get(id) {
                                    ui.horizontal(|ui| {
                                        ui.strong("SELECTED ASSET");
                                        ui.separator();
                                        ui.label(format!("{:?}", record.metadata.kind));
                                        ui.separator();
                                        ui.weak(format!("ID: {:032x}", id.0));

                                        if ui.button("↻ Reimport").clicked() {
                                            asset_commands.write(AssetCommand::Reimport { id });
                                        }
                                    });

                                    ui.label(format!(
                                        "Path: {}",
                                        record.path.display(),
                                    ));

                                    if let Some(source) = &record.metadata.source {
                                        ui.label(format!(
                                            "Source: {}",
                                            source.display(),
                                        ));
                                    } else {
                                        ui.weak("Исходный файл не назначен.");
                                    }

                                    ui.separator();
                                    ui.strong("DEPENDENCIES");

                                    if record.metadata.dependencies.is_empty() {
                                        ui.weak("Зависимости отсутствуют.");
                                    } else {
                                        for dependency in &record.metadata.dependencies {
                                            if let Some(dependency_record) =
                                                registry.get(*dependency)
                                            {
                                                ui.label(format!(
                                                    "{:?} — {}",
                                                    dependency_record.metadata.kind,
                                                    dependency_record.path.display(),
                                                ));
                                            } else {
                                                ui.colored_label(
                                                    egui::Color32::LIGHT_RED,
                                                    format!(
                                                        "Отсутствует: {:032x}",
                                                        dependency.0,
                                                    ),
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    ui.weak("Выбранный ресурс больше не найден в Registry.");
                                    browser.selected_asset = None;
                                }
                            } else {
                                ui.weak("Выберите зарегистрированный ресурс.");
                            }
                        },
                    );
                });
        });
    
    if let Some(path) = next_path {
        browser.current_path = path;
    }
    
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

