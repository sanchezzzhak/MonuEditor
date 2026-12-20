use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, RichText};
use crate::engine::materials::{
    AssignedMaterial, LayerTextureSlot, MaterialLibrary, MaterialNodeKind,
};

/// Отрисовывает в Details назначение MaterialInstance и точечные переопределения параметров (как в UE5)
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
        .map(|a| a.instance_name.clone())
        .unwrap_or_else(|| "Standard (Default)".to_string());

    let mut lib = world
        .remove_resource::<MaterialLibrary>()
        .unwrap_or_default();
    let mut assign_new: Option<String> = None;

    egui::CollapsingHeader::new(
        RichText::new("🎨 Material Instance (Шейдер и слои)")
        .strong()
        .color(MonuPalette::ACCENT),
    )
        .default_open(true)
        .show(ui, |ui| {
            // 1. Выбор инстанса материала для выделенных объектов
            ui.horizontal(|ui| {
                ui.label("Инстанс:");
                egui::ComboBox::from_id_salt("details_mat_inst_combo")
                    .selected_text(&current_inst_name)
                    .show_ui(ui, |ui| {
                        let mut names: Vec<String> = lib.instances.keys().cloned().collect();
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

            let active_inst_name = assign_new.clone().unwrap_or(current_inst_name);
            let Some(inst) = lib.instances.get_mut(&active_inst_name) else {
                ui.weak("Назначьте Material Instance (например MI_OpenWorldLandscape)");
                return;
            };

            ui.label(
                RichText::new(format!("Граф шейдера: {}", inst.parent_graph))
                .small()
                .color(MonuPalette::TEXT_MUTED),
            );
            ui.separator();

            let mut inst_changed = false;

            // 2. Точечная настройка всех ScalarParam / VectorParam из родительского графа
            if let Some(graph) = lib.graphs.get(&inst.parent_graph).cloned() {
                for node in &graph.nodes {
                    match &node.kind {
                        MaterialNodeKind::ScalarParam { name, default, min, max } => {
                            let val = inst.scalar_overrides.entry(name.clone()).or_insert(*default);
                            ui.horizontal(|ui| {
                                ui.label(format!("{name}:"));
                                if ui.add(egui::Slider::new(val, *min..=*max)).changed() {
                                    inst_changed = true;
                                }
                            });
                        }
                        MaterialNodeKind::VectorParam { name, default } => {
                            let col = inst.vector_overrides.entry(name.clone()).or_insert(*default);
                            ui.horizontal(|ui| {
                                ui.label(format!("{name}:"));
                                if ui.color_edit_button_rgb(col).changed() {
                                    inst_changed = true;
                                }
                            });
                        }
                        _ => {}
                    }
                }
            }

            // 3. Динамический список текстурных слоёв 0..N
            ui.separator();
            ui.horizontal(|ui| {
                ui.strong(format!("Текстурные слои ({}):", inst.textures.len()));
                if ui.small_button("➕ Слой").clicked() && inst.textures.len() < 32 {
                    let idx = inst.textures.len();
                    inst.textures.push(LayerTextureSlot {
                        label: format!("Layer_{idx}"),
                        path: None,
                        fallback_tint: [0.6, 0.6, 0.6],
                    });
                    inst_changed = true;
                }
            });

            let mut remove_idx: Option<usize> = None;
            for (idx, slot) in inst.textures.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.weak(format!("#{idx}"));
                    if ui.add(egui::TextEdit::singleline(&mut slot.label).desired_width(80.0)).changed() {
                        inst_changed = true;
                    }
                    if ui.color_edit_button_rgb(&mut slot.fallback_tint).changed() {
                        inst_changed = true;
                    }
                    let file_btn = slot
                        .path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .and_then(|n| n.to_str())
                        .unwrap_or("📁 .png");
                    if ui.small_button(file_btn).on_hover_text("Выбрать текстуру слоя").clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            slot.path = Some(p);
                            slot.fallback_tint = [1.0, 1.0, 1.0];
                            inst_changed = true;
                        }
                    }
                    if idx > 0 && ui.small_button("✖").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            }

            if let Some(r_idx) = remove_idx {
                inst.textures.remove(r_idx);
                inst_changed = true;
            }

            if inst_changed && !lib.dirty_instances.contains(&active_inst_name) {
                lib.dirty_instances.push(active_inst_name);
            }
        });

    world.insert_resource(lib);

    // Применяем выбранный инстанс ко всем выделенным объектам
    if let Some(new_name) = assign_new {
        for &ent in selected_entities {
            if let Ok(mut ec) = world.get_entity_mut(ent) {
                ec.insert(AssignedMaterial {
                    instance_name: new_name.clone(),
                });
            }
        }
    }
}
