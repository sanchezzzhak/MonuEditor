use super::environment::draw_environment_sections;
use crate::editor::theme::MonuPalette;
use crate::engine::commands::EditorCommand;
use crate::engine::environment::{MonuEnvironmentRuntime, MonuEnvironmentSettings};
use crate::engine::settings::environment::{GraphicsPreset, MsaaQuality};
use crate::engine::settings::LevelSettings;
use bevy::math::DVec3;
use bevy_egui::egui::{self, RichText};

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    settings: &mut LevelSettings,
    env: &mut MonuEnvironmentSettings,
    runtime: &mut MonuEnvironmentRuntime,
    cam_world_pos: DVec3,
    cmds: &mut Vec<EditorCommand>,
) {
    ui.horizontal(|ui| {
        if ui.button("💾 Save").on_hover_text("Сохранить level_settings.json").clicked() {
            cmds.push(EditorCommand::SaveLevelSettings);
        }
        if ui.button("🔄 Reload").on_hover_text("Загрузить с диска").clicked() {
            cmds.push(EditorCommand::ReloadLevelSettings);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("↺ Defaults").on_hover_text("Сбросить по умолчанию").clicked() {
                *settings = LevelSettings::default();
                *env = MonuEnvironmentSettings::default();
            }
        });
    });
    ui.separator();

    egui::ScrollArea::vertical().show(ui, |ui| {
        section_header(ui, "🌍 Уровень и мир (BigSpace)", "ws_world", true, |ui| {
            prop_grid(ui, "grid_world", |ui| {
                prop_row(ui, "Название", |ui| {
                    ui.text_edit_singleline(&mut settings.level_name);
                });
                prop_row(ui, "Размер чанка", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut settings.space.cell_edge_length)
                        .speed(10.0)
                        .range(100.0..=8000.0)
                        .suffix(" м"),
                    );
                });
                prop_row(ui, "Порог смены Origin", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut settings.space.switching_threshold)
                        .speed(10.0)
                        .range(50.0..=2500.0)
                        .suffix(" м"),
                    );
                });
                prop_row(ui, "Радиус стриминга", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut settings.space.streaming_radius)
                        .range(1..=50)
                        .suffix(" чанков"),
                    );
                });
                prop_row(ui, "Сетка мира (X × Z)", |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut settings.space.world_grid_size[0]).range(1..=128));
                        ui.weak("×");
                        ui.add(egui::DragValue::new(&mut settings.space.world_grid_size[1]).range(1..=128));
                    });
                });
                prop_row(ui, "Площадь мира", |ui| {
                    ui.label(
                        RichText::new(format!("{:.1} км²", settings.space.total_area_km2()))
                        .strong()
                        .color(MonuPalette::ACCENT),
                    );
                });
                prop_row(ui, "Гравитация", |ui| {
                    ui.add(
                        egui::DragValue::new(&mut settings.env.gravity)
                        .speed(0.1)
                        .suffix(" м/с²"),
                    );
                });
            });
        });

        section_header(ui, "🖥 Рендер и постобработка", "ws_gfx", false, |ui| {
            prop_grid(ui, "grid_gfx", |ui| {
                prop_row(ui, "Пресет", |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("Low (iGPU)").clicked() {
                            settings.env.apply_preset(GraphicsPreset::Low);
                        }
                        if ui.button("Medium").clicked() {
                            settings.env.apply_preset(GraphicsPreset::Medium);
                        }
                        if ui.button("High").clicked() {
                            settings.env.apply_preset(GraphicsPreset::High);
                        }
                    });
                });
                prop_row(ui, "Сглаживание MSAA", |ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut settings.env.msaa, MsaaQuality::Off, "Off");
                        ui.selectable_value(&mut settings.env.msaa, MsaaQuality::Sample2, "2x");
                        ui.selectable_value(&mut settings.env.msaa, MsaaQuality::Sample4, "4x");
                    });
                });
                prop_row(ui, "Тени солнца/луны", |ui| {
                    ui.checkbox(&mut settings.env.shadows_enabled, "Включены");
                });
                prop_row(ui, "Контактные тени", |ui| {
                    ui.checkbox(&mut settings.env.ssao_enabled, "SSAO");
                });
                prop_row(ui, "Свечение (Bloom)", |ui| {
                    ui.add(egui::Slider::new(&mut settings.env.bloom_intensity, 0.0..=0.6).fixed_decimals(2));
                });
            });
        });

        draw_environment_sections(ui, env, runtime, cam_world_pos);
    });
}

fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    id_salt: &str,
    default_open: bool,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    egui::CollapsingHeader::new(RichText::new(title).strong().color(MonuPalette::TEXT_PRIMARY))
        .id_salt(id_salt)
        .default_open(default_open)
        .show(ui, |ui| {
            ui.add_space(2.0);
            add_body(ui);
            ui.add_space(4.0);
        });
    ui.add_space(2.0);
}

fn prop_grid(ui: &mut egui::Ui, id: &str, add_rows: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([12.0, 6.0])
        .min_col_width(115.0)
        .show(ui, add_rows);
}

fn prop_row(ui: &mut egui::Ui, label: &str, add_widget: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(label).color(MonuPalette::TEXT_MUTED));
    add_widget(ui);
    ui.end_row();
}
