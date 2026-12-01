use crate::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use monu_engine::terrain::{TerrainBrush, TerrainBrushMode, TerrainCommand};
use monu_engine::CellCoord;

pub fn draw(
    ui: &mut egui::Ui,
    terrain_cmd: &mut MessageWriter<TerrainCommand>,
    brush: &mut TerrainBrush,
    cam_cell: CellCoord,
    has_terrain: bool,
) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.label(
            RichText::new("TERRAIN TOOLS")
            .strong()
            .size(12.0)
            .color(MonuPalette::TEXT_MUTED),
        );
        ui.separator();

        let cur_coord = IVec2::new(cam_cell.x as i32, cam_cell.z as i32);
        if ui
            .add_sized(
                [ui.available_width(), 26.0],
                egui::Button::new(format!("➕ Create Chunk [{}, {}]", cur_coord.x, cur_coord.y)),
            )
            .clicked()
        {
            terrain_cmd.write(TerrainCommand::CreateChunk {
                coord: cur_coord,
                resolution: 129,
            });
        }
        
        if ui
            .add_sized(
                [ui.available_width(), 26.0],
                egui::Button::new(format!(
                    "➕ 3×3 Create Chunks Around [{}, {}]",
                    cur_coord.x, cur_coord.y
                )),
            )
            .clicked()
        {
            terrain_cmd.write(TerrainCommand::CreateChunkGrid {
                min: cur_coord - IVec2::ONE,
                max: cur_coord + IVec2::ONE,
                resolution: 129,
            });
        }


        ui.horizontal(|ui| {
            let half_w = (ui.available_width() - 6.0) * 0.5;
            if ui.add_sized([half_w, 24.0], egui::Button::new("💾 Save All")).clicked() {
                terrain_cmd.write(TerrainCommand::SaveAllChunks);
            }
            if ui.add_sized([half_w, 24.0], egui::Button::new("📂 Load All")).clicked() {
                terrain_cmd.write(TerrainCommand::LoadAllChunks);
            }
        });

        if !has_terrain {
            ui.add_space(8.0);
            ui.weak("Создайте чанк в текущей секции или загрузите сохранённый мир.");
            return;
        }

        ui.horizontal(|ui| {
            let w = (ui.available_width() - 12.0) / 3.0;
            if ui.add_sized([w, 24.0], egui::Button::new("⛰ Hills")).clicked() {
                terrain_cmd.write(TerrainCommand::GenerateHills {
                    seed: 42,
                    amplitude: 85.0,
                });
            }
            if ui.add_sized([w, 24.0], egui::Button::new("🧵 Stitch")).clicked() {
                terrain_cmd.write(TerrainCommand::StitchAllSeams);
            }
            if ui.add_sized([w, 24.0], egui::Button::new("Flat")).clicked() {
                terrain_cmd.write(TerrainCommand::ResetFlat);
            }
        });

        ui.add_space(6.0);
        ui.separator();

        ui.checkbox(&mut brush.enabled, "🖌 Enable Sculpt Brush (ЛКМ)");
        ui.add_space(4.0);

        ui.add_enabled_ui(brush.enabled, |ui| {
            let modes = [
                (TerrainBrushMode::Raise, "⬆ Raise\nПоднять"),
                (TerrainBrushMode::Lower, "⬇ Lower\nОпустить"),
                (TerrainBrushMode::Smooth, "〰 Smooth\nСгладить"),
                (TerrainBrushMode::Flatten, "═ Flatten\nВыровнять"),
            ];

            egui::Grid::new("brush_modes_grid")
                .num_columns(2)
                .spacing([6.0, 6.0])
                .show(ui, |ui| {
                    let btn_w = (ui.available_width() - 6.0) * 0.5;
                    for (idx, (mode, label)) in modes.iter().enumerate() {
                        let is_active = brush.mode == *mode;
                        let btn = if is_active {
                            egui::Button::new(RichText::new(*label).strong().color(Color32::WHITE))
                            .fill(MonuPalette::BG_WIDGET_HOVER)
                            .stroke(Stroke::new(1.5, MonuPalette::ACCENT))
                            .corner_radius(CornerRadius::same(5))
                        } else {
                            egui::Button::new(RichText::new(*label).color(MonuPalette::TEXT_MUTED))
                            .fill(MonuPalette::BG_DARKEST)
                            .stroke(Stroke::new(1.0, MonuPalette::BORDER))
                            .corner_radius(CornerRadius::same(5))
                        };

                        if ui.add_sized([btn_w, 42.0], btn).clicked() {
                            brush.mode = *mode;
                        }
                        if idx % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });

            ui.add_space(8.0);
            ui.label(
                RichText::new("BRUSH SETTINGS")
                .strong()
                .size(11.0)
                .color(MonuPalette::TEXT_MUTED),
            );
            ui.add(egui::Slider::new(&mut brush.radius, 2.0..=300.0).text("Radius (m)"));
            ui.add(egui::Slider::new(&mut brush.strength, 1.0..=200.0).text("Strength"));
            ui.add(egui::Slider::new(&mut brush.falloff, 0.2..=4.0).text("Falloff"));
            draw_falloff_preview(ui, brush);

            if matches!(brush.mode, TerrainBrushMode::Flatten) {
                ui.add(
                    egui::DragValue::new(&mut brush.target_height)
                    .speed(0.5)
                    .prefix("Target Height (m): "),
                );
            }
        });
    });
}

fn draw_falloff_preview(ui: &mut egui::Ui, brush: &TerrainBrush) {
    let desired_size = egui::vec2(ui.available_width(), 54.0);
    let (rect, _) = ui.allocate_exact_size(desired_size, egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(4), MonuPalette::BG_DARKEST);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, MonuPalette::BORDER),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(egui::vec2(6.0, 6.0));
    // Центральная вертикальная ось (пик кисти)
    painter.line_segment(
        [
            egui::pos2(inner.center().x, inner.top()),
            egui::pos2(inner.center().x, inner.bottom()),
        ],
        Stroke::new(0.5, Color32::from_rgba_unmultiplied(120, 130, 145, 70)),
    );

    let samples = 64;
    let mut curve_points = Vec::with_capacity(samples + 1);
    let mut poly_points = Vec::with_capacity(samples + 3);
    poly_points.push(egui::pos2(inner.left(), inner.bottom()));

    for i in 0..=samples {
        let u = i as f32 / samples as f32; // 0.0 .. 1.0 по ширине
        let norm_dist = (u - 0.5).abs() * 2.0; // 0.0 в центре, 1.0 по краям
        let weight = brush.evaluate_falloff(norm_dist);

        let x = inner.left() + u * inner.width();
        let y = inner.bottom() - weight * inner.height();
        let pt = egui::pos2(x, y);

        curve_points.push(pt);
        poly_points.push(pt);
    }
    poly_points.push(egui::pos2(inner.right(), inner.bottom()));

    // Полупрозрачная заливка под профилем кисти
    painter.add(egui::Shape::convex_polygon(
        poly_points,
        Color32::from_rgba_unmultiplied(224, 138, 30, 45),
        Stroke::NONE,
    ));
    // Яркая кривая профиля
    painter.add(egui::Shape::line(
        curve_points,
        Stroke::new(1.8, MonuPalette::ACCENT),
    ));
}

