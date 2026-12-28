
use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, RichText};
use crate::engine::materials::{
    AssignedMaterial,
    LayerTextureSlot,
    MaterialInstanceAsset,
    MaterialLibrary,
    MaterialNodeKind,
};
use std::collections::HashMap;

pub fn draw_material_instance_section(
    ui: &mut egui::Ui,
    world: &mut World,
    selected_entities: &[Entity],
) {
    let Some(&primary) = selected_entities.first() else {
        return;
    };

    let current_inst_name = world
        .get::<AssignedMaterial>(primary)
        .map(|assigned| assigned.instance_name.clone())
        .unwrap_or_else(|| "Standard (Default)".to_owned());

    let mut library = world
        .remove_resource::<MaterialLibrary>()
        .unwrap_or_default();

    let mut assign_new: Option<String> = None;
    let mut changed_instance: Option<String> = None;
    
    egui::CollapsingHeader::new(
        RichText::new("🎨 Material Instance")
        .strong()
        .color(MonuPalette::ACCENT),
    )
        .default_open(true)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Инстанс:");

                egui::ComboBox::from_id_salt("details_mat_inst_combo")
                    .selected_text(&current_inst_name)
                    .show_ui(ui, |ui| {
                        let mut names: Vec<String> =
                            library.instances.keys().cloned().collect();
                        names.sort();

                        for name in names {
                            if ui
                                .selectable_label(current_inst_name == name, &name)
                                .clicked()
                            {
                                assign_new = Some(name);
                            }
                        }
                    });
            });

            let active_name = assign_new
                .clone()
                .unwrap_or_else(|| current_inst_name.clone());

            let Some(instance) = library.instances.get_mut(&active_name) else {
                ui.weak("Назначьте Material Instance.");
                return;
            };

            ui.label(
                RichText::new(format!(
                    "Master Material: {}",
                    instance.parent_graph
                ))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );

            ui.separator();

            let Some(graph) = library.graphs.get(&instance.parent_graph).cloned()
                else {
                    ui.colored_label(
                        egui::Color32::RED,
                        "Родительский Material Graph не найден.",
                    );
                    return;
                };

            let mut changed = draw_parameter_overrides(ui, instance, &graph);

            ui.separator();
            ui.strong("Texture Overrides");
            ui.label(
                RichText::new("Переопределения текстур родительских слоёв")
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );

            for layer in &graph.layer_stack.layers {
                ui.push_id(("material_layer_override", layer.id), |ui| {
                    ui.collapsing(&layer.name, |ui| {
                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("base_color"),
                            "Base Color",
                            [1.0, 1.0, 1.0],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("normal"),
                            "Normal",
                            [0.5, 0.5, 1.0],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("roughness"),
                            "Roughness",
                            [0.5, 0.5, 0.5],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("ao"),
                            "Ambient Occlusion",
                            [1.0, 1.0, 1.0],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("metallic"),
                            "Metallic",
                            [0.0, 0.0, 0.0],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("emissive"),
                            "Emissive",
                            [0.0, 0.0, 0.0],
                        );

                        changed |= draw_texture_override(
                            ui,
                            &mut instance.texture_overrides,
                            layer.texture_parameter_key("height"),
                            "Height",
                            [0.5, 0.5, 0.5],
                        );
                    });
                });
            }

            if changed {
                changed_instance = Some(active_name);
            }
        });

    if let Some(name) = changed_instance {
        if !library.dirty_instances.contains(&name) {
            library.dirty_instances.push(name);
        }
    }

    world.insert_resource(library);

    if let Some(new_name) = assign_new {
        for &entity in selected_entities {
            if let Ok(mut entity_mut) = world.get_entity_mut(entity) {
                entity_mut.insert(AssignedMaterial {
                    instance_name: new_name.clone(),
                });
            }
        }
    }
}

fn draw_parameter_overrides(
    ui: &mut egui::Ui,
    instance: &mut MaterialInstanceAsset,
    graph: &crate::engine::materials::MaterialGraphAsset,
) -> bool {
    let mut changed = false;

    ui.strong("Parameters");

    for node in &graph.nodes {
        match &node.kind {
            MaterialNodeKind::ScalarParam {
                name,
                default,
                min,
                max,
            } => {
                let value = instance
                    .scalar_overrides
                    .entry(name.clone())
                    .or_insert(*default);

                ui.horizontal(|ui| {
                    ui.label(format!("{name}:"));

                    if ui
                        .add(egui::Slider::new(value, *min..=*max))
                        .changed()
                    {
                        changed = true;
                    }
                });
            }

            MaterialNodeKind::VectorParam { name, default } => {
                let value = instance
                    .vector_overrides
                    .entry(name.clone())
                    .or_insert(*default);

                ui.horizontal(|ui| {
                    ui.label(format!("{name}:"));

                    if ui.color_edit_button_rgb(value).changed() {
                        changed = true;
                    }
                });
            }
            MaterialNodeKind::TextureSlotParam { name } => {
                if let Some(key) = node.kind.parameter_key() {
                    changed |= draw_texture_override(
                        ui,
                        &mut instance.texture_overrides,
                        key,
                        name,
                        [1.0, 1.0, 1.0],
                    );
                }
            }
            _ => {}
        }
    }

    changed
}

fn draw_texture_override(
    ui: &mut egui::Ui,
    overrides: &mut HashMap<String, LayerTextureSlot>,
    key: String,
    label: &str,
    default_tint: [f32; 3],
) -> bool {
    let mut slot = overrides.get(&key).cloned().unwrap_or_else(|| {
        LayerTextureSlot {
            label: label.to_owned(),
            path: None,
            fallback_tint: default_tint,
        }
    });

    let mut changed = false;
    let mut reset = false;

    ui.horizontal(|ui| {
        ui.label(label);

        if ui
            .color_edit_button_rgb(&mut slot.fallback_tint)
            .changed()
        {
            changed = true;
        }

        let file_name = slot
            .path
            .as_ref()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Выбрать текстуру");

        if ui
            .small_button(file_name)
            .on_hover_text("Выбрать текстуру")
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Images", &["png", "jpg", "jpeg", "tga"])
                .pick_file()
            {
                slot.path = Some(path);
                changed = true;
            }
        }

        if overrides.contains_key(&key)
            && ui
            .small_button("Сброс")
            .on_hover_text("Удалить переопределение")
            .clicked()
        {
            reset = true;
        }
    });

    if reset {
        overrides.remove(&key);
        return true;
    }

    if changed {
        overrides.insert(key, slot);
    }

    changed
}
