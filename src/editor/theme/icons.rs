use super::MonuPalette;
use bevy_egui::egui::{self, Image, ImageSource};
use egui::Color32;

pub struct EditorIcons;

impl EditorIcons {
    pub const SIZE_SM: f32 = 14.0;
    pub const SIZE_NORM: f32 = 16.0;

    pub const SAVE: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/device-floppy.svg");
    pub const UNDO: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/arrow-back-up.svg");
    pub const REDO: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/arrow-forward-up.svg");
    pub const PLUS: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/plus.svg");
    pub const GRID: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/grid-dots.svg");
    pub const TERRAIN: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/mountain.svg");
    pub const BLUEPRINT: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/topology-star-3.svg");
    pub const MATERIALS: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/palette.svg");
    pub const ANIMATION: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/movie.svg");
    pub const VFX: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/sparkles.svg");
    pub const PLUGINS: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/puzzle.svg");
    pub const FOLDER: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/folder-open.svg");
    pub const SETTINGS: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/settings.svg");
    pub const SEARCH: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/search.svg");
    pub const TRASH: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/trash.svg");
    pub const EYE: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/eye.svg");
    pub const EYE_OFF: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/eye-off.svg");
    pub const SELECT: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/pointer.svg");
    pub const MOVE: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/arrows-move.svg");
    pub const ROTATE: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/rotate-clockwise.svg");
    pub const SCALE: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/arrows-maximize.svg");
    pub const CAMERA: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/camera.svg");
    pub const COMPASS: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/compass.svg");
    pub const BOX: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/box.svg");
    pub const MAP_PIN: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/map-pin.svg");

    pub const MONU_LOGO: ImageSource<'static> =
        egui::include_image!("../../../assets/icons/monu-logo.svg");


}

pub fn svg_icon(source: ImageSource<'static>, size_px: f32, active: bool) -> Image<'static> {
    let tint = if active {
        Color32::WHITE
    } else {
        MonuPalette::TEXT_PRIMARY
    };

    Image::new(source)
    .fit_to_exact_size(egui::vec2(size_px, size_px))
    .tint(tint)
}

pub fn svg_icon_muted(source: ImageSource<'static>, size_px: f32) -> Image<'static> {
    Image::new(source)
    .fit_to_exact_size(egui::vec2(size_px, size_px))
    .tint(MonuPalette::TEXT_MUTED)
}
