use crate::theme::MonuPalette;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke};
use monu_engine::commands::EditorCommand;
use monu_engine::settings::LevelSettings;
use monu_engine::terrain::{TerrainChunk, TerrainHeightmap};
use monu_engine::CellCoord;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum NavSubTab {
    #[default]
    NavMesh,
    Links,
    Areas,
}

pub fn draw(
    ui: &mut egui::Ui,
    settings: &LevelSettings,
    cmd: &mut MessageWriter<EditorCommand>,
    chunks_q: &Query<(&TerrainChunk, &TerrainHeightmap)>,
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    let tab_id = ui.make_persistent_id("nav_subtab_state");
    let mut active_tab = ui
        .ctx()
        .data_mut(|d| d.get_temp::<NavSubTab>(tab_id).unwrap_or_default());

    // Верхняя полоса подвкладок как на концепте (NavMesh | Links | Areas)
    ui.horizontal(|ui| {
        for (tab, label) in [
            (NavSubTab::NavMesh, "NavMesh"),
            (NavSubTab::Links, "Links"),
            (NavSubTab::Areas, "Areas"),
        ] {
            let selected = active_tab == tab;
            let btn = if selected {
                egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
                .fill(MonuPalette::ACCENT_FILL)
                .stroke(Stroke::new(1.0, MonuPalette::ACCENT))
            } else {
                egui::Button::new(RichText::new(label).color(MonuPalette::TEXT_MUTED))
                .fill(MonuPalette::BG_DARKEST)
            };
            if ui.add(btn).clicked() {
                active_tab = tab;
                ui.ctx().data_mut(|d| d.insert_temp(tab_id, active_tab));
            }
        }
    });
    ui.add_space(4.0);

    let [grid_x, grid_z] = settings.space.world_grid_size;
    let chunk_size = settings.space.cell_edge_length;
    let total_w = grid_x as f32 * chunk_size;
    let total_d = grid_z as f32 * chunk_size;

    ui.horizontal(|ui| {
        // Увеличенный квадрат карты: берём всю доступную высоту
        let side = ui.available_height().max(96.0);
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

        let inner = rect.shrink(3.0);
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
                    Color32::from_rgba_unmultiplied(65, 165, 90, 140),
                );
            }
        }

        let grid_stroke = Stroke::new(0.5, Color32::from_rgba_unmultiplied(100, 110, 125, 80));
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
        let tip = cam_pos_2d + dir_2d * 11.0;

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

        // Правая колонка в зависимости от выбранной подвкладки
        ui.vertical(|ui| match active_tab {
            NavSubTab::NavMesh => {
                ui.label(
                    RichText::new(format!("Chunks: {}", chunks_q.iter().len()))
                    .small()
                    .color(Color32::from_rgb(100, 210, 130)),
                );
                ui.weak("ЛКМ — перелёт");
            }
            NavSubTab::Links => {
                ui.weak("Nav Links\n(в разработке)");
            }
            NavSubTab::Areas => {
                ui.weak("Nav Areas\n(в разработке)");
            }
        });
    });
}
