use crate::editor::theme::MonuPalette;
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::selection::{EditorSelection, GizmoMode};
use crate::engine::terrain::{
    TerrainBrush, TerrainBrushMode, TerrainCommand, TerrainErosionMode, TerrainErosionState,
    TerrainPaintBrush,
};
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::ops::RangeInclusive;

/// Слайдер в стиле референса: заголовок сверху, тонкая синяя полоска и отдельная числовая капсула справа.
pub fn hud_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: RangeInclusive<f32>,
    decimals: usize,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(
            RichText::new(label)
            .size(11.5)
            .color(MonuPalette::TEXT_MUTED),
        );
        ui.horizontal(|ui| {
            let box_w = 48.0;
            let track_w = (ui.available_width() - box_w - 8.0).max(60.0);
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(track_w, 18.0), Sense::click_and_drag());

            let min = *range.start();
            let max = *range.end();
            let span = (max - min).max(1e-6);

            if (resp.clicked() || resp.dragged()) && rect.width() > 1.0 {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                    *value = min + t * span;
                    changed = true;
                }
            }

            let t = ((*value - min) / span).clamp(0.0, 1.0);
            let painter = ui.painter_at(rect);
            let cy = rect.center().y;

            let track_rect = Rect::from_min_max(
                Pos2::new(rect.left(), cy - 2.0),
                Pos2::new(rect.right(), cy + 2.0),
            );
            painter.rect_filled(track_rect, CornerRadius::same(2), MonuPalette::BG_WIDGET);

            let fill_x = rect.left() + t * rect.width();
            let active_rect = Rect::from_min_max(
                Pos2::new(rect.left(), cy - 2.0),
                Pos2::new(fill_x, cy + 2.0),
            );
            painter.rect_filled(active_rect, CornerRadius::same(2), MonuPalette::ACCENT);
            painter.circle_filled(Pos2::new(fill_x, cy), 6.0, Color32::WHITE);

            egui::Frame::new()
                .fill(MonuPalette::BG_WIDGET)
                .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.set_width(box_w - 8.0);
                    let dv = egui::DragValue::new(value)
                        .range(range.clone())
                        .max_decimals(decimals)
                        .min_decimals(decimals)
                        .speed(span * 0.005);
                    if ui.add(dv).changed() {
                        changed = true;
                    }
                });
        });
    });
    changed
}

/// Круглое мягкое пятно предпросмотра кисти (для левой нижней карточки «Кисть»).
pub fn draw_brush_spot(ui: &mut egui::Ui, falloff: f32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(8), MonuPalette::BG_DARKEST);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0, MonuPalette::BORDER),
        egui::StrokeKind::Inside,
    );

    let center = rect.center();
    let max_r = size * 0.42;
    let rings = 18;
    for i in (0..rings).rev() {
        let norm = (i as f32 + 1.0) / rings as f32;
        let weight = (0.5 * (1.0 + (norm * std::f32::consts::PI).cos())).powf(falloff.max(0.15));
        let alpha = (weight * 235.0).clamp(0.0, 235.0) as u8;
        painter.circle_filled(
            center,
            max_r * norm,
            Color32::from_rgba_unmultiplied(230, 236, 245, alpha / 5),
        );
    }
}

/// Рисует плавающие стеклянные карточки поверх полноэкранного 3D-вьюпорта.
#[allow(clippy::too_many_arguments)]
pub fn draw_floating_terrain_hud(
    egui_ctx: &egui::Context,
    top_bottom_y: f32,
    status_top_y: f32,
    interaction: &mut ViewportInteraction,
    selection: &mut EditorSelection,
    brush: &mut TerrainBrush,
    paint_brush: &mut TerrainPaintBrush,
    erosion: &mut TerrainErosionState,
    terrain_cmds: &mut Vec<TerrainCommand>,
    outliner_open: &mut bool,
    details_open: &mut bool,
) {
    let margin = 12.0;
    let top_y = top_bottom_y + margin;

    // 1. Левый вертикальный док инструментов
    let dock_resp = egui::Area::new(egui::Id::new("hud_left_tool_dock"))
        .fixed_pos(Pos2::new(margin, top_y))
        .order(egui::Order::Foreground)
        .show(egui_ctx, |ui| {
            egui::Frame::new()
                .fill(MonuPalette::BG_PANEL)
                .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(36.0);
                    ui.vertical_centered(|ui| {
                        let tools = [
                            (ActiveViewportTool::TerrainSculpt, "🏔", "Скульптинг рельефа"),
                            (ActiveViewportTool::TerrainPaint, "🖌", "Покраска слоёв"),
                            (ActiveViewportTool::TerrainErosion, "💧", "Эрозия"),
                            (ActiveViewportTool::TerrainHoles, "🕳", "Вырезы / пещеры"),
                            (ActiveViewportTool::SelectAndTransform, "↖", "Выделение и трансформация"),
                            (ActiveViewportTool::Place3DCursor, "⌖", "3D-курсор"),
                        ];
                        for (tool, icon, hint) in tools {
                            let active = interaction.active_tool == tool;
                            let btn = egui::Button::new(
                                RichText::new(icon)
                                .size(16.0)
                                .color(if active { Color32::WHITE } else { MonuPalette::TEXT_MUTED }),
                            )
                                .fill(if active {
                                    MonuPalette::ACCENT
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .corner_radius(CornerRadius::same(7))
                                .min_size(Vec2::splat(34.0));

                            if ui.add(btn).on_hover_text(hint).clicked() {
                                interaction.active_tool = tool;
                            }
                        }

                        ui.separator();

                        if ui
                            .add(
                                egui::Button::new(RichText::new("📋").size(15.0))
                                .fill(if *outliner_open {
                                    MonuPalette::BG_WIDGET_HOVER
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .min_size(Vec2::splat(34.0)),
                            )
                            .on_hover_text("Outliner / Сцена")
                            .clicked()
                        {
                            *outliner_open = !*outliner_open;
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("⚙").size(15.0))
                                .fill(if *details_open {
                                    MonuPalette::BG_WIDGET_HOVER
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .min_size(Vec2::splat(34.0)),
                            )
                            .on_hover_text("Свойства / Details")
                            .clicked()
                        {
                            *details_open = !*details_open;
                        }
                    });
                });
        });

    let left_offset = dock_resp.response.rect.right() + 10.0;

    // 2. Верхняя плашка-подсказка по управлению активным инструментом
    let hint_text = match interaction.active_tool {
        ActiveViewportTool::TerrainSculpt => "LMB — Повысить рельеф   |   Shift + LMB — Понизить",
        ActiveViewportTool::TerrainPaint => "LMB — Нанести слой   |   Shift + ПКМ — 3D-курсор",
        ActiveViewportTool::TerrainErosion => "LMB — Применить эрозию   |   Shift + LMB — Сгладить",
        ActiveViewportTool::TerrainHoles => "LMB — Вырезать область   |   Shift + ПКМ — 3D-курсор",
        ActiveViewportTool::CaveSculpt => "LMB — Лепить пещеру   |   ПКМ + WASD — Полёт",
        _ => "Q/W/E/R — Выделение и гизмо   |   Shift + ПКМ — 3D-курсор",
    };

    egui::Area::new(egui::Id::new("hud_top_hint_pill"))
        .fixed_pos(Pos2::new(left_offset, top_y))
        .order(egui::Order::Foreground)
        .show(egui_ctx, |ui| {
            MonuPalette::compact_pill().show(ui, |ui| {
                ui.label(
                    RichText::new(hint_text)
                    .size(12.0)
                    .color(MonuPalette::TEXT_PRIMARY),
                );
            });
        });

    // 3. Левая нижняя карточка «Кисть»
    if matches!(
        interaction.active_tool,
        ActiveViewportTool::TerrainSculpt
        | ActiveViewportTool::TerrainPaint
        | ActiveViewportTool::TerrainErosion
    ) {
        egui::Area::new(egui::Id::new("hud_bottom_brush_card"))
            .fixed_pos(Pos2::new(margin, (status_top_y - 196.0).max(top_y + 60.0)))
            .order(egui::Order::Foreground)
            .show(egui_ctx, |ui| {
                MonuPalette::glass_card().show(ui, |ui| {
                    ui.set_width(276.0);
                    ui.label(
                        RichText::new("Кисть")
                        .size(13.5)
                        .strong()
                        .color(MonuPalette::TEXT_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let preview_falloff = match interaction.active_tool {
                            ActiveViewportTool::TerrainPaint => 1.0 / paint_brush.falloff.max(0.1),
                            _ => brush.falloff,
                        };
                        draw_brush_spot(ui, preview_falloff, 82.0);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            match interaction.active_tool {
                                ActiveViewportTool::TerrainPaint => {
                                    hud_slider(ui, "Размер", &mut paint_brush.radius, 1.0..=150.0, 0);
                                    hud_slider(ui, "Жёсткость", &mut paint_brush.falloff, 0.05..=1.0, 2);
                                    hud_slider(ui, "Сила", &mut paint_brush.strength, 0.05..=1.0, 2);
                                }
                                _ => {
                                    hud_slider(ui, "Размер", &mut brush.radius, 2.0..=300.0, 0);
                                    hud_slider(ui, "Жёсткость", &mut brush.falloff, 0.1..=4.0, 2);
                                    hud_slider(ui, "Сила", &mut brush.strength, 1.0..=200.0, 2);
                                }
                            }
                        });
                    });
                });
            });
    }

    // 4. Правая карточка активного инструмента
    let screen_w = egui_ctx.content_rect().width();
    let card_w = 290.0;
    egui::Area::new(egui::Id::new("hud_right_inspector_card"))
        .fixed_pos(Pos2::new(screen_w - card_w - margin, top_y))
        .order(egui::Order::Foreground)
        .show(egui_ctx, |ui| {
            MonuPalette::glass_card().show(ui, |ui| {
                ui.set_width(card_w - 24.0);
                draw_right_tool_card_content(
                    ui,
                    interaction,
                    selection,
                    brush,
                    paint_brush,
                    erosion,
                    terrain_cmds,
                );
            });
        });
}

fn draw_right_tool_card_content(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    selection: &mut EditorSelection,
    brush: &mut TerrainBrush,
    paint_brush: &mut TerrainPaintBrush,
    erosion: &mut TerrainErosionState,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    let (icon, title, subtitle) = match interaction.active_tool {
        ActiveViewportTool::TerrainSculpt => ("🏔", "Скульптинг", "Формирование гор и рельефа"),
        ActiveViewportTool::TerrainPaint => ("🖌", "Покраска", "Смешивание слоёв поверхности"),
        ActiveViewportTool::TerrainErosion => ("💧", "Эрозия", "Естественный рельеф с реалистичной эрозией"),
        ActiveViewportTool::TerrainHoles => ("🕳", "Вырезы", "Создание входов в пещеры и тоннелей"),
        _ => ("↖", "Выделение", "Управление объектами на сцене"),
    };

    ui.horizontal(|ui| {
        egui::Frame::new()
            .fill(MonuPalette::BG_WIDGET)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(RichText::new(icon).size(20.0).color(MonuPalette::ACCENT));
            });
        ui.vertical(|ui| {
            ui.label(
                RichText::new(title)
                .size(15.0)
                .strong()
                .color(MonuPalette::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(subtitle)
                .size(11.0)
                .color(MonuPalette::TEXT_MUTED),
            );
        });
    });
    ui.add_space(8.0);
    match interaction.active_tool {
        ActiveViewportTool::TerrainErosion => {
            ui.horizontal(|ui| {
                let half = (ui.available_width() - 6.0) * 0.5;
                let rt_active = erosion.mode == TerrainErosionMode::Realtime;
                if ui
                    .add_sized(
                        [half, 28.0],
                        egui::Button::new(RichText::new("Во время лепки").size(11.5).color(Color32::WHITE))
                        .fill(if rt_active { MonuPalette::ACCENT } else { MonuPalette::BG_WIDGET }),
                    )
                    .clicked()
                {
                    erosion.mode = TerrainErosionMode::Realtime;
                }
                if ui
                    .add_sized(
                        [half, 28.0],
                        egui::Button::new(RichText::new("✓ Применить позже").size(11.5).color(Color32::WHITE))
                        .fill(if !rt_active { MonuPalette::ACCENT } else { MonuPalette::BG_WIDGET }),
                    )
                    .clicked()
                {
                    erosion.mode = TerrainErosionMode::Off;
                }
            });
            ui.add_space(6.0);
            let mut apply_on_sculpt = erosion.mode == TerrainErosionMode::Realtime;
            if ui
                .checkbox(&mut apply_on_sculpt, "Применять эрозию при рисовании")
                .changed()
            {
                erosion.mode = if apply_on_sculpt {
                    TerrainErosionMode::Realtime
                } else {
                    TerrainErosionMode::Off
                };
            }
            ui.separator();
            ui.label(RichText::new("Параметры").strong().size(12.5));
            hud_slider(ui, "Сила", &mut erosion.params.strength, 0.0..=1.0, 2);
            hud_slider(ui, "Детализация", &mut erosion.params.detail, 0.1..=4.0, 2);
            hud_slider(ui, "Масштаб", &mut erosion.params.scale, 0.02..=1.0, 2);
            ui.add_space(8.0);
            if !erosion.height_overrides.is_empty() {
                if ui
                    .add_sized(
                        [ui.available_width(), 30.0],
                        egui::Button::new(RichText::new("✔ Запечь эрозию (Bake)").strong().color(Color32::WHITE))
                        .fill(MonuPalette::ACCENT),
                    )
                    .clicked()
                {
                    erosion.bake_requested = true;
                }
            }
        }
        ActiveViewportTool::TerrainSculpt => {
            ui.label(RichText::new("Режим кисти").strong().size(12.5));
            for (mode, label) in [
                (TerrainBrushMode::Raise, "🏔 Горы и хребты (Raise)"),
                (TerrainBrushMode::Lower, "🌊 Долины и овраги (Lower)"),
                (TerrainBrushMode::Smooth, "〰 Сглаженный рельеф (Smooth)"),
                (TerrainBrushMode::Flatten, "═ Плато / Выравнивание"),
            ] {
                ui.radio_value(&mut brush.mode, mode, label);
            }
            ui.separator();
            ui.label(RichText::new("Быстрые действия").strong().size(12.5));
            ui.horizontal(|ui| {
                if ui.button("➕ Чанк").clicked() {
                    terrain_cmds.push(TerrainCommand::CreateChunk {
                        coord: IVec2::ZERO,
                        resolution: 129,
                    });
                }
                if ui.button("⛰ Холмы").clicked() {
                    terrain_cmds.push(TerrainCommand::GenerateHills {
                        seed: 42,
                        amplitude: 85.0,
                    });
                }
                if ui.button("🧵 Сшить").clicked() {
                    terrain_cmds.push(TerrainCommand::StitchAllSeams);
                }
            });
        }
        ActiveViewportTool::TerrainPaint => {
            ui.label(RichText::new("Слой поверхности").strong().size(12.5));
            for (idx, label) in [
                (0, "🌱 Трава / Грунт (Layer 0)"),
                (1, "🪨 Скалы и камни (Layer 1)"),
                (2, "❄ Снег на вершинах (Layer 2)"),
                (3, "🏖 Песок и берег (Layer 3)"),
            ] {
                ui.radio_value(&mut paint_brush.active_layer, idx, label);
            }
            ui.separator();
            if ui.button("⚡ Auto-Paint по высоте и уклону").clicked() {
                terrain_cmds.push(TerrainCommand::AutoPaintLayers);
            }
        }
        _ => {
            ui.label(RichText::new("Манипулятор (Gizmo)").strong().size(12.5));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut selection.gizmo_mode, GizmoMode::Select, "Select");
                ui.selectable_value(&mut selection.gizmo_mode, GizmoMode::Translate, "Move");
                ui.selectable_value(&mut selection.gizmo_mode, GizmoMode::Rotate, "Rotate");
                ui.selectable_value(&mut selection.gizmo_mode, GizmoMode::Scale, "Scale");
            });
        }
    }
}
