use crate::editor::material_preview::PreviewMeshShape;
use crate::editor::theme::MonuPalette;
use crate::engine::materials::ir::IrOptimizationStats;
use crate::engine::materials::*;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    lib: &mut MaterialLibrary,
    state: &mut super::material_graph::MaterialGraphEditorState,
    preview_texture_id: Option<egui::TextureId>,
    mut preview_shape: PreviewMeshShape,
    ir_stats: Option<IrOptimizationStats>,
) -> PreviewMeshShape {
    let graph_name = lib.active_graph_name.clone();

    let Some(graph) = lib.graphs.get_mut(&graph_name) else {
        ui.weak("Select a Material Graph.");
        return preview_shape;
    };

    let mut changed = false;

    egui::ScrollArea::vertical()
        .id_salt("material_details_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Шапка панели Details
            ui.horizontal(|ui| {
                ui.heading("Details");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(node_id) = state.selected_node {
                        if let Some(node) = graph.nodes.iter_mut().find(|n| n.id == node_id) {
                            if ui.small_button("↺ Reset").clicked() {
                                changed |= reset_node(node);
                            }
                        }
                    }
                });
            });

            if let Some(node_id) = state.selected_node {
                if let Some(node) = graph.nodes.iter().find(|n| n.id == node_id) {
                    ui.label(
                        RichText::new(format!("Node: {} #{}", node.title, node.id))
                        .strong()
                        .color(MonuPalette::ACCENT),
                    );
                }
            }
            ui.separator();

            // 1. Live Preview + переключатель формы
            draw_preview(ui, preview_texture_id, &graph_name, &mut preview_shape);
            ui.add_space(6.0);

            // 2. General & Domain + статистика оптимизатора IR
            egui::CollapsingHeader::new(RichText::new("General & Domain").strong())
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new("material_details_general")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("Domain").color(MonuPalette::TEXT_MUTED));
                            egui::ComboBox::from_id_salt("material_details_domain")
                                .selected_text(format!("{:?}", graph.domain))
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    changed |= ui
                                        .selectable_value(&mut graph.domain, MaterialDomain::Surface, "Surface")
                                        .changed();
                                    changed |= ui
                                        .selectable_value(&mut graph.domain, MaterialDomain::Terrain, "Terrain")
                                        .changed();
                                });
                            ui.end_row();

                            ui.label(RichText::new("IR Optimize").color(MonuPalette::TEXT_MUTED));
                            if let Some(stats) = ir_stats {
                                ui.label(
                                    RichText::new(format!(
                                        "{} nodes | {} folded | -{} dead",
                                        graph.nodes.len(),
                                        stats.constants_folded,
                                        stats.instructions_removed
                                    ))
                                    .small()
                                    .color(Color32::from_rgb(100, 210, 130)),
                                );
                            } else {
                                ui.weak("Not compiled");
                            }
                            ui.end_row();
                        });
                });

            // 3. Selected Node Properties
            egui::CollapsingHeader::new(RichText::new("Selected Node Properties").strong())
                .default_open(true)
                .show(ui, |ui| {
                    let Some(node_id) = state.selected_node else {
                        ui.weak("Кликните по ноде на графе");
                        return;
                    };
                    let Some(node) = graph.nodes.iter_mut().find(|n| n.id == node_id) else {
                        ui.weak("Нода не найдена");
                        return;
                    };
                    changed |= draw_node_properties(ui, node);
                });

            if state.selected_layer.is_none() {
                state.selected_layer = graph.layer_stack.layers.first().map(|l| l.id);
            }

            // 4. Material Layer Properties
            egui::CollapsingHeader::new(RichText::new("Material Layer Properties").strong())
                .default_open(true)
                .show(ui, |ui| {
                    let Some(layer) = state
                        .selected_layer
                        .and_then(|id| graph.layer_stack.get_layer_mut(id))
                        else {
                            ui.weak("Нет слоёв в Material Layers");
                            return;
                        };
                    changed |= draw_material_layer_properties(ui, layer);
                });

            // 5. Layer PBR Textures (32x32 миниатюры + свотчи + сброс)
            egui::CollapsingHeader::new(RichText::new("Layer PBR Textures").strong())
                .default_open(true)
                .show(ui, |ui| {
                    let Some(layer) = state
                        .selected_layer
                        .and_then(|id| graph.layer_stack.get_layer_mut(id))
                        else {
                            ui.weak("Нет слоёв в Material Layers");
                            return;
                        };

                    for (label, default_tint, slot) in [
                        ("Base Color", [0.7, 0.7, 0.7], &mut layer.textures.base_color),
                        ("Normal Map", [0.5, 0.5, 1.0], &mut layer.textures.normal),
                        ("Roughness", [0.8, 0.8, 0.8], &mut layer.textures.roughness),
                        ("AO", [1.0, 1.0, 1.0], &mut layer.textures.ao),
                        ("Metallic", [0.0, 0.0, 0.0], &mut layer.textures.metallic),
                        ("Height", [0.0, 0.0, 0.0], &mut layer.textures.height),
                        ("Emissive", [0.0, 0.0, 0.0], &mut layer.textures.emissive),
                    ] {
                        changed |= draw_texture_slot(ui, label, default_tint, slot);
                    }
                });

            ui.add_space(8.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.weak(format!("Graph: {graph_name}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(&state.compile_status);
                });
            });
        });

    if changed && !lib.dirty_graphs.contains(&graph_name) {
        lib.dirty_graphs.push(graph_name);
        state.compile_status = "Material modified".into();
    }

    preview_shape
}

fn draw_preview(
    ui: &mut egui::Ui,
    preview_texture_id: Option<egui::TextureId>,
    graph_name: &str,
    shape: &mut PreviewMeshShape,
) {
    egui::CollapsingHeader::new(RichText::new("Material Preview").strong())
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.weak(format!("Preview: {graph_name}"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.selectable_value(shape, PreviewMeshShape::Plane, "▱");
                    ui.selectable_value(shape, PreviewMeshShape::Cube, "⬛");
                    ui.selectable_value(shape, PreviewMeshShape::Sphere, "⚪");
                });
            });

            let available_width = ui.available_width();
            let aspect_ratio: f32 = 768.0 / 512.0;
            let preview_height = 175.0_f32.min(available_width / aspect_ratio);
            let preview_size = egui::vec2(preview_height * aspect_ratio, preview_height);

            if let Some(texture_id) = preview_texture_id {
                ui.add(egui::Image::new((texture_id, preview_size)).fit_to_exact_size(preview_size));
            } else {
                let (rect, _) = ui.allocate_exact_size(preview_size, egui::Sense::hover());
                ui.painter().rect_filled(rect, 6.0, MonuPalette::BG_DARKEST);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Preview initializing...",
                    egui::FontId::proportional(13.0),
                    MonuPalette::TEXT_MUTED,
                );
            }
        });
}

fn draw_node_properties(
    ui: &mut egui::Ui,
    node: &mut MaterialNode,
) -> bool {
    let mut changed = false;

    match &mut node.kind {
        MaterialNodeKind::TriplanarSample { sharpness } => {
            changed |= slider(
                ui,
                "Sharpness",
                sharpness,
                0.1..=64.0,
            );
        }

        MaterialNodeKind::Texture2DSample { uv_scale } => {
            changed |= slider(
                ui,
                "UV Scale",
                uv_scale,
                0.001..=100.0,
            );
        }

        MaterialNodeKind::ScalarParam {
            name,
            default,
            min,
            max,
        } => {
            changed |= text_row(ui, "Name", name);
            changed |= drag_row(ui, "Default", default, 0.02);
            changed |= drag_row(ui, "Min", min, 0.02);
            changed |= drag_row(ui, "Max", max, 0.02);
        }

        MaterialNodeKind::VectorParam { name, default } => {
            changed |= text_row(ui, "Name", name);

            ui.horizontal(|ui| {
                ui.label("Default");

                for (axis, value) in ["X", "Y", "Z"].into_iter().zip(default.iter_mut()) {
                    changed |= ui.add(
                        egui::DragValue::new(value).speed(0.01)
                    ).changed().then_some(()).is_some();
                    ui.label(axis);
                }
            });
        }

        MaterialNodeKind::TextureSlotParam { name } => {
            changed |= text_row(ui, "Texture Slot", name);
        }

        MaterialNodeKind::Smoothstep { edge0, edge1 } => {
            changed |= drag_row(ui, "Edge 0", edge0, 0.02);
            changed |= drag_row(ui, "Edge 1", edge1, 0.02);
        }

        MaterialNodeKind::HeightMask { min_h, max_h } => {
            changed |= drag_row(ui, "Min Height", min_h, 0.1);
            changed |= drag_row(ui, "Max Height", max_h, 0.1);
        }

        MaterialNodeKind::WorldGrid {
            cell_size,
            line_width,
            base_color,
            line_color,
        } => {
            changed |= drag_row(ui, "Cell Size", cell_size, 0.1);
            changed |= drag_row(ui, "Line Width", line_width, 0.01);

            ui.label("Base Color");
            changed |= ui.color_edit_button_rgb(base_color).changed();

            ui.label("Line Color");
            changed |= ui.color_edit_button_rgb(line_color).changed();
        }

        MaterialNodeKind::ConstFloat(value) => {
            changed |= drag_row(ui, "Value", value, 0.02);
        }

        MaterialNodeKind::ConstVec3(value) => {
            ui.label("Value");
            changed |= ui.color_edit_button_rgb(value).changed();
        }

        MaterialNodeKind::Output
            | MaterialNodeKind::WorldPosition
            | MaterialNodeKind::WorldNormal
            | MaterialNodeKind::UvCoord
            | MaterialNodeKind::VertexColor
            | MaterialNodeKind::Add
            | MaterialNodeKind::Multiply
            | MaterialNodeKind::Lerp
            | MaterialNodeKind::SlopeMask
            | MaterialNodeKind::MakeMaterialAttributes
            | MaterialNodeKind::BreakMaterialAttributes
            | MaterialNodeKind::LayerBlend
            | MaterialNodeKind::LayerMask { .. } => {
                ui.weak("This node has no editable parameters.");
            }
    }

    changed
}

fn draw_texture_slot(
    ui: &mut egui::Ui,
    label: &str,
    default_tint: [f32; 3],
    slot: &mut Option<LayerTextureSlot>,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        let tint = slot.as_ref().map(|s| s.fallback_tint).unwrap_or(default_tint);
        let swatch = Color32::from_rgb(
            (tint[0].clamp(0.0, 1.0) * 255.0) as u8,
            (tint[1].clamp(0.0, 1.0) * 255.0) as u8,
            (tint[2].clamp(0.0, 1.0) * 255.0) as u8,
        );

        let (rect, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(4), swatch);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, MonuPalette::BORDER),
            egui::StrokeKind::Inside,
        );

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(label).small().color(MonuPalette::TEXT_MUTED));

            ui.horizontal(|ui| {
                let current_name = slot
                    .as_ref()
                    .and_then(|s| s.path.as_ref())
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "[None]".into());

                if ui.button(RichText::new(current_name).small()).clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Textures", &["png", "jpg", "jpeg", "tga", "bmp", "ktx2"])
                        .pick_file()
                    {
                        let stem = path
                            .file_stem()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| label.to_string());

                        let target = slot.get_or_insert_with(|| LayerTextureSlot {
                            label: stem.clone(),
                            path: None,
                            fallback_tint: default_tint,
                        });
                        target.label = stem;
                        target.path = Some(path);
                        changed = true;
                    }
                }

                if let Some(s) = slot.as_mut() {
                    changed |= ui.color_edit_button_rgb(&mut s.fallback_tint).changed();
                }

                if slot.is_some() && ui.small_button("↺").on_hover_text("Сбросить слот").clicked() {
                    *slot = None;
                    changed = true;
                }
            });
        });
    });
    ui.add_space(3.0);
    changed
}

fn slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::Slider::new(value, range)
            .show_value(true),
        ).changed()
    }).inner
}

fn drag_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    speed: f64,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(egui::DragValue::new(value).speed(speed)).changed()
    }).inner
}

fn text_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.text_edit_singleline(value).changed()
    }).inner
}

fn reset_node(node: &mut MaterialNode) -> bool {
    match &mut node.kind {
        MaterialNodeKind::TriplanarSample { sharpness } => *sharpness = 4.0,
        MaterialNodeKind::Texture2DSample { uv_scale } => *uv_scale = 1.0,
        MaterialNodeKind::ScalarParam { default, min, max, .. } => {
            *default = 0.5;
            *min = 0.0;
            *max = 1.0;
        }
        MaterialNodeKind::VectorParam { default, .. } => *default = [1.0; 3],
        MaterialNodeKind::Smoothstep { edge0, edge1 } => {
            *edge0 = 0.2;
            *edge1 = 0.8;
        }
        MaterialNodeKind::HeightMask { min_h, max_h } => {
            *min_h = 20.0;
            *max_h = 80.0;
        }
        MaterialNodeKind::ConstFloat(value) => *value = 0.0,
        MaterialNodeKind::ConstVec3(value) => *value = [1.0; 3],
        _ => return false,
    }

    true
}


fn draw_material_layer_properties(
    ui: &mut egui::Ui,
    layer: &mut MaterialLayer,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.strong(&layer.name);

        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.weak(format!("#{}", layer.id));
            },
        );
    });

    ui.separator();

    changed |= ui.checkbox(&mut layer.enabled, "Enabled").changed();

    changed |= ui
        .checkbox(&mut layer.auto_layer, "Auto-Layer (по высоте / уклону)")
        .changed();

    if layer.auto_layer {
        ui.horizontal(|ui| {
            if ui.small_button("+ Height").clicked() {
                layer.masks.push(LayerMask {
                    source: LayerMaskSource::Height { min: 20.0, max: 80.0 },
                    strength: 1.0,
                    contrast: 1.0,
                    inverted: false,
                    combine_mode: MaskCombineMode::Multiply,
                    curve: MaskCurve::default(),
                });
                changed = true;
            }
            if ui.small_button("+ Slope").clicked() {
                layer.masks.push(LayerMask {
                    source: LayerMaskSource::Slope { min: 0.25, max: 0.55 },
                    strength: 1.0,
                    contrast: 1.0,
                    inverted: false,
                    combine_mode: MaskCombineMode::Multiply,
                    curve: MaskCurve::default(),
                });
                changed = true;
            }
        });

        let mut remove_mask = None;
        for (m_idx, mask) in layer.masks.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                match &mut mask.source {
                    LayerMaskSource::Height { min, max } => {
                        ui.label("Height:");
                        changed |= ui
                            .add(egui::DragValue::new(min).speed(1.0)
                             .range(-10000.0..=(*max - 0.1)).prefix("Min: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(max).speed(1.0)
                            .range((*min + 0.1)..=10000.0).prefix("Max: "))
                            .changed();
                    }
                    LayerMaskSource::Slope { min, max } => {
                        ui.label("Slope:");
                        changed |= ui
                            .add(egui::DragValue::new(min).speed(0.02)
                            .range(0.0..=(*max - 0.01).max(0.0)).prefix("Min: "))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(max).speed(0.02)
                            .range((*min + 0.01).min(1.0)..=1.0).prefix("Max: "))
                            .changed();
                    }
                    LayerMaskSource::Biome { tag } => {
                        ui.label("Biome:");
                        changed |= ui.text_edit_singleline(tag).changed();
                    }
                    _ => {}
                }
                changed |= ui.checkbox(&mut mask.inverted, "Inv").changed();
                if ui.small_button("×").clicked() {
                    remove_mask = Some(m_idx);
                }
            });
        }
        if let Some(idx) = remove_mask {
            layer.masks.remove(idx);
            changed = true;
        }
    }


    egui::Grid::new(("material_layer_details", layer.id))
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            ui.label("Blend Mode");

            egui::ComboBox::from_id_salt(("layer_details_blend", layer.id))
                .selected_text(format!("{:?}", layer.blend_mode))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for (mode, label) in [
                        (LayerBlendMode::Normal, "Opaque / Normal"),
                        (LayerBlendMode::Add, "Add"),
                        (LayerBlendMode::Multiply, "Multiply"),
                        (LayerBlendMode::Height, "Height"),
                    ] {
                        changed |= ui
                            .selectable_value(&mut layer.blend_mode, mode, label)
                            .changed();
                    }
                });

            ui.end_row();

            ui.label("UV Scale");

            ui.horizontal(|ui| {
                ui.label("X");
                changed |= ui.add(
                    egui::DragValue::new(&mut layer.uv_scale[0])
                    .speed(0.01)
                    .range(0.001..=1000.0),
                ).changed();

                ui.label("Y");
                changed |= ui.add(
                    egui::DragValue::new(&mut layer.uv_scale[1])
                    .speed(0.01)
                    .range(0.001..=1000.0),
                ).changed();
            });

            ui.end_row();

            ui.label("Triplanar");
            changed |= ui.checkbox(&mut layer.triplanar, "").changed();
            ui.end_row();

            if layer.triplanar {
                ui.label("Sharpness");
                changed |= ui.add(
                    egui::Slider::new(
                        &mut layer.triplanar_sharpness,
                        0.1..=64.0,
                    )
                    .show_value(true),
                ).changed();
                ui.end_row();
            }

            ui.label("Macro Variation");
            changed |= ui.checkbox(&mut layer.macro_variation, "").changed();
            ui.end_row();

            if layer.macro_variation {
                ui.label("Macro Scale");
                changed |= ui.add(
                    egui::DragValue::new(&mut layer.macro_uv_scale)
                    .speed(0.001)
                    .range(0.001..=100.0)
                ).changed();
                ui.end_row();

                ui.label("Macro Distance");
                changed |= ui.add(
                    egui::DragValue::new(&mut layer.macro_distance)
                    .speed(1.0)
                    .suffix(" m")
                    .range(0.1..=100000.0)
                ).changed();
                ui.end_row();
            }

            ui.label("Paintable");
            changed |= ui.checkbox(&mut layer.paintable, "").changed();
            ui.end_row();
        });

    changed
}

