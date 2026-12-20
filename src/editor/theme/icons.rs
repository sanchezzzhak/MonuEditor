use super::MonuPalette;
use bevy_egui::egui::{self, Image, ImageSource};

pub struct EditorIcons;

impl EditorIcons {
    pub const SIZE_NORM: f32 = 16.0;

    pub const SAVE: ImageSource<'static> =
        egui::include_image!("../../assets/icons/device-floppy.svg");
}

pub fn svg_icon(source: ImageSource<'static>, size_px: f32, active: bool) -> Image<'static> {
    let tint = if active {
        MonuPalette::ACCENT
    } else {
        MonuPalette::TEXT_PRIMARY
    };

    Image::new(source)
    .fit_to_exact_size(egui::vec2(size_px, size_px))
    .tint(tint)
}
