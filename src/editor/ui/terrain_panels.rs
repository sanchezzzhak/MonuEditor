
use bevy_egui::egui;
use bevy::prelude::{MessageWriter, Query};
use std::path::Path;
use crate::editor::terrain_manager::TerrainManagerCommand;
use crate::engine::terrain::{TerrainRoot, TerrainSettings};
use crate::editor::sculpting::{ActiveTerrain, TerrainBrush, TerrainBrushMode};
use crate::editor::viewport::{ActiveViewportTool, ViewportInteraction};

pub(super) fn draw_terrain_tools(
    ui: &mut egui::Ui,
    brush: &mut TerrainBrush,
    interaction: &mut ViewportInteraction,
) {
    panel_heading(ui, "TERRAIN TOOLS");

    let active = interaction.active_tool == ActiveViewportTool::TerrainSculpt;

    if ui.selectable_label(active, "Sculpt mode").clicked() {
        interaction.active_tool = if active {
            ActiveViewportTool::SelectAndTransform
        } else {
            ActiveViewportTool::TerrainSculpt
        };
    }

    ui.checkbox(&mut brush.enabled, "Enable brush");

    ui.separator();
    ui.label("Brush mode");

    ui.horizontal_wrapped(|ui| {
        for (mode, label) in [
            (TerrainBrushMode::Raise, "Raise"),
            (TerrainBrushMode::Lower, "Lower"),
            (TerrainBrushMode::Smooth, "Smooth"),
            (TerrainBrushMode::Flatten, "Flatten"),
        ] {
            ui.selectable_value(&mut brush.mode, mode, label);
        }
    });

    ui.separator();

    ui.label(format!("Radius: {:.1}", brush.radius));
    ui.add(egui::Slider::new(&mut brush.radius, 1.0..=500.0));

    ui.label(format!("Strength: {:.1}", brush.strength));
    ui.add(egui::Slider::new(&mut brush.strength, 0.1..=100.0));

    ui.label(format!("Falloff: {:.2}", brush.falloff));
    ui.add(egui::Slider::new(&mut brush.falloff, 0.1..=5.0));

    if brush.mode == TerrainBrushMode::Flatten {
        ui.separator();
        ui.label(format!("Target height: {:.1}", brush.target_height));
        ui.add(egui::Slider::new(
            &mut brush.target_height,
            -1000.0..=1000.0,
        ));
    }

    ui.separator();
    ui.weak("Paint, holes and erosion are not connected yet.");
}


pub(super) fn draw_terrain_manager(
    ui: &mut egui::Ui,
    terrains: &Query<(&TerrainRoot, &TerrainSettings)>,
    active: &ActiveTerrain,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    panel_heading(ui, "TERRAIN MANAGER");

    draw_create_terrain_form(ui, commands);
    ui.separator();

    let terrains_list: Vec<_> = terrains
        .iter()
        .map(|(root, settings)| (root.clone(), settings.clone()))
        .collect();

    if terrains_list.is_empty() {
        ui.weak("No terrain created.");
        return;
    }

    for (root, settings) in &terrains_list {
        let is_active = active.is_active(root.id);
        draw_terrain_card(ui, root, settings, is_active, commands);
        ui.add_space(4.0);
    }

    if let Some((root, current_settings)) = terrains_list
        .iter()
        .find(|(root, _)| active.is_active(root.id))
    {
        ui.separator();
        ui.heading("ACTIVE TERRAIN SETTINGS");

        draw_chunk_creation_section(ui, root.id, commands);
        draw_heightmap_import_section(ui, root.id, current_settings, commands);
        draw_terrain_settings_editor(ui, root.id, current_settings, commands);
    }
}

fn draw_heightmap_import_section(
    ui: &mut egui::Ui,
    id: crate::engine::terrain::TerrainId,
    current_settings: &TerrainSettings,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    ui.separator();
    ui.heading("HEIGHTMAP IMPORT");

    let coord_id = ui.make_persistent_id(("terrain_chunk_coord", id.0));
    let coord = ui
        .ctx()
        .data(|data| data.get_temp::<[i32; 2]>(coord_id))
        .unwrap_or([0, 0]);

    let path_id = ui.make_persistent_id(("terrain_heightmap_path", id.0));
    let min_id = ui.make_persistent_id(("terrain_heightmap_min", id.0));
    let max_id = ui.make_persistent_id(("terrain_heightmap_max", id.0));

    let mut selected_path = ui
        .ctx()
        .data(|data| data.get_temp::<String>(path_id))
        .unwrap_or_default();

    let mut min_height = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(min_id))
        .unwrap_or(0.0);

    let mut max_height = ui
        .ctx()
        .data(|data| data.get_temp::<f32>(max_id))
        .unwrap_or(100.0);

    if ui.button("Select Heightmap (PNG / JPG)").clicked() {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Heightmap", &["png", "jpg", "jpeg"])
            .pick_file()
        {
            selected_path = path.to_string_lossy().into_owned();
        }
    }

    let file_name = Path::new(&selected_path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("No file selected");

    ui.label(file_name);

    ui.horizontal(|ui| {
        ui.label("Min height:");
        ui.add(egui::DragValue::new(&mut min_height).speed(1.0));

        ui.label("Max height:");
        ui.add(egui::DragValue::new(&mut max_height).speed(1.0));
    });

    ui.ctx().data_mut(|data| {
        data.insert_temp(path_id, selected_path.clone());
        data.insert_temp(min_id, min_height);
        data.insert_temp(max_id, max_height);
    });

    let can_import = !selected_path.is_empty()
        && min_height.is_finite()
        && max_height.is_finite()
        && min_height <= max_height
        && min_height >= -current_settings.max_height
        && max_height <= current_settings.max_height;

    if ui
        .add_enabled(can_import, egui::Button::new("Import to Selected Chunk"))
        .clicked()
    {
        commands.write(TerrainManagerCommand::ImportHeightmapToChunk {
            id,
            coord: egui_to_ivec2(coord),
            path: selected_path.into(),
            min_height,
            max_height,
        });
    }
}



fn draw_create_terrain_form(
    ui: &mut egui::Ui,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    let new_name_id = ui.make_persistent_id("terrain_manager_new_name");
    let mut new_name = ui
        .ctx()
        .data(|data| data.get_temp::<String>(new_name_id))
        .unwrap_or_default();

    ui.horizontal(|ui| {
        let input_response = ui.add(
            egui::TextEdit::singleline(&mut new_name)
            .hint_text("Terrain name")
            .desired_width(150.0),
        );

        let trimmed = new_name.trim();
        let can_create = !trimmed.is_empty();

        let enter_pressed = input_response.lost_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Enter));

        let create_clicked = ui
            .add_enabled(can_create, egui::Button::new("+ Create"))
            .clicked();

        if can_create && (create_clicked || enter_pressed) {
            commands.write(TerrainManagerCommand::Create {
                name: trimmed.to_owned(),
            });
            new_name.clear();
        }
    });

    ui.ctx().data_mut(|data| {
        data.insert_temp(new_name_id, new_name);
    });
}

fn draw_terrain_card(
    ui: &mut egui::Ui,
    root: &TerrainRoot,
    settings: &TerrainSettings,
    is_active: bool,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    let id = root.id;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(is_active, format!("{}##{}", root.name, id.0))
                .clicked()
                && !is_active
            {
                commands.write(TerrainManagerCommand::Select { id });
            }

            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),

                |ui| {
                    let mut visible = root.visible;

                    if ui.checkbox(&mut visible, "Visible").changed() {
                        commands.write(TerrainManagerCommand::SetVisibility {
                            id,
                            visible,
                        });
                    }
                },
            );
        });

        draw_terrain_rename_row(ui, root, commands);

        ui.separator();

        ui.label(format!("ID: {}", id.0));
        ui.label(format!("Chunk resolution: {}", settings.chunk_resolution));
        ui.label(format!("Max height: {:.1}", settings.max_height));
        ui.label(format!("Generation seed: {}", settings.generation_seed));
        ui.label(format!("Amplitude: {:.1}", settings.generation_amplitude));
        ui.label(format!("Global Y: {:.1}", settings.global_y));

        draw_terrain_delete_row(ui, id.0, root.id, commands);
    });
}

fn draw_terrain_rename_row(
    ui: &mut egui::Ui,
    root: &TerrainRoot,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    let rename_id = ui.make_persistent_id(("terrain_rename", root.id.0));

    let mut rename = ui
        .ctx()
        .data(|data| data.get_temp::<String>(rename_id))
        .unwrap_or_else(|| root.name.clone());

    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut rename).desired_width(150.0));

        let trimmed = rename.trim();
        let can_rename = !trimmed.is_empty() && trimmed != root.name;

        if ui
            .add_enabled(can_rename, egui::Button::new("Rename"))
            .clicked()
        {
            commands.write(TerrainManagerCommand::Rename {
                id: root.id,
                name: trimmed.to_owned(),
            });
        }
    });

    ui.ctx().data_mut(|data| {
        data.insert_temp(rename_id, rename);
    });
}

fn draw_terrain_delete_row(
    ui: &mut egui::Ui,
    raw_id: u64,
    id: crate::engine::terrain::TerrainId, // уточните тип TerrainId, если имя отличается
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    let delete_id = ui.make_persistent_id("terrain_delete_confirmation");
    let pending = ui
        .ctx()
        .data(|data| data.get_temp::<Option<u64>>(delete_id))
        .flatten();

    ui.horizontal(|ui| {
        if pending == Some(raw_id) {
            if ui.button("Confirm delete").clicked() {
                commands.write(TerrainManagerCommand::Delete { id });
                ui.ctx().data_mut(|data| {
                    data.insert_temp(delete_id, None::<u64>);
                });
            }

            if ui.button("Cancel").clicked() {
                ui.ctx().data_mut(|data| {
                    data.insert_temp(delete_id, None::<u64>);
                });
            }
        } else if ui.button("Delete").clicked() {
            ui.ctx().data_mut(|data| {
                data.insert_temp(delete_id, Some(raw_id));
            });
        }
    });
}

fn draw_chunk_creation_section(
    ui: &mut egui::Ui,
    id: crate::engine::terrain::TerrainId,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    ui.heading("LANDSCAPE CREATION");

    let coord_id = ui.make_persistent_id(("terrain_chunk_coord", id.0));

    let mut coord = ui
        .ctx()
        .data(|data| data.get_temp::<[i32; 2]>(coord_id))
        .unwrap_or([0, 0]);

    ui.horizontal(|ui| {
        ui.label("Chunk X:");
        ui.add(egui::DragValue::new(&mut coord[0]));

        ui.label("Chunk Z:");
        ui.add(egui::DragValue::new(&mut coord[1]));
    });

    ui.ctx().data_mut(|data| {
        data.insert_temp(coord_id, coord);
    });

    let center = egui_to_ivec2(coord);

    ui.horizontal_wrapped(|ui| {
        if ui.button("Create Flat Chunk").clicked() {
            commands.write(TerrainManagerCommand::CreateChunk {
                id,
                coord: center,
                generate_hills: false,
            });
        }

        if ui.button("Generate Hills").clicked() {
            commands.write(TerrainManagerCommand::CreateChunk {
                id,
                coord: center,
                generate_hills: true,
            });
        }
    });

    ui.horizontal_wrapped(|ui| {
        if ui.button("Create 3×3 Flat").clicked() {
            commands.write(TerrainManagerCommand::CreateGrid3x3 {
                id,
                center,
                generate_hills: false,
            });
        }

        if ui.button("Generate 3×3 Hills").clicked() {
            commands.write(TerrainManagerCommand::CreateGrid3x3 {
                id,
                center,
                generate_hills: true,
            });
        }
    });
}

fn draw_terrain_settings_editor(
    ui: &mut egui::Ui,
    id: crate::engine::terrain::TerrainId,
    current_settings: &TerrainSettings,
    commands: &mut MessageWriter<TerrainManagerCommand>,
) {
    let settings_id = ui.make_persistent_id(("terrain_settings", id.0));

    let mut edited = ui
        .ctx()
        .data(|data| data.get_temp::<TerrainSettings>(settings_id))
        .unwrap_or_else(|| current_settings.clone());

    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label("Chunk resolution:");
        changed |= ui
            .add(egui::DragValue::new(&mut edited.chunk_resolution).range(2..=1025))
            .changed();
    });

    ui.horizontal(|ui| {
        ui.label("Max height:");
        changed |= ui
            .add(
                egui::DragValue::new(&mut edited.max_height)
                .speed(1.0)
                .range(1.0..=10000.0),
            )
            .changed();
    });

    ui.horizontal(|ui| {
        ui.label("Generation seed:");
        changed |= ui
            .add(egui::DragValue::new(&mut edited.generation_seed))
            .changed();
    });

    ui.horizontal(|ui| {
        ui.label("Amplitude:");
        changed |= ui
            .add(
                egui::DragValue::new(&mut edited.generation_amplitude)
                .speed(1.0)
                .range(0.0..=10000.0),
            )
            .changed();
    });

    ui.separator();
    ui.label("LANDSCAPE HEIGHT");

    ui.horizontal(|ui| {
        ui.label("Global Y:");
        changed |= ui
            .add(
                egui::DragValue::new(&mut edited.global_y)
                .speed(0.5)
                .suffix(" m"),
            )
            .changed();
    });

    ui.ctx().data_mut(|data| {
        data.insert_temp(settings_id, edited.clone());
    });

    if changed {
        commands.write(TerrainManagerCommand::UpdateSettings {
            id,
            settings: edited,
        });
    }
}


pub(super) fn draw_cave_editor(ui: &mut egui::Ui) {
    panel_heading(ui, "CAVE SCULPTOR");
    ui.weak("Cave editing tools.");
}

pub(super) fn draw_mask_editor(ui: &mut egui::Ui) {
    panel_heading(ui, "MASK EDITOR");
    ui.horizontal_wrapped(|ui| {
        for layer in ["Grass", "Rock", "Snow", "Sand"] {
            let _ = ui.selectable_label(layer == "Rock", layer);
        }
    });
    ui.separator();
    ui.weak("Mask painting controls.");
}

pub(super) fn draw_heightmap_preview(ui: &mut egui::Ui) {
    panel_heading(ui, "HEIGHTMAP PREVIEW");
    ui.centered_and_justified(|ui| {
        ui.weak("No active heightmap.");
    });
}

pub(super) fn draw_navigation(ui: &mut egui::Ui) {
    panel_heading(ui, "NAVIGATION");
    ui.horizontal(|ui| {
        let _ = ui.selectable_label(true, "NavMesh");
        let _ = ui.selectable_label(false, "Links");
        let _ = ui.selectable_label(false, "Areas");
    });
    ui.weak("Navigation preview.");
}

fn panel_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        egui::RichText::new(title)
        .strong()
        .size(11.0)
        .color(egui::Color32::from_rgb(145, 153, 165)),
    );
    ui.separator();
}

fn egui_to_ivec2(coord: [i32; 2]) -> bevy::prelude::IVec2 {
    bevy::prelude::IVec2::new(coord[0], coord[1])
}
