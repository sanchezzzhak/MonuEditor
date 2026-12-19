// src/editor/ui/minimap.rs

use bevy::math::DVec3;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke};
use big_space::prelude::CellCoord;

use super::theme::MonuPalette;
use crate::editor::commands::EditorCommand;
use crate::engine::settings::LevelSettings;

pub(super) fn draw_navigation(
    ui: &mut egui::Ui,
    settings: &LevelSettings,
    commands: &mut MessageWriter<EditorCommand>,
    chunk_coords: &[IVec2],
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    let [grid_x, grid_z] = settings.space.world_grid_size;
    let chunk_size = settings.space.cell_edge_length;
    let total_w = grid_x as f32 * chunk_size;
    let total_d = grid_z as f32 * chunk_size;

    ui.horizontal(|ui| {
        let side = ui.available_height().max(96.0);
        let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, CornerRadius::same(4), MonuPalette::BG_DARKEST);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.5, MonuPalette::ACCENT),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink(3.0);
        draw_map_grid(&painter, inner, grid_x, grid_z, chunk_coords);

        let world_pos = settings.space.to_world_pos(cam_cell, cam_tf.translation);
        draw_camera_marker(&painter, inner, world_pos, cam_tf, total_w, total_d);

        if (response.clicked() || response.dragged()) && inner.width() > 1.0 {
            if let Some(ptr) = response.interact_pointer_pos() {
                let u = ((ptr.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
                let v = ((ptr.y - inner.top()) / inner.height()).clamp(0.0, 1.0) as f64;
                commands.write(EditorCommand::SetCameraWorldPos(DVec3::new(
                    (u - 0.5) * total_w as f64,
                    world_pos.y,
                    (v - 0.5) * total_d as f64,
                )));
            }
        }

        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("Chunks: {}", chunk_coords.len()))
                .small()
                .color(Color32::from_rgb(100, 210, 130)),
            );
            ui.weak("LMB — teleport");
        });
    });
}

fn draw_map_grid(
    painter: &egui::Painter,
    inner: Rect,
    grid_x: u32,
    grid_z: u32,
    chunk_coords: &[IVec2],
) {
    let cell_w = inner.width() / grid_x.max(1) as f32;
    let cell_h = inner.height() / grid_z.max(1) as f32;
    let half_gx = (grid_x as i32) / 2;
    let half_gz = (grid_z as i32) / 2;

    for &coord in chunk_coords {
        let ix = coord.x + half_gx;
        let iz = coord.y + half_gz;
        if ix >= 0 && ix < grid_x as i32 && iz >= 0 && iz < grid_z as i32 {
            let c_rect = Rect::from_min_size(
                Pos2::new(inner.left() + ix as f32 * cell_w, inner.top() + iz as f32 * cell_h),
                egui::vec2(cell_w, cell_h),
            );
            painter.rect_filled(c_rect, 0.0, Color32::from_rgba_unmultiplied(65, 165, 90, 140));
        }
    }

    let stroke = Stroke::new(0.5, Color32::from_rgba_unmultiplied(100, 110, 125, 80));
    for ix in 1..grid_x {
        let x = inner.left() + ix as f32 * cell_w;
        painter.line_segment([Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())], stroke);
    }
    for iz in 1..grid_z {
        let y = inner.top() + iz as f32 * cell_h;
        painter.line_segment([Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)], stroke);
    }
}

fn draw_camera_marker(
    painter: &egui::Painter,
    inner: Rect,
    world_pos: DVec3,
    cam_tf: Transform,
    total_w: f32,
    total_d: f32,
) {
    let nx = (world_pos.x as f32 / total_w + 0.5).clamp(0.0, 1.0);
    let nz = (world_pos.z as f32 / total_d + 0.5).clamp(0.0, 1.0);
    let pos = Pos2::new(inner.left() + nx * inner.width(), inner.top() + nz * inner.height());

    let fwd = cam_tf.forward();
    let dir = egui::vec2(fwd.x, fwd.z).normalized();
    painter.line_segment([pos, pos + dir * 11.0], Stroke::new(2.0, Color32::WHITE));
    painter.circle_filled(pos, 3.5, MonuPalette::ACCENT);
}
