use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::terrain::{
    ActiveTerrain, ErosionBrush, TerrainBrush, TerrainBrushMode,
    TerrainCommand, TerrainCutAction, TerrainCutShape, TerrainCutTool,
    TerrainErosionState, TerrainId, TerrainManagerCommand,
    TerrainRoot, TerrainSettings,
};
use crate::engine::project::{ActiveLevel};
use crate::engine::CellCoord;
use std::fs;
use std::path::{Path, PathBuf};
use crate::engine::materials::MaterialLibrary;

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
    world: &mut World,
    interaction: &mut ViewportInteraction,
    terrain_cmds: &mut Vec<TerrainCommand>,
    cam_cell: CellCoord,
    brush: &mut TerrainBrush,
    cut_tool: &mut TerrainCutTool,
) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        let has_terrain = draw_terrain_management(ui, world);
        let subtab_id = ui.make_persistent_id("terrain_tools_subtab");
        let mut subtab = ui.ctx().data_mut(|d| d.get_temp::<u8>(subtab_id).unwrap_or(0));


        draw_terrain_base_controlls(ui, interaction, terrain_cmds, cam_cell, brush, has_terrain);

        ui.horizontal(|ui| {
            if ui.selectable_label(subtab == 0, "Скульпинг").clicked() {
                subtab = 0;
                if matches!(
                    interaction.active_tool,
                    ActiveViewportTool::TerrainHoles | ActiveViewportTool::TerrainErosion
                ) {
                    interaction.active_tool = ActiveViewportTool::TerrainSculpt;
                }
            }

            if ui.selectable_label(subtab == 1, "Вырезы").clicked() {
                subtab = 1;
                if matches!(
                    interaction.active_tool,
                    ActiveViewportTool::TerrainSculpt | ActiveViewportTool::TerrainErosion
                ) {
                    interaction.active_tool = ActiveViewportTool::TerrainHoles;
                }
            }

            if ui.selectable_label(subtab == 2, "Эрозия").clicked() {
                subtab = 2;
                if matches!(
                    interaction.active_tool,
                    ActiveViewportTool::TerrainSculpt | ActiveViewportTool::TerrainHoles
                ) {
                    interaction.active_tool = ActiveViewportTool::TerrainErosion;
                }
            }
        });

        ui.ctx().data_mut(|d| d.insert_temp(subtab_id, subtab));
        ui.separator();

        match subtab {
            0 => draw_sculpting_tab(
                ui,
                interaction,
                terrain_cmds,
                cam_cell,
                brush,
                has_terrain,
            ),
            1 => draw_holes_tab(ui, interaction, cut_tool, has_terrain),
            _ => draw_erosion_tab(ui, world, interaction, has_terrain),
        }
    });
}

fn draw_terrain_management(ui: &mut egui::Ui, world: &mut World) -> bool {
    let active_id = world.resource::<ActiveTerrain>().id;
    let level_id = world
        .get_resource::<ActiveLevel>()
        .map(|level| level.id.0)
        .unwrap_or(0);

    let mut terrains: Vec<(TerrainId, String, bool, TerrainSettings)> = {
        let mut query = world.query::<(&TerrainRoot, &TerrainSettings)>();
        query
        .iter(world)
        .map(|(root, settings)| (root.id, root.name.clone(), root.visible, settings.clone()))
        .collect()
    };
    terrains.sort_by_key(|item| item.0.0);

    let active_terrain = active_id.and_then(|id| terrains.iter().find(|t| t.0 == id).cloned());

    ui.horizontal(|ui| {
        let active_name = active_terrain
            .as_ref()
            .map(|t| t.1.as_str())
            .unwrap_or("Нет Terrain");

        egui::ComboBox::from_id_salt(("active_terrain_select", level_id))
            .selected_text(active_name)
            .width((ui.available_width() - 96.0).max(90.0))
            .show_ui(ui, |ui| {
                for (id, name, _, _) in &terrains {
                    if ui.selectable_label(active_id == Some(*id), name).clicked() {
                        world.write_message(TerrainManagerCommand::Select { id: *id });
                    }
                }
            });

        if ui.button("＋ Создать").clicked() {
            world.write_message(TerrainManagerCommand::Create {
                name: String::new(),
            });
        }
    });

    let Some((id, name, visible, current_settings)) = active_terrain else {
        ui.weak("Создайте Terrain, чтобы начать работу.");
        return false;
    };

    egui::CollapsingHeader::new(
        RichText::new("Параметры активного Terrain")
        .size(11.5)
        .color(MonuPalette::TEXT_MUTED),
    )
        .default_open(false)
        .show(ui, |ui| {
            let rename_id = ui.make_persistent_id(("terrain_rename", level_id, id.0));
            let mut edit_name = ui
                .ctx()
                .data_mut(|d| d.get_temp::<String>(rename_id))
                .unwrap_or_else(|| name.clone());

            ui.horizontal(|ui| {
                ui.label("Имя:");
                ui.add(
                    egui::TextEdit::singleline(&mut edit_name)
                    .desired_width((ui.available_width() - 75.0).max(80.0)),
                );
                if ui.small_button("✓").on_hover_text("Переименовать").clicked() {
                    let new_name = edit_name.trim();
                    if !new_name.is_empty() && new_name != name {
                        world.write_message(TerrainManagerCommand::Rename {
                            id,
                            name: new_name.to_string(),
                        });
                    }
                }
            });


            ui.ctx().data_mut(|d| d.insert_temp(rename_id, edit_name));

            let mut new_visibility = visible;
            if ui.checkbox(&mut new_visibility, "Видимый").changed() {
                world.write_message(TerrainManagerCommand::SetVisibility {
                    id,
                    visible: new_visibility,
                });
            }

            let settings_id = ui.make_persistent_id(("terrain_settings", level_id, id.0));
            let mut edited = ui
                .ctx()
                .data_mut(|d| d.get_temp::<TerrainSettings>(settings_id))
                .unwrap_or(current_settings);

            let mut changed = false;
            ui.horizontal(|ui| {
                ui.label("Разрешение чанка:");
                changed |= ui
                    .add(egui::DragValue::new(&mut edited.chunk_resolution).range(2..=1025))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Макс. высота:");
                changed |= ui
                    .add(egui::DragValue::new(&mut edited.max_height).speed(1.0).range(1.0..=10000.0))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Global Y:");
                changed |= ui
                    .add(egui::DragValue::new(&mut edited.global_y).speed(0.5).suffix(" м"))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Seed / Амплитуда:");
                changed |= ui.add(egui::DragValue::new(&mut edited.generation_seed)).changed();
                changed |= ui
                    .add(
                        egui::DragValue::new(&mut edited.generation_amplitude)
                        .speed(1.0)
                        .range(0.0..=5000.0),
                    )
                    .changed();
            });

            // Выбор Material Instance для режима Preview.
            let material_options: Vec<String> = match world.get_resource::<MaterialLibrary>() {
                Some(library) => {
                    let mut names: Vec<String> = library.instances.keys().cloned().collect();
                    names.sort();

                    if names.len() != 3 {
                        warn!(
                            "Terrain Preview Material Picker: найдено {} инстансов: {:?}",
                            names.len(),
                            names
                        );
                    }

                    names
                }
                None => {
                    error!("Terrain Preview Material Picker: MaterialLibrary resource отсутствует");
                    Vec::new()
                }
            };

            ui.horizontal(|ui| {
                ui.label("Preview Material:");

                egui::ComboBox::from_id_salt((
                    "terrain_preview_material",
                    level_id,
                    id.0,
                ))
                    .selected_text(&edited.preview_material)
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for material_name in &material_options {
                            if ui.selectable_value(
                                &mut edited.preview_material,
                                material_name.clone(),
                                material_name,
                            ).changed() {
                                changed = true;
                            }
                        }
                    });
            });


            ui.ctx().data_mut(|d| d.insert_temp(settings_id, edited.clone()));
            if changed {
                world.write_message(TerrainManagerCommand::UpdateSettings {
                    id,
                    settings: edited,
                });
            }

            ui.separator();
            let delete_id = ui.make_persistent_id(("terrain_delete_confirm", level_id, id.0));
            let mut confirm = ui.ctx().data_mut(|d| d.get_temp::<bool>(delete_id)).unwrap_or(false);

            if !confirm {
                if ui.button("Удалить Terrain").clicked() {
                    confirm = true;
                }
            } else {
                ui.colored_label(Color32::LIGHT_RED, "Удалить Terrain и все его чанки?");
                ui.horizontal(|ui| {
                    if ui.button("Да, удалить").clicked() {
                        world.write_message(TerrainManagerCommand::Delete { id });
                        confirm = false;
                    }
                    if ui.button("Отмена").clicked() {
                        confirm = false;
                    }
                });
            }
            ui.ctx().data_mut(|d| d.insert_temp(delete_id, confirm));
        });

    ui.separator();
    let mut render_mode = world.resource_mut::<crate::engine::terrain::generator::TerrainRenderMode>();
    ui.checkbox(
        &mut render_mode.gpu_sculpt_enabled,
        "⚡ Быстрое обновление меша при лепке (авто-сброс)",
    );
    if render_mode.gpu_sculpt_enabled {
        ui.add(
            egui::Slider::new(&mut render_mode.bake_delay_secs, 0.1..=2.0)
            .text("Задержка сброса (с)"),
        );
    }

    ui.separator();
    
    true
}

fn draw_terrain_base_controlls(
    ui: &mut egui::Ui,
    _interaction: &mut ViewportInteraction,
    terrain_cmds: &mut Vec<TerrainCommand>,
    cam_cell: CellCoord,
    _brush: &mut TerrainBrush,
    has_terrain: bool,
) {
    if !has_terrain {
        ui.weak("Сначала создайте Terrain в блоке Terrain Management.");
        return;
    }

    let cache_id = ui.make_persistent_id("terrain_import_ui_cache");
    let mut cache = ui
        .ctx()
        .data_mut(|d| d.get_temp::<ImportUiCache>(cache_id).unwrap_or_default());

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

    if ui
        .add_sized(
            [ui.available_width(), 24.0],
            egui::Button::new("📂 Load All Chunks"),
        )
        .clicked()
    {
        terrain_cmds.push(TerrainCommand::LoadAllChunks);
    }

    ui.add_space(6.0);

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
                ui.add(egui::DragValue::new(&mut cache.min_height).speed(1.0).prefix("Min: "));
                ui.add(egui::DragValue::new(&mut cache.max_height).speed(1.0).prefix("Max: "));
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
}


fn draw_sculpting_tab(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    terrain_cmds: &mut Vec<TerrainCommand>,
    _cam_cell: CellCoord,
    brush: &mut TerrainBrush,
    has_terrain: bool,
) {
    if !has_terrain {
        ui.weak("Сначала создайте Terrain в блоке Terrain Management.");
        return;
    }
    
    let mut sculpt_active = interaction.active_tool == ActiveViewportTool::TerrainSculpt;
    if ui.checkbox(&mut sculpt_active, "🖌 Enable Sculpt Brush (ЛКМ)").changed() {
        interaction.active_tool = if sculpt_active {
            ActiveViewportTool::TerrainSculpt
        } else {
            ActiveViewportTool::SelectAndTransform
        };
    }
    ui.add_space(4.0);

    ui.add_enabled_ui(sculpt_active, |ui| {
        draw_sculpt_controls(ui, brush, terrain_cmds);
    });
}

fn draw_sculpt_controls(
    ui: &mut egui::Ui,
    brush: &mut TerrainBrush,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    draw_brush_mode_selector(ui, brush);

    ui.add_space(8.0);
    draw_brush_basic_settings(ui, brush);

    ui.add_space(8.0);
    ui.separator();
    draw_brush_stamps_section(ui, brush, terrain_cmds);
}

fn draw_brush_mode_selector(ui: &mut egui::Ui, brush: &mut TerrainBrush) {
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
}

fn draw_brush_basic_settings(ui: &mut egui::Ui, brush: &mut TerrainBrush) {
    ui.label(
        RichText::new("BRUSH SETTINGS")
        .strong()
        .size(11.0)
        .color(MonuPalette::TEXT_MUTED),
    );
    ui.add(egui::Slider::new(&mut brush.radius, 2.0..=300.0).text("Radius (m)"));

    let is_single_stamp = brush.stamp.active.is_some() && brush.stamp.single_click;
    let strength_label = if is_single_stamp {
        "Height / Depth (m)"
    } else {
        "Strength"
    };
    ui.add(egui::Slider::new(&mut brush.strength, 1.0..=200.0).text(strength_label));

    let falloff_active = brush.stamp.active.is_none() || brush.stamp.use_falloff;
    ui.add_enabled_ui(falloff_active, |ui| {
        ui.add(egui::Slider::new(&mut brush.falloff, 0.2..=4.0).text("Falloff"));
        draw_falloff_preview(ui, brush);
    });

    if matches!(brush.mode, TerrainBrushMode::Flatten) {
        ui.add(
            egui::DragValue::new(&mut brush.target_height)
            .speed(0.5)
            .prefix("Target Height (m): "),
        );
    }
}

fn draw_brush_stamps_section(
    ui: &mut egui::Ui,
    brush: &mut TerrainBrush,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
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

    let cols = 3;
    let spacing = 6.0;
    let card_w = ((ui.available_width() - spacing * (cols as f32 - 1.0)) / cols as f32).max(64.0);
    let thumb_h = 46.0;

    egui::Grid::new("brush_stamps_cards_grid")
        .num_columns(cols)
        .spacing([spacing, spacing])
        .show(ui, |ui| {
            // Карточка 0: Standard (без штампа)
            if draw_stamp_card(ui, "Standard", None, brush.stamp.active.is_none(), card_w, thumb_h) {
                brush.stamp.active = None;
            }

            for (idx, stamp) in brush.stamp.stamps.iter().enumerate(){
                if (idx + 1) % cols == 0 {
                    ui.end_row();
                }
                let selected = brush.stamp.active == Some(idx);
                if draw_stamp_card(ui, &stamp.name, Some(&stamp.mask), selected, card_w, thumb_h) {
                    brush.stamp.active = Some(idx);
                }
            }
        });


    let Some(stamp_idx) = brush.stamp.active else {
        return;
    };

    ui.add_space(6.0);
    let mut deg = brush.stamp.rotation.to_degrees();
    if ui
        .add(egui::Slider::new(&mut deg, 0.0..=360.0).text("Stamp Angle (°)"))
        .changed()
    {
        brush.stamp.rotation = deg.to_radians();
    }

    // Быстрые кнопки поворота штампа
    ui.horizontal(|ui| {
        if ui.small_button("-45°").clicked() {
            brush.stamp.rotation = (brush.stamp.rotation - std::f32::consts::FRAC_PI_4)
                .rem_euclid(std::f32::consts::TAU);
        }
        if ui.small_button("+45°").clicked() {
            brush.stamp.rotation = (brush.stamp.rotation + std::f32::consts::FRAC_PI_4)
                .rem_euclid(std::f32::consts::TAU);
        }
        if ui.small_button("0°").clicked() {
            brush.stamp.rotation = 0.0;
        }
        if ui
            .small_button("🎲 Случайный")
            .on_hover_text("Повернуть штамп на случайный угол")
            .clicked()
        {
            let pseudo = (ui.input(|i| i.time) * 997.0).fract() as f32;
            brush.stamp.rotation = pseudo * std::f32::consts::TAU;
        }
    });

    ui.add_space(4.0);
    ui.checkbox(
        &mut brush.stamp.single_click,
        "🎯 Stamp Click (одиночный оттиск по клику)",
    )
        .on_hover_text("Вкл: один клик ставит рельеф на высоту Height/Depth (m). Выкл: плавное рисование при удержании ЛКМ.");

    if ui
        .checkbox(
            &mut brush.stamp.follow_stroke_direction,
            "🧭 Follow Stroke Direction (поворот по движению)",
        )
        .on_hover_text("Автоматически поворачивает штамп вслед за курсором (удобно для каньонов и хребтов при выключенном Stamp Click).")
        .changed()
        && brush.stamp.follow_stroke_direction
    {
        // Для рисования длинных каньонов и хребтов удобнее сразу перейти в режим ведения мышью
        brush.stamp.single_click = false;
    }

    ui.checkbox(
        &mut brush.stamp.use_falloff,
        "Применять Falloff поверх штампа",
    );

    // Компактное 2D-превью выбранного штампа с учётом поворота
    if let Some(stamp) = brush.stamp.stamps.get(stamp_idx) {
        ui.add_space(4.0);
        draw_active_stamp_preview(ui, &stamp.mask, brush.stamp.rotation);
    }
}

fn draw_active_stamp_preview(
    ui: &mut egui::Ui,
    mask: &crate::engine::terrain::importer::GrayscaleGrid,
    rotation_rad: f32,
) {
    let size = 72.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(4), MonuPalette::BG_DARKEST);
    painter.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, MonuPalette::BORDER),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(4.0);
    let cells = 24;
    let cell_w = inner.width() / cells as f32;
    let cell_h = inner.height() / cells as f32;
    let (sin_r, cos_r) = rotation_rad.sin_cos();

    for y in 0..cells {
        for x in 0..cells {
            let nx = ((x as f32 + 0.5) / cells as f32) * 2.0 - 1.0;
            let ny = ((y as f32 + 0.5) / cells as f32) * 2.0 - 1.0;
            if nx * nx + ny * ny > 1.0 {
                continue;
            }
            let rx = nx * cos_r - ny * sin_r;
            let ry = nx * sin_r + ny * cos_r;
            let u = rx * 0.5 + 0.5;
            let v = ry * 0.5 + 0.5;
            let val = mask.sample_bilinear(u, v).clamp(0.0, 1.0);
            let lum = (20.0 + val * 220.0) as u8;

            let min = egui::pos2(
                inner.left() + x as f32 * cell_w,
                inner.top() + y as f32 * cell_h,
            );
            let max = egui::pos2(min.x + cell_w + 0.5, min.y + cell_h + 0.5);
            painter.rect_filled(
                egui::Rect::from_min_max(min, max),
                0.0,
                Color32::from_gray(lum),
            );
        }
    }

    // Стрелка направления ("вперёд") прямо поверх миниатюры
    let center = inner.center();
    let r = inner.width() * 0.45;
    let tip = center + egui::vec2(-sin_r * r, cos_r * r);
    painter.line_segment([center, tip], Stroke::new(1.5, MonuPalette::ACCENT));
}

fn draw_holes_tab(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    cut_tool: &mut TerrainCutTool,
    has_terrain: bool,
) {
    if !has_terrain {
        ui.weak("Сначала создайте ландшафт во вкладке «🏔 Ландшафт».");
        return;
    }

    let mut holes_active = interaction.active_tool == ActiveViewportTool::TerrainHoles;
    if ui
        .checkbox(&mut holes_active, "✂ Включить вырезание областей (ЛКМ)")
        .changed()
    {
        interaction.active_tool = if holes_active {
            ActiveViewportTool::TerrainHoles
        } else {
            ActiveViewportTool::SelectAndTransform
        };
    }

    ui.add_space(4.0);
    ui.add_enabled_ui(holes_active, |ui| {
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
                    egui::Slider::new(&mut cut_tool.size_meters, 1.0..=150.0).text("Размер (м)"),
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
                        .add_enabled(
                            !cut_tool.polygon_points.is_empty(),
                            egui::Button::new("✖ Очистить"),
                        )
                        .clicked()
                    {
                        cut_tool.clear_polygon_now = true;
                    }
                });
            }
        }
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
        if brush.stamp.stamps.iter().any(|s| s.name == name) {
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

fn draw_erosion_tab(
    ui: &mut egui::Ui,
    world: &mut World,
    interaction: &mut ViewportInteraction,
    has_terrain: bool,
) {
    if !has_terrain {
        ui.weak("Сначала создайте ландшафт во вкладке «Ландшафт».");
        return;
    }

    let mut brush_active = interaction.active_tool == ActiveViewportTool::TerrainErosion;
    if ui
        .checkbox(&mut brush_active, "Включить кисть эрозии (ЛКМ)")
        .changed()
    {
        interaction.active_tool = if brush_active {
            ActiveViewportTool::TerrainErosion
        } else {
            ActiveViewportTool::SelectAndTransform
        };
    }

    ui.add_space(4.0);
    ui.add_enabled_ui(brush_active, |ui| {
        {
            let mut brush = world.resource_mut::<ErosionBrush>();
            ui.label(
                RichText::new("BRUSH SETTINGS")
                .strong()
                .size(11.0)
                .color(MonuPalette::TEXT_MUTED),
            );
            ui.add(egui::Slider::new(&mut brush.radius, 2.0..=300.0).text("Radius (m)"));
            ui.add(egui::Slider::new(&mut brush.strength, 0.1..=100.0).text("Strength"));
        }

        ui.add_space(6.0);
        ui.separator();

        let mut erosion = world.resource_mut::<TerrainErosionState>();
        ui.label(
            RichText::new("EROSION PARAMETERS")
            .strong()
            .size(11.0)
            .color(MonuPalette::TEXT_MUTED),
        );

        ui.add(egui::Slider::new(&mut erosion.params.scale, 0.01..=1.0).text("Scale"));
        ui.add(egui::Slider::new(&mut erosion.params.strength, 0.0..=1.0).text("Erosion Strength"));
        ui.add(egui::Slider::new(&mut erosion.params.gully_weight, 0.0..=1.0).text("Gully Weight"));
        ui.add(egui::Slider::new(&mut erosion.params.detail, 0.0..=4.0).text("Detail"));

        ui.horizontal(|ui| {
            ui.label("Octaves:");
            ui.add(egui::DragValue::new(&mut erosion.params.octaves).range(1..=8));
        });

        let octaves = erosion.params.octaves;
        erosion.params.octave_rings.resize(octaves, [0.0, 1.0]);

        ui.add_space(6.0);
        ui.separator();
        ui.label(
            RichText::new("OCTAVE ZONES")
            .strong()
            .size(11.0)
            .color(MonuPalette::TEXT_MUTED),
        );

        ui.horizontal(|ui| {
            draw_octave_rings_radar(ui, &erosion.params.octave_rings, octaves);
            ui.vertical(|ui| {
                for i in 0..octaves {
                    let col = octave_ring_color(i, octaves);
                    ui.horizontal(|ui| {
                        ui.colored_label(col, "●");
                        ui.label(format!("Окт. {}:", i + 1));
                        let [ref mut r_min, ref mut r_max] = erosion.params.octave_rings[i];
                        ui.add(
                            egui::DragValue::new(r_min)
                            .range(0.0..=*r_max)
                            .speed(0.02)
                            .max_decimals(2),
                        );
                        ui.add(
                            egui::DragValue::new(r_max)
                            .range(*r_min..=1.0)
                            .speed(0.02)
                            .max_decimals(2),
                        );
                    });
                }
            });
        });
    });
}


fn octave_ring_color(idx: usize, total: usize) -> egui::Color32 {
    let t = idx as f32 / total.max(1) as f32;
    let r = ((0.35 + 0.55 * t) * 255.0) as u8;
    let g = ((0.85 - 0.35 * t) * 255.0) as u8;
    egui::Color32::from_rgb(r, g, 255)
}

fn draw_octave_rings_radar(ui: &mut egui::Ui, rings: &[[f32; 2]], octaves: usize) {
    let size = 116.0;
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, 6.0, crate::editor::theme::MonuPalette::BG_DARKEST);
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0, crate::editor::theme::MonuPalette::BORDER),
        egui::StrokeKind::Inside,
    );

    let center = rect.center();
    let max_r = size * 0.44;

    // Фоновая сетка радара (25%, 50%, 75%, 100%) + перекрестие
    let grid_stroke = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(18));
    for step in [0.25, 0.5, 0.75, 1.0] {
        painter.circle_stroke(center, max_r * step, grid_stroke);
    }
    painter.line_segment(
        [egui::pos2(center.x - max_r, center.y), egui::pos2(center.x + max_r, center.y)],
        grid_stroke,
    );
    painter.line_segment(
        [egui::pos2(center.x, center.y - max_r), egui::pos2(center.x, center.y + max_r)],
        grid_stroke,
    );

    // Кольца активных октав
    for (i, &[r_min, r_max]) in rings.iter().take(octaves).enumerate() {
        let base_col = octave_ring_color(i, octaves);
        let fill_col = egui::Color32::from_rgba_unmultiplied(
            base_col.r(),
            base_col.g(),
            base_col.b(),
            36,
        );
        let stroke = egui::Stroke::new(1.5, base_col);

        let r_in = max_r * r_min.clamp(0.0, 1.0);
        let r_out = max_r * r_max.clamp(0.0, 1.0);
        if r_out > r_in + 0.5 {
            let mid_r = (r_in + r_out) * 0.5;
            let thickness = r_out - r_in;
            painter.circle_stroke(center, mid_r, egui::Stroke::new(thickness, fill_col));
            if r_min > 0.01 {
                painter.circle_stroke(center, r_in, stroke);
            }
            painter.circle_stroke(center, r_out, stroke);
        }
    }
}

fn draw_stamp_card(
    ui: &mut egui::Ui,
    name: &str,
    mask: Option<&crate::engine::terrain::importer::GrayscaleGrid>,
    selected: bool,
    width: f32,
    thumb_h: f32,
) -> bool {
    let total_h = thumb_h + 20.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, total_h), egui::Sense::click());
    let painter = ui.painter_at(rect);

    let bg = if selected {
        MonuPalette::BG_WIDGET_HOVER
    } else if resp.hovered() {
        MonuPalette::BG_WIDGET
    } else {
        MonuPalette::BG_DARKEST
    };
    let border = if selected {
        Stroke::new(1.5, MonuPalette::ACCENT)
    } else {
        Stroke::new(1.0, MonuPalette::BORDER)
    };

    painter.rect_filled(rect, CornerRadius::same(5), bg);
    painter.rect_stroke(rect, CornerRadius::same(5), border, egui::StrokeKind::Inside);

    // Строго квадратная миниатюра по центру карточки, чтобы формы не сплющивались
    let side = (thumb_h - 4.0).min(width - 8.0).max(36.0);
    let thumb_rect = egui::Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 4.0 + side * 0.5),
        egui::vec2(side, side),
    );
    painter.rect_filled(thumb_rect, CornerRadius::same(3), Color32::from_rgb(14, 18, 26,));

    // Рисуем миниатюру высот 24x24 для чёткости тонких каньонов и Байкала
    let cells = 24;
    
    let cw = thumb_rect.width() / cells as f32;
    let ch = thumb_rect.height() / cells as f32;
    for y in 0..cells {
        for x in 0..cells {
            let u = (x as f32 + 0.5) / cells as f32;
            let v = (y as f32 + 0.5) / cells as f32;
            let val = match mask {
                Some(grid) => grid.sample_bilinear(u, v).clamp(0.0, 1.0),
                None => {
                    let dx = u * 2.0 - 1.0;
                    let dy = v * 2.0 - 1.0;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d >= 1.0 { 0.0 } else { 0.5 * (1.0 + (d * std::f32::consts::PI).cos()) }
                }
            };
            if val > 0.02 {
                let c_min = egui::pos2(thumb_rect.left() + x as f32 * cw, thumb_rect.top() + y as f32 * ch);
                let c_max = egui::pos2(c_min.x + cw + 0.5, c_min.y + ch + 0.5);
                let col = Color32::from_rgb(
                    (25.0 + val * 55.0) as u8,
                    (40.0 + val * 145.0) as u8,
                    (65.0 + val * 190.0) as u8,
                );
                painter.rect_filled(egui::Rect::from_min_max(c_min, c_max), 0.0, col);
            }
        }
    }

    painter.text(
        egui::pos2(rect.center().x, rect.bottom() - 9.0),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(10.5),
        if selected { Color32::WHITE } else { MonuPalette::TEXT_PRIMARY },
    );

    resp.clicked()
}
