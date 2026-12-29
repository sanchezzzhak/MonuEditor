
use crate::engine::materials::*;
use bevy_egui::egui;

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    lib: &mut MaterialLibrary,
    state: &mut super::material_graph::MaterialGraphEditorState,
    preview_texture_id: Option<egui::TextureId>,
) {
    let graph_name = lib.active_graph_name.clone();

    let Some(graph) = lib.graphs.get_mut(&graph_name) else {
        ui.weak("Select a Material Graph.");
        return;
    };

    let mut changed = false;

    egui::ScrollArea::vertical()
        .id_salt("material_details_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());

            // Header
            ui.horizontal(|ui| {
                ui.heading("Details");

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.weak("•••");
                    },
                );
            });

            ui.separator();

            let selected_node = state.selected_node;

            if let Some(node_id) = selected_node {
                if let Some(node) = graph.nodes.iter_mut()
                    .find(|node| node.id == node_id)
                {
                    ui.horizontal(|ui| {
                        ui.strong(format!(
                            "Node: {} #{}",
                            node.title,
                            node.id
                        ));

                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("Reset to Default").clicked() {
                                    changed |= reset_node(node);
                                }
                            },
                        );
                    });

                    if let MaterialNodeKind::LayerMask { layer_name } = &node.kind {
                        ui.weak(format!("Layer: {layer_name}"));
                    }
                }
            } else {
                ui.weak("Select a node in Material Graph.");
            }

            ui.add_space(8.0);

            // Material Preview — actual GPU preview is connected separately.
            egui::CollapsingHeader::new("Material Preview")
                .default_open(true)
                .show(ui, |ui| {
                    let available_width = ui.available_width();
                    let aspect_ratio :f32 = 768.0 / 512.0;
                    let max_height :f32 = 175.0;

                    let preview_height = max_height.min(available_width / aspect_ratio);
                    let preview_size = egui::vec2(
                        preview_height * aspect_ratio,
                        preview_height,
                    );

                    let container_size = egui::vec2(available_width, preview_height);

                    ui.allocate_ui_with_layout(
                        container_size,
                        egui::Layout::centered_and_justified(
                            egui::Direction::LeftToRight,
                        ),
                        |ui| {
                            if let Some(texture_id) = preview_texture_id {
                                ui.add(
                                    egui::Image::new((texture_id, preview_size))
                                    .fit_to_exact_size(preview_size),
                                );
                            } else {
                                let (rect, _) = ui.allocate_exact_size(
                                    preview_size,
                                    egui::Sense::hover(),
                                );

                                ui.painter().rect_filled(
                                    rect,
                                    6.0,
                                    ui.visuals().extreme_bg_color,
                                );

                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "Material Preview is initializing...",
                                    egui::FontId::proportional(13.0),
                                    ui.visuals().weak_text_color(),
                                );
                            }
                        },
                    );

                    ui.label(
                        egui::RichText::new(format!("Preview: {graph_name}"))
                        .small(),
                    );
                });

            // General & Domain
            egui::CollapsingHeader::new("General & Domain")
                .default_open(true)
                .show(ui, |ui| {
                    egui::Grid::new("material_details_general")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Domain");

                            egui::ComboBox::from_id_salt("material_details_domain")
                                .selected_text(format!("{:?}", graph.domain))
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    changed |= ui.selectable_value(
                                        &mut graph.domain,
                                        MaterialDomain::Surface,
                                        "Surface",
                                    ).changed();

                                    changed |= ui.selectable_value(
                                        &mut graph.domain,
                                        MaterialDomain::Terrain,
                                        "Terrain",
                                    ).changed();
                                });

                            ui.end_row();

                            ui.label("Graph Nodes");
                            ui.label(graph.nodes.len().to_string());
                            ui.end_row();

                            ui.label("Graph Links");
                            ui.label(graph.links.len().to_string());
                            ui.end_row();

                            ui.label("IR Optimize");
                            ui.label("Compile to inspect");
                            ui.end_row();
                        });
                });

            // Selected Node Properties
            egui::CollapsingHeader::new("Selected Node Properties")
                .default_open(true)
                .show(ui, |ui| {
                    let Some(node_id) = state.selected_node else {
                        ui.weak("No node selected.");
                        return;
                    };

                    let Some(node) = graph.nodes.iter_mut()
                        .find(|node| node.id == node_id)
                        else {
                            ui.weak("Selected node no longer exists.");
                            return;
                        };

                    changed |= draw_node_properties(ui, node);
                });

            // Resolve selected material layer.
            let layer_id = state.selected_layer.or_else(|| {
                graph.layer_stack.layers.first().map(|layer| layer.id)
            });

            if state.selected_layer.is_none() {
                state.selected_layer = layer_id;
            }


            // Material Layer Properties
            egui::CollapsingHeader::new("Material Layer Properties")
                .default_open(true)
                .show(ui, |ui| {
                    let Some(layer_id) = state.selected_layer.or_else(|| {
                        graph.layer_stack.layers.first().map(|layer| layer.id)
                    }) else {
                        ui.weak("No material layers.");
                        return;
                    };

                    let Some(layer) = graph.layer_stack.get_layer_mut(layer_id) else {
                        ui.weak("Selected layer was not found.");
                        return;
                    };

                    changed |= draw_material_layer_properties(ui, layer);
                });


            // Layer PBR Textures
            egui::CollapsingHeader::new("Layer PBR Textures")
                .default_open(true)
                .show(ui, |ui| {
                    let Some(layer_id) = layer_id else {
                        ui.weak("No material layers.");
                        return;
                    };

                    let Some(layer) = graph.layer_stack.get_layer_mut(layer_id) else {
                        ui.weak("Selected layer was not found.");
                        return;
                    };

                    ui.strong(&layer.name);
                    ui.separator();

                    changed |= draw_texture_slot(
                        ui,
                        "Base Color",
                        &mut layer.textures.base_color,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "Normal Map",
                        &mut layer.textures.normal,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "Roughness",
                        &mut layer.textures.roughness,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "Metallic",
                        &mut layer.textures.metallic,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "AO",
                        &mut layer.textures.ao,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "Height",
                        &mut layer.textures.height,
                    );

                    changed |= draw_texture_slot(
                        ui,
                        "Emissive",
                        &mut layer.textures.emissive,
                    );
                });

            // Footer
            ui.add_space(8.0);
            ui.separator();

            ui.horizontal(|ui| {
                ui.weak(format!("Graph: {graph_name}"));

                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.weak(&state.compile_status);
                    },
                );
            });
        });

    if changed && !lib.dirty_graphs.contains(&graph_name) {
        lib.dirty_graphs.push(graph_name);
        state.compile_status = "Material modified".into();
    }
}

fn draw_preview(preview_texture_id: Option<egui::TextureId>, graph_name: &String, ui: &mut egui::Ui) {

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
    slot: &mut Option<LayerTextureSlot>,
) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(label);

        let current_name = slot.as_ref()
            .and_then(|slot| slot.path.as_ref())
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "[None]".into());

        ui.label(egui::RichText::new(current_name).small());

        if ui.button("...").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter(
                    "Textures",
                    &["png", "jpg", "jpeg", "tga", "bmp", "ktx2"],
                )
                .pick_file()
            {
                let label = path.file_stem()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| label.to_string());

                let target = slot.get_or_insert_with(|| LayerTextureSlot {
                    label: label.clone(),
                    path: None,
                    fallback_tint: [1.0; 3],
                });

                target.label = label;
                target.path = Some(path);
                changed = true;
            }
        }

        if ui.button("×").on_hover_text("Clear texture").clicked() {
            if slot.take().is_some() {
                changed = true;
            }
        }
    });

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

