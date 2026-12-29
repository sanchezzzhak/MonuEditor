use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{
    self, Color32, ColorImage, CornerRadius, Pos2, Rect, RichText, Stroke, TextureHandle,
    TextureOptions,
};
use crate::engine::terrain::{TerrainChunk, TerrainHeightmap};
use crate::engine::CellCoord;

const HIST_BINS: usize = 48;

#[derive(Resource, Default)]
pub struct HeightmapPreviewState {
    pub texture: Option<TextureHandle>,
    pub cached_coord: Option<IVec2>,
    pub cached_hash: u64,
    pub min_h: f32,
    pub max_h: f32,
    pub avg_h: f32,
    pub histogram: Vec<f32>,
}

pub fn draw(
    ui: &mut egui::Ui,
    cam_cell: CellCoord,
    active_terrain_id: Option<crate::engine::terrain::TerrainId>,
    chunks_q: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    preview_state: &mut HeightmapPreviewState,
) {
    let target_coord = IVec2::new(cam_cell.x as i32, cam_cell.z as i32);
    let selected_chunk = chunks_q
        .iter()
        .filter(|(c, _)| active_terrain_id.is_none_or(|id| c.terrain_id == id))
        .find(|(c, _)| c.coord == target_coord)
        .or_else(|| {
            chunks_q
            .iter()
            .find(|(c, _)| active_terrain_id.is_none_or(|id| c.terrain_id == id))
        });

    let Some((chunk, hm)) = selected_chunk else {
        ui.vertical_centered(|ui| {
            ui.add_space(20.0);
            ui.weak("Нет активного чанка ландшафта");
        });
        return;
    };

    let current_hash = compute_heightmap_hash(&hm.heights);
    if preview_state.texture.is_none()
        || preview_state.cached_coord != Some(chunk.coord)
        || preview_state.cached_hash != current_hash
    {
        let (img, min_h, max_h, avg_h, hist) = build_grayscale_and_hist(hm);
        preview_state.min_h = min_h;
        preview_state.max_h = max_h;
        preview_state.avg_h = avg_h;
        preview_state.histogram = hist;
        preview_state.cached_coord = Some(chunk.coord);
        preview_state.cached_hash = current_hash;

        if let Some(tex) = &mut preview_state.texture {
            tex.set(img, TextureOptions::LINEAR);
        } else {
            preview_state.texture = Some(ui.ctx().load_texture(
                "heightmap_preview_tex",
                img,
                TextureOptions::LINEAR,
            ));
        }
    }

    ui.horizontal(|ui| {
        // Левая колонка: квадратный ч/б превью-рендер карты высот
        if let Some(tex) = &preview_state.texture {
            let side = ui.available_height().clamp(84.0, 175.0);
            egui::Frame::new()
                .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.image(egui::load::SizedTexture::new(
                        tex.id(),
                        egui::vec2(side, side),
                    ));
                });
        }

        // Правая колонка: гистограмма высот + статистика (как на референсе)
        ui.vertical(|ui| {
            let chart_w = ui.available_width().max(110.0);
            let chart_h = (ui.available_height() - 48.0).clamp(44.0, 95.0);
            draw_histogram(ui, &preview_state.histogram, egui::vec2(chart_w, chart_h));

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("Min: {:.1}", preview_state.min_h))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );
            ui.label(
                RichText::new(format!("Max: {:.1}", preview_state.max_h))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );
            ui.label(
                RichText::new(format!("Avg: {:.1}", preview_state.avg_h))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );
        });
    });
}

fn draw_histogram(ui: &mut egui::Ui, bins: &[f32], size: egui::Vec2) {
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(3), MonuPalette::BG_DARKEST);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, MonuPalette::BORDER),
        egui::StrokeKind::Inside,
    );

    if bins.is_empty() {
        return;
    }

    // Тонкая сетка графика
    let grid_color = Color32::from_rgba_unmultiplied(120, 130, 145, 35);
    for i in 1..4 {
        let y = rect.top() + rect.height() * (i as f32 / 4.0);
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(0.5, grid_color));
    }

    let inner = rect.shrink(2.0);
    let bar_w = inner.width() / bins.len() as f32;
    let fill_color = Color32::from_rgba_unmultiplied(140, 150, 165, 110);
    let line_color = Color32::from_rgb(190, 200, 215);

    let mut top_points = Vec::with_capacity(bins.len());
    for (i, &val) in bins.iter().enumerate() {
        let h = val.clamp(0.0, 1.0) * inner.height();
        let x0 = inner.left() + i as f32 * bar_w;
        let y_top = inner.bottom() - h;

        let bar_rect = Rect::from_min_max(
            Pos2::new(x0, y_top),
            Pos2::new(x0 + bar_w, inner.bottom()),
        );
        painter.rect_filled(bar_rect, 0.0, fill_color);
        top_points.push(Pos2::new(x0 + bar_w * 0.5, y_top));
    }

    if top_points.len() >= 2 {
        painter.add(egui::Shape::line(top_points, Stroke::new(1.2, line_color)));
    }
}

fn compute_heightmap_hash(heights: &[f32]) -> u64 {
    let mut hash: u64 = 1469598103934665603;
    for &h in heights.iter().step_by(4) {
        hash ^= h.to_bits() as u64;
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

fn build_grayscale_and_hist(hm: &TerrainHeightmap) -> (ColorImage, f32, f32, f32, Vec<f32>) {
    let res = hm.resolution;
    let mut pixels = Vec::with_capacity(res * res);

    let mut min_h = f32::MAX;
    let mut max_h = f32::MIN;
    let mut sum_h = 0.0f64;

    for &h in &hm.heights {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
        sum_h += h as f64;
    }

    let avg_h = if hm.heights.is_empty() {
        0.0
    } else {
        (sum_h / hm.heights.len() as f64) as f32
    };

    let span = (max_h - min_h).max(0.001);
    let mut hist = vec![0u32; HIST_BINS];

    for z in 0..res {
        for x in 0..res {
            let h = hm.get(x, z);
            let norm = ((h - min_h) / span).clamp(0.0, 1.0);

            // Заполняем корзину гистограммы
            let bin = ((norm * (HIST_BINS - 1) as f32).round() as usize).min(HIST_BINS - 1);
            hist[bin] += 1;

            // Лёгкий hillshade (рельефность), чтобы даже небольшие холмы читались объёмно
            let hl = hm.get(x.saturating_sub(1), z);
            let hr = hm.get((x + 1).min(res - 1), z);
            let slope_shade = ((hr - hl) / (span * 0.15)).clamp(-0.22, 0.22);

            let lum = ((norm * 0.82 + 0.08 + slope_shade).clamp(0.05, 0.98) * 255.0) as u8;
            pixels.push(Color32::from_rgb(lum, lum, lum));
        }
    }

    let max_bin = hist.iter().copied().max().unwrap_or(1).max(1) as f32;
    let norm_hist = hist.into_iter().map(|c| c as f32 / max_bin).collect();

    (ColorImage::new([res, res], pixels), min_h, max_h, avg_h, norm_hist)
}
