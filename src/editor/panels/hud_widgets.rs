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

/// Слайдер в стиле макета: заголовок сверху, тонкая синяя полоска и отдельная числовая капсула справа.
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
