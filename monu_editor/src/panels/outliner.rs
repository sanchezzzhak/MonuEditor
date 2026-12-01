use bevy::prelude::*;
use bevy_egui::egui;

pub fn draw_exclusive(ui: &mut egui::Ui, selected: &mut Option<Entity>, objects: &[(Entity, String)]) {
    ui.heading("Scene Objects");
    ui.separator();
    egui::ScrollArea::vertical().show(ui, |ui| {
        for (entity, name) in objects {
            let is_selected = *selected == Some(*entity);
            if ui.selectable_label(is_selected, format!("📦 {name}")).clicked() {
                *selected = Some(*entity);
            }
        }
    });
}
