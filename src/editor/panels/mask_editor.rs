use crate::editor::theme::MonuPalette;
use bevy_egui::egui::{self, Color32, CornerRadius, RichText, Stroke};
use crate::engine::interaction::{ActiveViewportTool, ViewportInteraction};
use crate::engine::materials::MaterialLibrary;
use crate::engine::terrain::{TerrainCommand, TerrainPaintBrush};

pub fn draw_exclusive(
    ui: &mut egui::Ui,
    interaction: &mut ViewportInteraction,
    paint_brush: &mut TerrainPaintBrush,
    material_lib: &MaterialLibrary,
    active_material_name: &str,
    terrain_cmds: &mut Vec<TerrainCommand>,
) {
    let is_painting = interaction.active_tool == ActiveViewportTool::TerrainPaint;

    // 1. Верхняя панель управления кистью покраски
    ui.horizontal(|ui| {
        let btn_text = if is_painting {
            RichText::new("🖌 Кисть покраски: ВКЛ").color(Color32::WHITE).strong()
        } else {
            RichText::new("🖌 Включить кисть покраски").color(MonuPalette::TEXT_PRIMARY)
        };
        if ui.selectable_label(is_painting, btn_text).clicked() {
            interaction.active_tool = if is_painting {
                ActiveViewportTool::SelectAndTransform
            } else {
                ActiveViewportTool::TerrainPaint
            };
        }

        ui.separator();
        ui.label("Радиус:");
        ui.add(egui::DragValue::new(&mut paint_brush.radius).speed(0.5).range(1.0..=150.0).suffix(" м"));

        ui.label("Сила:");
        ui.add(egui::Slider::new(&mut paint_brush.strength, 0.05..=1.0).fixed_decimals(2));

        ui.label("Мягкость:");
        ui.add(egui::Slider::new(&mut paint_brush.falloff, 0.05..=1.0).fixed_decimals(2));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button("🧹 Сброс (Слой #0)")
                .on_hover_text("Заполнить весь ландшафт базовым слоем #0")
                .clicked()
            {
                terrain_cmds.push(TerrainCommand::ClearLayerWeights);
            }
            if ui
                .button("⚡ Auto-Paint (Высота/Уклон)")
                .on_hover_text("Автоматически распределить слои по рельефу")
                .clicked()
            {
                terrain_cmds.push(TerrainCommand::AutoPaintLayers);
            }
        });
    });
    ui.separator();
    
    let terrain_material = material_lib
        .instances
        .get(active_material_name)
        .and_then(|instance| {
            material_lib
            .graphs
            .get(&instance.parent_graph)
            .map(|graph| (instance, graph))
        });

    let layer_count = terrain_material
        .map(|(_, graph)| graph.layer_stack.layers.len().clamp(1, 32))
        .unwrap_or(4);

    if paint_brush.active_layer >= layer_count {
        paint_brush.active_layer = 0;
    }

    ui.horizontal_wrapped(|ui| {
        for idx in 0..layer_count {
            let layer_data = terrain_material.and_then(|(instance, graph)| {
                graph.layer_stack.layers.get(idx).map(|layer| {
                    let base_color = instance
                        .texture_overrides
                        .get(&layer.texture_parameter_key("base_color"))
                        .or(layer.textures.base_color.as_ref());

                    (
                        layer.name.as_str(),
                        base_color
                        .map(|slot| slot.fallback_tint)
                        .unwrap_or([0.45, 0.45, 0.48]),
                    )
                })
            });

            let (label, tint) = layer_data.unwrap_or_else(|| {
                let name = match idx {
                    0 => "Layer_0 (Base)",
                    1 => "Layer_1 (Rock)",
                    2 => "Layer_2 (Snow)",
                    _ => "Layer_3 (Sand)",
                };

                (name, [0.45, 0.45, 0.48])
            });

            let selected = paint_brush.active_layer == idx;
            let swatch = Color32::from_rgb(
                (tint[0] * 255.0) as u8,
                (tint[1] * 255.0) as u8,
                (tint[2] * 255.0) as u8,
            );

            let (rect, resp) = ui.allocate_exact_size(egui::vec2(145.0, 44.0), egui::Sense::click());
            let bg = if selected {
                MonuPalette::BG_WIDGET_HOVER
            } else {
                MonuPalette::BG_DARKEST
            };
            let border = if selected {
                MonuPalette::ACCENT
            } else {
                MonuPalette::BORDER
            };

            ui.painter().rect(
                rect,
                CornerRadius::same(5),
                bg,
                Stroke::new(if selected { 2.0 } else { 1.0 }, border),
                egui::StrokeKind::Inside,
            );

            let swatch_rect = egui::Rect::from_min_size(rect.min + egui::vec2(8.0, 8.0), egui::vec2(28.0, 28.0));
            ui.painter().rect_filled(swatch_rect, CornerRadius::same(4), swatch);

            let text_pos = rect.min + egui::vec2(44.0, 8.0);
            ui.painter().text(
                text_pos,
                egui::Align2::LEFT_TOP,
                format!("#{idx} {label}"),
                egui::FontId::proportional(12.0),
                MonuPalette::TEXT_PRIMARY,
            );
            ui.painter().text(
                text_pos + egui::vec2(0.0, 16.0),
                egui::Align2::LEFT_TOP,
                if selected { "Активный слой" } else { "Клик для выбора" },
                egui::FontId::proportional(10.0),
                if selected { MonuPalette::ACCENT } else { MonuPalette::TEXT_MUTED },
            );

            if resp.clicked() {
                paint_brush.active_layer = idx;
                interaction.active_tool = ActiveViewportTool::TerrainPaint;
            }
        }
    });
}
