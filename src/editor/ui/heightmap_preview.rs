// src/editor/ui/heightmap_preview.rs

use bevy::prelude::*;
use bevy_egui::egui::{
    self, Color32, ColorImage, CornerRadius, Pos2, Rect, RichText, Stroke, TextureHandle,
    TextureOptions,
};
use big_space::prelude::CellCoord;

use super::theme::MonuPalette;
use crate::engine::terrain::{TerrainChunk, TerrainHeightmap, TerrainId};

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
    pub cached_terrain_id: Option<TerrainId>,
}

pub(super) fn draw_heightmap_preview(
    ui: &mut egui::Ui,
    active_id: Option<TerrainId>,
    cam_cell: CellCoord,
    chunks_q: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    state: &mut HeightmapPreviewState,
) {
    let target = IVec2::new(cam_cell.x as i32, cam_cell.z as i32);
    let selected = chunks_q
        .iter()
        .filter(|(c, _)| active_id.is_none_or(|id| c.terrain_id == id))
        .find(|(c, _)| c.coord == target)
        .or_else(|| {
            chunks_q
            .iter()
            .find(|(c, _)| active_id.is_none_or(|id| c.terrain_id == id))
        });

    let Some((chunk, hm)) = selected else {
        ui.centered_and_justified(|ui| {
            ui.weak("No active terrain chunk.");
        });
        return;
    };

    refresh_preview_cache(ui.ctx(), chunk.terrain_id, chunk.coord, hm, state);

    ui.horizontal(|ui| {
        if let Some(tex) = &state.texture {
            let side = ui.available_height().clamp(84.0, 175.0);
            egui::Frame::new()
                .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.image(egui::load::SizedTexture::new(tex.id(), egui::vec2(side, side)));
                });
        }

        ui.vertical(|ui| {
            let chart_w = ui.available_width().max(110.0);
            let chart_h = (ui.available_height() - 48.0).clamp(44.0, 95.0);
            draw_histogram(ui, &state.histogram, egui::vec2(chart_w, chart_h));

            ui.add_space(4.0);
            for (label, val) in [("Min", state.min_h), ("Max", state.max_h), ("Avg", state.avg_h)] {
                ui.label(
                    RichText::new(format!("{label}: {val:.1}"))
                    .small()
                    .color(MonuPalette::MUTED),
                );
            }
        });
    });
}

fn refresh_preview_cache(
    ctx: &egui::Context,
    terrain_id: TerrainId,
    coord: IVec2,
    hm: &TerrainHeightmap,
    state: &mut HeightmapPreviewState,
) {
    let hash = compute_heightmap_hash(&hm.heights);
    if state.texture.is_some()
        && state.cached_terrain_id == Some(terrain_id)
        && state.cached_coord == Some(coord)
        && state.cached_hash == hash
    {
        return;
    }

    let (img, min_h, max_h, avg_h, hist) = build_grayscale_and_hist(hm);
    state.min_h = min_h;
    state.max_h = max_h;
    state.avg_h = avg_h;
    state.histogram = hist;
    state.cached_coord = Some(coord);
    state.cached_hash = hash;
    state.cached_terrain_id = Some(terrain_id);
    
    if let Some(tex) = &mut state.texture {
        tex.set(img, TextureOptions::LINEAR);
    } else {
        state.texture = Some(ctx.load_texture("heightmap_preview_tex", img, TextureOptions::LINEAR));
    }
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

    let grid_col = Color32::from_rgba_unmultiplied(120, 130, 145, 35);
    for i in 1..4 {
        let y = rect.top() + rect.height() * (i as f32 / 4.0);
        painter.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(0.5, grid_col));
    }

    let inner = rect.shrink(2.0);
    let bar_w = inner.width() / bins.len() as f32;
    let fill = Color32::from_rgba_unmultiplied(140, 150, 165, 110);
    let mut top_pts = Vec::with_capacity(bins.len());

    for (i, &val) in bins.iter().enumerate() {
        let h = val.clamp(0.0, 1.0) * inner.height();
        let x0 = inner.left() + i as f32 * bar_w;
        let y_top = inner.bottom() - h;
        painter.rect_filled(Rect::from_min_max(Pos2::new(x0, y_top), Pos2::new(x0 + bar_w, inner.bottom())), 0.0, fill);
        top_pts.push(Pos2::new(x0 + bar_w * 0.5, y_top));
    }

    if top_pts.len() >= 2 {
        painter.add(egui::Shape::line(top_pts, Stroke::new(1.2, Color32::from_rgb(190, 200, 215))));
    }
}

fn compute_heightmap_hash(heights: &[f32]) -> u64 {
    let mut hash: u64 = 1469598103934665603;

    for &height in heights {
        hash ^= height.to_bits() as u64;
        hash = hash.wrapping_mul(1099511628211);
    }

    hash
}

fn build_grayscale_and_hist(hm: &TerrainHeightmap) -> (ColorImage, f32, f32, f32, Vec<f32>) {
    let res = hm.resolution;
    let mut pixels = Vec::with_capacity(res * res);
    let (mut min_h, mut max_h, mut sum_h) = (f32::MAX, f32::MIN, 0.0f64);

    for &h in &hm.heights {
        min_h = min_h.min(h);
        max_h = max_h.max(h);
        sum_h += h as f64;
    }

    let avg_h = if hm.heights.is_empty() { 0.0 } else { (sum_h / hm.heights.len() as f64) as f32 };
    let span = (max_h - min_h).max(0.001);
    let mut hist = vec![0u32; HIST_BINS];

    for z in 0..res {
        for x in 0..res {
            let h = hm.get(x, z);
            let norm = ((h - min_h) / span).clamp(0.0, 1.0);
            let bin = ((norm * (HIST_BINS - 1) as f32).round() as usize).min(HIST_BINS - 1);
            hist[bin] += 1;

            let hl = hm.get(x.saturating_sub(1), z);
            let hr = hm.get((x + 1).min(res - 1), z);
            let shade = ((hr - hl) / (span * 0.15)).clamp(-0.22, 0.22);
            let lum = ((norm * 0.82 + 0.08 + shade).clamp(0.05, 0.98) * 255.0) as u8;
            pixels.push(Color32::from_rgb(lum, lum, lum));
        }
    }

    let max_bin = hist.iter().copied().max().unwrap_or(1).max(1) as f32;
    let norm_hist = hist.into_iter().map(|c| c as f32 / max_bin).collect();
    (ColorImage::new([res, res], pixels), min_h, max_h, avg_h, norm_hist)
}

