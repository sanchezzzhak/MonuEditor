use crate::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use monu_engine::terrain::{
    TerrainBrush, TerrainBrushMode, TerrainCommand,
    TerrainCutAction, TerrainCutShape, TerrainCutTool,
};
use monu_engine::generators::{CaveBrushMode, CaveCommand, CaveSculptTool};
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
    cave_cmds: &mut Vec<CaveCommand>,
    settings: &monu_engine::settings::LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
    brush: &mut TerrainBrush,
    cut_tool: &mut TerrainCutTool,
    cave_tool: &mut CaveSculptTool,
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
            if brush.enabled { cut_tool.enabled = false; }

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

        // 5. Вырезание областей в ландшафте (пещеры, тоннели, многоуровневые зоны)
        ui.add_space(8.0);
        ui.separator();

        if ui
            .checkbox(&mut cut_tool.enabled, "🕳 Terrain Holes / Вырезы (Пещеры)")
            .changed()
            && cut_tool.enabled
        {
            // Автоматически выключаем кисть высоты при включении инструмента вырезания
            brush.enabled = false;
        }

        ui.add_enabled_ui(cut_tool.enabled, |ui| {

            ui.horizontal(|ui| {
                ui.label("Края выреза:");
                if ui
                    .selectable_label(!cut_tool.smooth_edges, "📐 Прямые (Сетка)")
                    .on_hover_text("Чёткие квадратные края по ячейкам (подвалы, люки, фундаменты)")
                    .clicked()
                {
                    cut_tool.smooth_edges = false;
                }
                if ui
                    .selectable_label(cut_tool.smooth_edges, "⭕ Скруглённые")
                    .on_hover_text("Плавные скосы 45° по алгоритму Marching Squares (пещеры, тоннели)")
                    .clicked()
                {
                    cut_tool.smooth_edges = true;
                }
            });


            ui.horizontal(|ui| {
                ui.selectable_value(&mut cut_tool.action, TerrainCutAction::Cut, "✂ Вырезать");
                ui.selectable_value(&mut cut_tool.action, TerrainCutAction::Restore, "🩹 Восстановить");
            });

            ui.horizontal(|ui| {
                ui.selectable_value(&mut cut_tool.shape, TerrainCutShape::Circle, "⭕ Круг");
                ui.selectable_value(&mut cut_tool.shape, TerrainCutShape::Rect, "⬜ Квадрат");
                ui.selectable_value(&mut cut_tool.shape, TerrainCutShape::Polygon, "⬠ Кривая / Полигон");
            });

            match cut_tool.shape {
                TerrainCutShape::Circle | TerrainCutShape::Rect => {
                    ui.add(
                        egui::Slider::new(&mut cut_tool.size_meters, 1.0..=150.0)
                        .text("Размер (м)"),
                    );
                    ui.weak("Зажмите ЛКМ на ландшафте для выреза или восстановления.");
                }
                TerrainCutShape::Polygon => {
                    ui.label(format!("Точек контура: {}", cut_tool.polygon_points.len()));
                    ui.weak("ЛКМ — добавить точку | Backspace — отменить точку | Enter — применить");

                    ui.horizontal(|ui| {
                        let can_apply = cut_tool.polygon_points.len() >= 3;
                        if ui
                            .add_enabled(can_apply, egui::Button::new("✔ Применить область"))
                            .clicked()
                        {
                            cut_tool.apply_polygon_now = true;
                        }
                        if ui
                            .add_enabled(!cut_tool.polygon_points.is_empty(), egui::Button::new("✖ Очистить"))
                            .clicked()
                        {
                            cut_tool.clear_polygon_now = true;
                        }
                    });
                }
            }
        });

        ui.add_space(8.0);
        ui.separator();

        // 6. Воксельный генератор и скульптор пещер (в стиле MagicaVoxel)
        if ui
            .checkbox(&mut cave_tool.enabled, "🦇 Cave Sculptor (Пещеры и тоннели)")
            .changed()
            && cave_tool.enabled
        {
            brush.enabled = false;
            cut_tool.enabled = false;
        }

        ui.horizontal(|ui| {
            if ui
                .button("➕ Создать объём пещеры под камерой")
                .on_hover_text("Создаёт воксельный блок 72×48×72м со стартовым гротом")
                .clicked()
            {
                let spawn_render = cam_tf.translation + *cam_tf.forward() * 20.0;
                let world_pos = settings.space.to_world_pos(cam_cell, spawn_render);
                cave_cmds.push(CaveCommand::SpawnNewCave {
                    world_pos,
                    dims: UVec3::new(48, 32, 48),
                    voxel_size: 1.5,
                    initial_radius: 7.5,
                });
                cave_tool.enabled = true;
                brush.enabled = false;
                cut_tool.enabled = false;
            }

            if ui.button("💾 Экспорт (.obj)...").clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_file_name("cave_level.obj")
                    .add_filter("Wavefront OBJ", &["obj"])
                    .save_file()
                {
                    cave_cmds.push(CaveCommand::ExportActiveCaveObj { path });
                }
            }
        });

        ui.add_enabled_ui(cave_tool.enabled, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::InflateSphere, "🎈 Надуть грот");
                ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::CarveTunnel, "🖌 Тоннель");
                ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::AddRock, "🧱 Порода");
            });

            ui.add(egui::Slider::new(&mut cave_tool.brush_radius, 1.5..=20.0).text("Радиус кисти (м)"));
            ui.add(egui::Slider::new(&mut cave_tool.wall_roughness, 0.0..=0.8).text("Неровность стен"));
            ui.add(egui::Slider::new(&mut cave_tool.carve_depth, 5.0..=50.0).text("Дистанция луча (м)"));

            match cave_tool.mode {
                CaveBrushMode::InflateSphere => {
                    ui.weak("Зажмите ЛКМ внутри блока пещеры и тяните мышь вправо, чтобы «надуть» зал.");
                }
                CaveBrushMode::CarveTunnel => {
                    ui.weak("Зажмите ЛКМ и ведите курсором, чтобы пробить неровный проход или спуск.");
                }
                CaveBrushMode::AddRock => {
                    ui.weak("Зажмите ЛКМ, чтобы нарастить каменные уступы, колонны или сталактиты.");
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
