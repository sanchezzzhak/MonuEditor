use crate::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use monu_engine::terrain::{TerrainBrush, TerrainBrushMode, TerrainCommand};
use monu_engine::CellCoord;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
struct ImportUiCache {
    selected_heightmap: Option<PathBuf>,
    min_height: f32,
    max_height: f32,
}

impl Default for ImportUiCache {
    fn default() -> Self {
        Self {
            selected_heightmap: None,
            min_height: -20.0,
            max_height: 250.0,
        }
    }
}

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    terrain_cmds: &mut Vec<TerrainCommand>,
    brush: &mut TerrainBrush,
    cam_cell: CellCoord,
    has_terrain: bool,
) {
    let cache_id = ui.make_persistent_id("terrain_import_ui_cache");
    let mut cache = ui
        .ctx()
        .data_mut(|d| d.get_temp::<ImportUiCache>(cache_id).unwrap_or_default());

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.label(
            RichText::new("TERRAIN TOOLS")
            .strong()
            .size(12.0)
            .color(MonuPalette::TEXT_MUTED),
        );
        ui.separator();

        // 1. Создание и сохранение чанков
        let cur_coord = IVec2::new(cam_cell.x as i32, cam_cell.z as i32);
        if ui
            .add_sized(
                [ui.available_width(), 26.0],
                egui::Button::new(format!("➕ Create Chunk [{}, {}]", cur_coord.x, cur_coord.y)),
            )
            .clicked()
        {
            terrain_cmds.push(TerrainCommand::CreateChunk {
                coord: cur_coord,
                resolution: 129,
            });
        }

        if ui
            .add_sized(
                [ui.available_width(), 26.0],
                egui::Button::new(format!(
                    "➕ 3×3 Chunks Around [{}, {}]",
                    cur_coord.x, cur_coord.y
                )),
            )
            .clicked()
        {
            terrain_cmds.push(TerrainCommand::CreateChunkGrid {
                min: cur_coord - IVec2::ONE,
                max: cur_coord + IVec2::ONE,
                resolution: 129,
            });
        }

        ui.horizontal(|ui| {
            let half_w = (ui.available_width() - 6.0) * 0.5;
            if ui.add_sized([half_w, 24.0], egui::Button::new("💾 Save All")).clicked() {
                terrain_cmds.push(TerrainCommand::SaveAllChunks);
            }
            if ui.add_sized([half_w, 24.0], egui::Button::new("📂 Load All")).clicked() {
                terrain_cmds.push(TerrainCommand::LoadAllChunks);
            }
        });

        ui.add_space(6.0);

        // 2. Импорт внешнего Heightmap через системное окно
        egui::CollapsingHeader::new(
            RichText::new("🗺 Heightmap Import")
            .strong()
            .color(MonuPalette::TEXT_PRIMARY),
        )
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("📁 Выбрать файл...").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("Heightmap (PNG, JPG)", &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            cache.selected_heightmap = Some(path);
                        }
                    }

                    let file_label = cache
                        .selected_heightmap
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("файл не выбран");
                    ui.weak(file_label);
                });

                ui.horizontal(|ui| {
                    ui.label("Высота (м):");
                    ui.add(
                        egui::DragValue::new(&mut cache.min_height)
                        .speed(1.0)
                        .prefix("Min: "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut cache.max_height)
                        .speed(1.0)
                        .prefix("Max: "),
                    );
                });

                if let Some(ref path) = cache.selected_heightmap {
                    let half_w = (ui.available_width() - 6.0) * 0.5;
                    ui.horizontal(|ui| {
                        if ui
                            .add_sized([half_w, 24.0], egui::Button::new("📥 В текущий чанк"))
                            .clicked()
                        {
                            terrain_cmds.push(TerrainCommand::ImportHeightmapToChunk {
                                coord: cur_coord,
                                path: path.clone(),
                                min_height: cache.min_height,
                                max_height: cache.max_height,
                                resolution: 129,
                            });
                        }
                        if ui
                            .add_sized([half_w, 24.0], egui::Button::new("🌍 На весь мир"))
                            .clicked()
                        {
                            terrain_cmds.push(TerrainCommand::ImportHeightmapToWorld {
                                path: path.clone(),
                                min_height: cache.min_height,
                                max_height: cache.max_height,
                                resolution: 129,
                            });
                        }

                    });
                }
            });

        ui.ctx().data_mut(|d| d.insert_temp(cache_id, cache));

        if !has_terrain {
            ui.add_space(8.0);
            ui.weak("Создайте чанк или импортируйте Heightmap.");
            return;
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 12.0) / 3.0;
            if ui.add_sized([w, 24.0], egui::Button::new("⛰ Hills")).clicked() {
                terrain_cmds.push(TerrainCommand::GenerateHills {
                    seed: 42,
                    amplitude: 85.0,
                });
            }
            if ui.add_sized([w, 24.0], egui::Button::new("🧵 Stitch")).clicked() {
                terrain_cmds.push(TerrainCommand::StitchAllSeams);
            }
            if ui.add_sized([w, 24.0], egui::Button::new("Flat")).clicked() {
                terrain_cmds.push(TerrainCommand::ResetFlat);
            }
        });

        ui.add_space(6.0);
        ui.separator();

        // 3. Кисти скульптинга и шаблоны масок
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

            ui.add_space(8.0);
            ui.separator();

            // 4. Шаблоны масок кисти (предустановленные + из папки import/brushes)
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("BRUSH MASKS / STAMPS")
                    .strong()
                    .size(11.0)
                    .color(MonuPalette::TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("🔄 Папка brushes")
                        .on_hover_text("Загрузить новые маски из папки import/brushes/")
                        .clicked()
                    {
                        import_stamps_from_folder("import/brushes", brush, terrain_cmds);
                    }
                });
            });
            // Сетка выбора активного трафарета
            ui.horizontal_wrapped(|ui| {
                let is_none = brush.active_stamp.is_none();
                if ui.selectable_label(is_none, "⚪ Standard").clicked() {
                    brush.active_stamp = None;
                }
                for (idx, stamp) in brush.stamps.iter().enumerate() {
                    let is_sel = brush.active_stamp == Some(idx);
                    if ui.selectable_label(is_sel, format!("🎭 {}", stamp.name)).clicked() {
                        brush.active_stamp = Some(idx);
                    }
                }
            });
            if brush.active_stamp.is_some() {
                let mut deg = brush.stamp_rotation.to_degrees();
                if ui
                    .add(egui::Slider::new(&mut deg, 0.0..=360.0).text("Stamp Angle (°)"))
                    .changed()
                {
                    brush.stamp_rotation = deg.to_radians();
                }
            }
        });
    });
}
fn import_stamps_from_folder(
    dir: impl AsRef<Path>,
    brush: &TerrainBrush,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    let _ = fs::create_dir_all(&dir);
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_ascii_lowercase());
        if !matches!(ext.as_deref(), Some("png" | "jpg" | "jpeg")) {
            continue;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
            continue;
        };
        // Не дублируем уже загруженные маски с тем же именем
        if brush.stamps.iter().any(|s| s.name == name) {
            continue;
        }
        terrain_cmds.push(TerrainCommand::ImportBrushStamp { name, path });
    }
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
        let u = i as f32 / samples as f32;
        let norm_dist = (u - 0.5).abs() * 2.0;
        let weight = brush.evaluate_falloff(norm_dist);
        let x = inner.left() + u * inner.width();
        let y = inner.bottom() - weight * inner.height();
        let pt = egui::pos2(x, y);
        curve_points.push(pt);
        poly_points.push(pt);
    }
    poly_points.push(egui::pos2(inner.right(), inner.bottom()));
    painter.add(egui::Shape::convex_polygon(
        poly_points,
        Color32::from_rgba_unmultiplied(224, 138, 30, 45),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::line(
        curve_points,
        Stroke::new(1.8, MonuPalette::ACCENT),
    ));
}
