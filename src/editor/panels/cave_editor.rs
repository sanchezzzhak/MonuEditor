use crate::editor::theme::MonuPalette;
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, RichText};
use crate::engine::generators::{CaveBrushMode, CaveCommand, CaveSculptTool};
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::settings::LevelSettings;
use crate::engine::CellCoord;

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    cave_tool: &mut CaveSculptTool,
    cave_cmds: &mut Vec<CaveCommand>,
    settings: &LevelSettings,
    cam_tf: Transform,
    cam_cell: CellCoord,
) {
    ui.heading("🦇 Cave Sculptor (Пещеры)");
    ui.separator();

    let is_active = interaction.active_tool == ActiveViewportTool::CaveSculpt;
    let toggle_label = if is_active {
        RichText::new("● Режим лепки пещеры АКТИВЕН").strong().color(Color32::WHITE)
    } else {
        RichText::new("▶ Включить лепку пещеры в Viewport").color(MonuPalette::TEXT_PRIMARY)
    };

    if ui
        .add(
            egui::Button::new(toggle_label)
            .fill(if is_active {
                MonuPalette::ACCENT_FILL
            } else {
                MonuPalette::BG_WIDGET
            })
            .min_size(egui::vec2(ui.available_width(), 28.0)),
        )
        .clicked()
    {
        interaction.active_tool = if is_active {
            ActiveViewportTool::SelectAndTransform
        } else {
            ActiveViewportTool::CaveSculpt
        };
    }

    ui.add_space(6.0);

    // Создание нового воксельного объёма пещеры (в 3D-курсоре или перед камерой)
    let spawn_hint = if interaction.cursor_3d.is_some() {
        "Создаст воксельный объём пещеры 72×48×72м ровно в точке 3D-курсора"
    } else {
        "Создаст воксельный объём пещеры 72×48×72м перед камерой (или поставьте 3D-курсор через Shift+ПКМ)"
    };

    if ui
        .button("➕ Создать объём пещеры")
        .on_hover_text(spawn_hint)
        .clicked()
    {
        let world_pos = interaction.resolve_spawn_pos(settings, cam_tf, cam_cell, 20.0);
        cave_cmds.push(CaveCommand::SpawnNewCave {
            world_pos,
            dims: UVec3::new(48, 32, 48),
            voxel_size: 1.5,
            initial_radius: 7.5,
        });
        interaction.active_tool = ActiveViewportTool::CaveSculpt;
    }

    if ui.button("💾 Экспорт пещеры (.obj)...").clicked() {
        if let Some(path) = rfd::FileDialog::new()
            .set_file_name("cave_level.obj")
            .add_filter("Wavefront OBJ", &["obj"])
            .save_file()
        {
            cave_cmds.push(CaveCommand::ExportActiveCaveObj { path });
        }
    }

    ui.add_space(8.0);
    ui.separator();

    ui.add_enabled_ui(is_active, |ui| {
        ui.label("Инструмент лепки (MagicaVoxel):");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::InflateSphere, "🎈 Надуть грот");
            ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::CarveTunnel, "🖌 Тоннель");
            ui.selectable_value(&mut cave_tool.mode, CaveBrushMode::AddRock, "🧱 Порода");
        });

        ui.add_space(4.0);
        ui.add(egui::Slider::new(&mut cave_tool.brush_radius, 1.5..=20.0).text("Радиус кисти (м)"));
        ui.add(egui::Slider::new(&mut cave_tool.wall_roughness, 0.0..=0.8).text("Неровность стен"));
        ui.add(egui::Slider::new(&mut cave_tool.carve_depth, 5.0..=50.0).text("Дистанция луча (м)"));

        ui.add_space(4.0);
        match cave_tool.mode {
            CaveBrushMode::InflateSphere => {
                ui.weak("Зажмите ЛКМ внутри объёма пещеры и тяните мышь вправо, чтобы «надуть» зал.");
            }
            CaveBrushMode::CarveTunnel => {
                ui.weak("Зажмите ЛКМ и ведите курсором, чтобы пробить неровный проход.");
            }
            CaveBrushMode::AddRock => {
                ui.weak("Зажмите ЛКМ, чтобы нарастить каменные уступы или сталактиты.");
            }
        }
    });
}
