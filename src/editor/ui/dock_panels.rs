
use bevy_egui::egui;

use super::theme::MonuPalette;

use crate::editor::selection::{EditorSelection, GizmoMode};
use crate::editor::viewport::{
    ActiveViewportTool,
    ViewportArea,
    ViewportInteraction,
};

pub(super) fn draw_viewport(
    ui: &mut egui::Ui,
    selection: &mut EditorSelection,
    interaction: &mut ViewportInteraction,
    viewport_area: &mut ViewportArea,
) {
    let rect = ui.max_rect();

    viewport_area.rect = Some([
        rect.left(),
        rect.top(),
        rect.right(),
        rect.bottom(),
    ]);

    egui::Area::new(egui::Id::new("monu_viewport_tools"))
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(rect.right_top() + egui::vec2(-12.0, 12.0))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            // Эффект стекла: полупрозрачный тёмный фон + тонкий светлый блик на рамке
            let glass_fill = egui::Color32::from_rgba_unmultiplied(18, 20, 24, 175);
            let glass_border = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 38);

            egui::Frame::new()
                .fill(glass_fill)
                .stroke(egui::Stroke::new(1.0, glass_border))
                .inner_margin(egui::Margin::same(5))
                .corner_radius(egui::CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        viewport_tool(
                            ui,
                            "Select",
                            selection.gizmo_mode == GizmoMode::Select,
                            || {
                                selection.gizmo_mode = GizmoMode::Select;
                                interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                            },
                        );

                        viewport_tool(
                            ui,
                            "Move",
                            selection.gizmo_mode == GizmoMode::Translate,
                            || {
                                selection.gizmo_mode = GizmoMode::Translate;
                                interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                           },
                        );

                        viewport_tool(
                            ui,
                            "Rotate",
                            selection.gizmo_mode == GizmoMode::Rotate,
                            || {
                                selection.gizmo_mode = GizmoMode::Rotate;
                                interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                            },
                        );

                        viewport_tool(
                            ui,
                            "Scale",
                            selection.gizmo_mode == GizmoMode::Scale,
                            || {
                                selection.gizmo_mode = GizmoMode::Scale;
                                interaction.active_tool = ActiveViewportTool::SelectAndTransform;
                            },
                        );
                    });
                });
        });
    
}


fn viewport_tool(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    on_click: impl FnOnce(),
) {
    let text_color = if active {
        egui::Color32::WHITE
    } else {
        MonuPalette::TEXT
    };

    let mut button = egui::Button::new(
        egui::RichText::new(label).color(text_color),
    )
        .corner_radius(egui::CornerRadius::same(4));

    if active {
        button = button
            .fill(MonuPalette::ACCENT_FILL)
            .stroke(egui::Stroke::new(1.0, MonuPalette::ACCENT));
    }

    if ui.add(button).clicked() {
        on_click();
    }
}

