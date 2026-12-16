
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
        .fixed_pos(rect.left_top() + egui::vec2(12.0, 12.0))
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(MonuPalette::BG_PANEL)
                .stroke(egui::Stroke::new(1.0, MonuPalette::BORDER))
                .inner_margin(egui::Margin::same(5))
                .corner_radius(egui::CornerRadius::same(5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        viewport_tool(
                            ui,
                            "Select",
                            selection.gizmo_mode == GizmoMode::Select,
                            || selection.gizmo_mode = GizmoMode::Select,
                        );

                        viewport_tool(
                            ui,
                            "Move",
                            selection.gizmo_mode == GizmoMode::Translate,
                            || selection.gizmo_mode = GizmoMode::Translate,
                        );

                        viewport_tool(
                            ui,
                            "Rotate",
                            selection.gizmo_mode == GizmoMode::Rotate,
                            || selection.gizmo_mode = GizmoMode::Rotate,
                        );

                        viewport_tool(
                            ui,
                            "Scale",
                            selection.gizmo_mode == GizmoMode::Scale,
                            || selection.gizmo_mode = GizmoMode::Scale,
                        );
                    });
                });
        });

    interaction.active_tool = ActiveViewportTool::SelectAndTransform;
}

fn viewport_tool(
    ui: &mut egui::Ui,
    label: &str,
    active: bool,
    on_click: impl FnOnce(),
) {
    if ui.selectable_label(active, label).clicked() {
        on_click();
    }
}
