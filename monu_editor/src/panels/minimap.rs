use crate::theme::MonuPalette;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke};
use monu_engine::commands::EditorCommand;
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::{TerrainChunk, TerrainHeightmap};
use monu_engine::CellCoord;

pub fn draw(
    ui: &mut egui::Ui,
    settings: &LevelSettings,
    cmd: &mut MessageWriter<EditorCommand>,
    chunks_q: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    let [grid_x, grid_z] = settings.space.world_grid_size;
    let chunk_size = settings.space.cell_edge_length;
    let total_w = grid_x as f32 * chunk_size;
    let total_d = grid_z as f32 * chunk_size;

    ui.horizontal(|ui| {
        let side = ui.available_height().clamp(64.0, 180.0);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(side, side), Sense::click_and_drag());
        let painter = ui.painter_at(rect);

        painter.rect_filled(rect, CornerRadius::same(4), MonuPalette::BG_DARKEST);
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.5, MonuPalette::ACCENT),
            egui::StrokeKind::Inside,
        );

        let inner = rect.shrink(4.0);
        let cell_w = inner.width() / grid_x.max(1) as f32;
        let cell_h = inner.height() / grid_z.max(1) as f32;
        let half_gx = (grid_x as i32) / 2;
        let half_gz = (grid_z as i32) / 2;

        for (chunk, _) in chunks_q.iter() {
            let ix = chunk.coord.x + half_gx;
            let iz = chunk.coord.y + half_gz;
            if ix >= 0 && ix < grid_x as i32 && iz >= 0 && iz < grid_z as i32 {
                let c_rect = Rect::from_min_size(
                    Pos2::new(
                        inner.left() + ix as f32 * cell_w,
                        inner.top() + iz as f32 * cell_h,
                    ),
                    egui::vec2(cell_w, cell_h),
                );
                painter.rect_filled(
                    c_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(60, 150, 85, 110),
                );
            }
        }

        let grid_stroke = Stroke::new(0.5, Color32::from_rgba_unmultiplied(90, 100, 115, 70));
        for ix in 1..grid_x {
            let x = inner.left() + ix as f32 * cell_w;
            painter.line_segment(
                [Pos2::new(x, inner.top()), Pos2::new(x, inner.bottom())],
                grid_stroke,
            );
        }
        for iz in 1..grid_z {
            let y = inner.top() + iz as f32 * cell_h;
            painter.line_segment(
                [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
                grid_stroke,
            );
        }

        let world_pos = settings.space.to_world_pos(cam_cell, cam_tf.translation);
        let norm_x = (world_pos.x as f32 / total_w + 0.5).clamp(0.0, 1.0);
        let norm_z = (world_pos.z as f32 / total_d + 0.5).clamp(0.0, 1.0);
        let cam_pos_2d = Pos2::new(
            inner.left() + norm_x * inner.width(),
            inner.top() + norm_z * inner.height(),
        );

        let forward = cam_tf.forward();
        let dir_2d = egui::vec2(forward.x, forward.z).normalized();
        let tip = cam_pos_2d + dir_2d * 10.0;

        painter.line_segment([cam_pos_2d, tip], Stroke::new(2.0, Color32::WHITE));
        painter.circle_filled(cam_pos_2d, 3.5, MonuPalette::ACCENT);

        if (response.clicked() || response.dragged()) && inner.width() > 1.0 {
            if let Some(pointer) = response.interact_pointer_pos() {
                let u = ((pointer.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
                let v = ((pointer.y - inner.top()) / inner.height()).clamp(0.0, 1.0) as f64;

                let target_wx = (u - 0.5) * total_w as f64;
                let target_wz = (v - 0.5) * total_d as f64;

                cmd.write(EditorCommand::SetCameraWorldPos(DVec3::new(
                    target_wx,
                    world_pos.y,
                    target_wz,
                )));
            }
        }

        ui.vertical(|ui| {
            ui.label(
                RichText::new("World Radar")
                .strong()
                .color(MonuPalette::TEXT_PRIMARY),
            );
            ui.label(
                RichText::new(format!("Chunks loaded: {}", chunks_q.iter().len()))
                .small()
                .color(Color32::from_rgb(100, 210, 130)),
            );
            ui.separator();
            ui.weak("ЛКМ по карте —\nбыстрый перелёт\nкамеры в точку");
        });
    });
}
