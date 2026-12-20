use bevy::prelude::*;
use bevy_egui::egui;
use crate::engine::terrain::{
    ActiveTerrain,
    TerrainId,
    TerrainManagerCommand,
    TerrainRoot,
    TerrainSettings,
};

pub fn draw_exclusive(ui: &mut egui::Ui, world: &mut World) {
    let active_id = world.resource::<ActiveTerrain>().id;

    let terrains: Vec<(TerrainId, String)> = {
        let mut query = world.query::<&TerrainRoot>();
        query
        .iter(world)
        .map(|root| (root.id, root.name.clone()))
        .collect()
    };

    let active_settings = active_id.and_then(|id| {
        let mut query = world.query::<(&TerrainRoot, &TerrainSettings)>();

        query
        .iter(world)
        .find(|(root, _)| root.id == id)
        .map(|(_, settings)| settings.clone())
    });

    ui.heading("Terrain Manager");
    ui.label(format!("Количество Terrain: {}", terrains.len()));
    ui.separator();

    if ui.button("＋ Создать Terrain").clicked() {
        let next_id = terrains
            .iter()
            .map(|(id, _)| id.0)
            .max()
            .unwrap_or(0)
            .saturating_add(1);

        world.write_message(TerrainManagerCommand::Create {
            name: format!("Terrain_{:03}", next_id),
        });
    }

    ui.add_space(8.0);

    if terrains.is_empty() {
        ui.weak("В уровне пока нет Terrain.");
        return;
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        for (id, name) in &terrains {
            let is_active = active_id == Some(*id);

            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    let label = if is_active {
                        format!("● {}", name)
                    } else {
                        format!("○ {}", name)
                    };

                    if ui.selectable_label(is_active, label).clicked() {
                        world.write_message(TerrainManagerCommand::Select { id: *id });
                    }
                });

                ui.weak(format!("ID: {:016x}", id.0));

                let edit_id = ui.make_persistent_id(("terrain_rename", id.0));
                let mut edit_name = ui
                    .ctx()
                    .data_mut(|data| data.get_temp::<String>(edit_id))
                    .unwrap_or_else(|| name.clone());

                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut edit_name)
                        .desired_width(ui.available_width() - 72.0),
                    );

                    if ui.small_button("Сохранить").clicked() {
                        world.write_message(TerrainManagerCommand::Rename {
                            id: *id,
                            name: edit_name.trim().to_string(),
                        });
                    }
                });

                ui.ctx().data_mut(|data| {
                    data.insert_temp(edit_id, edit_name);
                });

                if is_active {
                    ui.label("Активный ландшафт — инструменты редактируют его.");
                }

                let delete_id = ui.make_persistent_id(("terrain_delete_confirm", id.0));
                let mut confirm_delete = ui
                    .ctx()
                    .data_mut(|data| data.get_temp::<bool>(delete_id))
                    .unwrap_or(false);

                if !confirm_delete {
                    if ui.small_button("Удалить Terrain").clicked() {
                        confirm_delete = true;
                    }
                } else {
                    ui.colored_label(
                        egui::Color32::LIGHT_RED,
                        "Удалить Terrain и все его чанки?",
                    );

                    ui.horizontal(|ui| {
                        if ui.button("Да, удалить").clicked() {
                            world.write_message(TerrainManagerCommand::Delete { id: *id });
                            confirm_delete = false;
                        }

                        if ui.button("Отмена").clicked() {
                            confirm_delete = false;
                        }
                    });
                }

                ui.ctx().data_mut(|data| {
                    data.insert_temp(delete_id, confirm_delete);
                });
            });

            ui.add_space(6.0);
        }
    });

    if let (Some(id), Some(current_settings)) = (active_id, active_settings) {
        ui.separator();
        ui.heading("Настройки активного Terrain");

        let edit_id = ui.make_persistent_id(("terrain_settings", id.0));

        let mut edited = ui
            .ctx()
            .data_mut(|data| data.get_temp::<TerrainSettings>(edit_id))
            .unwrap_or(current_settings);

        ui.horizontal(|ui| {
            ui.label("Разрешение чанка:");
            ui.add(egui::DragValue::new(&mut edited.chunk_resolution));
        });

        ui.horizontal(|ui| {
            ui.label("Максимальная высота:");
            ui.add(egui::DragValue::new(&mut edited.max_height).speed(1.0));
        });

        ui.horizontal(|ui| {
            ui.label("Seed генерации:");
            ui.add(egui::DragValue::new(&mut edited.generation_seed));
        });

        ui.horizontal(|ui| {
            ui.label("Амплитуда генерации:");
            ui.add(egui::DragValue::new(&mut edited.generation_amplitude).speed(1.0));
        });

        edited.chunk_resolution = edited.chunk_resolution.clamp(2, 1025);
        edited.max_height = edited.max_height.max(1.0);
        edited.generation_amplitude = edited.generation_amplitude.max(0.0);

        if ui.button("Сохранить настройки").clicked() {
            world.write_message(TerrainManagerCommand::UpdateSettings {
                id,
                settings: edited.clone(),
            });
        }

        ui.ctx().data_mut(|data| {
            data.insert_temp(edit_id, edited);
        });
    }
}
