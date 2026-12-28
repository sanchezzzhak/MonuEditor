use super::details_material;
use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy::reflect::{ReflectMut, TypeRegistry};
use bevy_egui::egui::{self, RichText};
use crate::engine::commands::EditorCommand;
use crate::engine::history::EditorHistory;
use crate::engine::selection::EditorSelection;
use crate::engine::CellCoord;

pub fn draw_reflect_inspector(
    ui: &mut egui::Ui,
    world: &mut World,
    material_lib: &mut crate::engine::materials::MaterialLibrary,
    selection: &mut EditorSelection,
) {
    let Some(entity) = selection.primary else {
        ui.weak("Выберите объект в World Outliner или кликните во Viewport");
        return;
    };

    if world.get_entity(entity).is_err() {
        selection.clear();
        return;
    }

    let name = world
        .get::<Name>(entity)
        .map(|n| n.as_str().to_string())
        .unwrap_or_else(|| format!("Entity {:?}", entity));

    let extra_count = selection.entities.len().saturating_sub(1);
    let header_title = if extra_count > 0 {
        format!("{name} (+{extra_count} selected)")
    } else {
        name
    };

    ui.horizontal(|ui| {
        ui.heading(&header_title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let del_label = if extra_count > 0 {
                format!("🗑 Delete ({})", selection.entities.len())
            } else {
                "🗑 Delete".to_string()
            };
            if ui.button(del_label).clicked() {
                for &ent in &selection.entities {
                    world.write_message(EditorCommand::DeleteRecursive(ent));
                }
                selection.clear();
            }
        });
    });
    ui.separator();

    if selection.primary.is_none() {
        return;
    }

    // Снимаем текущее состояние Transform/CellCoord для транзакции Undo/Redo
    let before_tf = capture_entity_transform(world, entity);
    if let Some(snap) = before_tf {
        world
            .resource_mut::<EditorHistory>()
            .begin_transforms("Inspector Transform", vec![snap]);
    }

    let type_registry = world.resource::<AppTypeRegistry>().clone();
    let registry = type_registry.read();

    let component_ids: Vec<_> = world
        .entity(entity)
        .archetype()
        .components()
        .iter()
        .copied()
        .collect();

    egui::ScrollArea::vertical().show(ui, |ui| {
        // Секция выбора и точечной настройки Material Instance
        details_material::draw_material_instance_section(
            ui,
            world,
            material_lib,
            &selection.entities,
        );

        for comp_id in component_ids {
            let Some(comp_info) = world.components().get_info(comp_id) else {
                continue;
            };
            if !comp_info.mutable() {
                continue;
            }
            let Some(type_id) = comp_info.type_id() else {
                continue;
            };
            let Some(registration) = registry.get(type_id) else {
                continue;
            };
            let Some(reflect_component) = registration.data::<ReflectComponent>() else {
                continue;
            };

            let short_name = registration.type_info().type_path_table().short_path();
            if matches!(
                short_name,
                "Name"
                | "GlobalTransform"
                | "ComputedVisibility"
                | "InheritedVisibility"
                | "ViewVisibility"
                | "Visibility"
                | "VisibilityClass"
                | "Mesh3d"
                | "TransformTreeChanged"
            ) {
                continue;
            }

            egui::CollapsingHeader::new(
                RichText::new(format!("⚙ {short_name}"))
                .strong()
                .color(MonuPalette::ACCENT),
            )
                .default_open(true)
                .show(ui, |ui| {
                    let mut entity_mut = world.entity_mut(entity);
                    if let Some(mut reflected) = reflect_component.reflect_mut(&mut entity_mut) {
                        draw_reflected_value(ui, reflected.as_partial_reflect_mut(), &registry, 0);
                    }
                });
        }
    });

    // Фиксируем транзакцию, когда пользователь отпустил DragValue или закончил ввод
    let is_editing = ui.ctx().dragged_id().is_some() || ui.ctx().memory(|m| m.focused().is_some());
    if !is_editing {
        if let Some(after_snap) = capture_entity_transform(world, entity) {
            world
                .resource_mut::<EditorHistory>()
                .commit_transforms(vec![after_snap]);
        }
    }
}

fn capture_entity_transform(world: &World, entity: Entity) -> Option<(Entity, CellCoord, Transform)> {
    let tf = *world.get::<Transform>(entity)?;
    let cell = world.get::<CellCoord>(entity).copied().unwrap_or_default();
    Some((entity, cell, tf))
}

fn draw_reflected_value(
    ui: &mut egui::Ui,
    val: &mut dyn PartialReflect,
    registry: &TypeRegistry,
    depth: usize,
) {
    if depth > 4 {
        ui.weak("...");
        return;
    }

    if let Some(v) = val.try_downcast_mut::<Vec3>() {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut v.x).speed(0.1).prefix("X: "));
            ui.add(egui::DragValue::new(&mut v.y).speed(0.1).prefix("Y: "));
            ui.add(egui::DragValue::new(&mut v.z).speed(0.1).prefix("Z: "));
        });
        return;
    }
    if let Some(v) = val.try_downcast_mut::<Vec2>() {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut v.x).speed(0.1).prefix("X: "));
            ui.add(egui::DragValue::new(&mut v.y).speed(0.1).prefix("Y: "));
        });
        return;
    }
    if let Some(v) = val.try_downcast_mut::<Quat>() {
        let (mut y, mut p, mut r) = v.to_euler(EulerRot::YXZ);
        y = y.to_degrees();
        p = p.to_degrees();
        r = r.to_degrees();
        let changed = ui
            .horizontal(|ui| {
                let cx = ui.add(egui::DragValue::new(&mut p).speed(0.5).prefix("P: ").suffix("°")).changed();
                let cy = ui.add(egui::DragValue::new(&mut y).speed(0.5).prefix("Y: ").suffix("°")).changed();
                let cr = ui.add(egui::DragValue::new(&mut r).speed(0.5).prefix("R: ").suffix("°")).changed();
                cx || cy || cr
            })
            .inner;
        if changed {
            *v = Quat::from_euler(EulerRot::YXZ, y.to_radians(), p.to_radians(), r.to_radians());
        }
        return;
    }

    if let Some(v) = val.try_downcast_mut::<f32>() {
        ui.add(egui::DragValue::new(v).speed(0.1));
        return;
    }
    if let Some(v) = val.try_downcast_mut::<i32>() {
        ui.add(egui::DragValue::new(v).speed(1.0));
        return;
    }
    if let Some(v) = val.try_downcast_mut::<u32>() {
        ui.add(egui::DragValue::new(v).speed(1.0));
        return;
    }
    if let Some(v) = val.try_downcast_mut::<usize>() {
        ui.add(egui::DragValue::new(v).speed(1.0));
        return;
    }
    if let Some(v) = val.try_downcast_mut::<bool>() {
        ui.checkbox(v, "");
        return;
    }
    if let Some(v) = val.try_downcast_mut::<String>() {
        ui.text_edit_singleline(v);
        return;
    }

    match val.reflect_mut() {
        ReflectMut::Struct(s) => {
            for i in 0..s.field_len() {
                let field_name = s.name_at(i).unwrap_or("field").to_string();
                let field = s.field_at_mut(i).unwrap();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{field_name}:")).color(MonuPalette::TEXT_MUTED));
                    draw_reflected_value(ui, field, registry, depth + 1);
                });
            }
        }
        ReflectMut::TupleStruct(ts) => {
            for i in 0..ts.field_len() {
                let field = ts.field_mut(i).unwrap();
                draw_reflected_value(ui, field, registry, depth + 1);
            }
        }
        ReflectMut::List(list) => {
            ui.weak(format!("[List: {} items]", list.len()));
        }
        _ => {
            ui.weak("(нередактируемое поле)");
        }
    }
}
