use bevy_egui::egui;

use super::theme::MonuPalette;

pub(super) struct BrowserFolder<'a> {
    pub name: &'a str,
}

pub(super) fn draw_folders(
    ui: &mut egui::Ui,
    folders: &[BrowserFolder<'_>],
) {
    ui.horizontal_wrapped(|ui| {
        for folder in folders {
            ui.group(|ui| {
                ui.set_min_size(egui::vec2(100.0, 65.0));

                ui.vertical_centered(|ui| {
                    ui.label("📁");
                    ui.label(folder.name);
                });
            });
        }
    });

    let _ = MonuPalette::MUTED;
}
