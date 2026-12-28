pub mod icons;

use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use bevy_egui::EguiContexts;
use egui_dock::Style as DockStyle;
use bevy_egui::egui::hex_color;

#[derive(Resource)]
pub struct EditorDockStyle(pub DockStyle);

pub fn setup_editor_theme(mut commands: Commands, mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    install_unicode_fallback_font(ctx);
    egui_extras::install_image_loaders(ctx);
    apply_monu_theme_to_ctx(ctx);

    let dock_style = build_dock_style_from_ctx(ctx);
    commands.insert_resource(EditorDockStyle(dock_style));
}

pub struct MonuPalette;

impl MonuPalette {
    pub const BG_DARKEST: Color32 = hex_color!("#141923");
    pub const BG_PANEL: Color32 = hex_color!("#1c2331");
    pub const BG_PANEL_SOLID: Color32 = hex_color!("#1c2331");
    pub const BG_WIDGET: Color32 = hex_color!("#263042");
    pub const BG_WIDGET_HOVER: Color32 = hex_color!("#323f56");
    pub const BORDER: Color32 = hex_color!("#2d374b");
    pub const TEXT_PRIMARY: Color32 = hex_color!("#eef2f8");
    pub const TEXT_MUTED: Color32 = hex_color!("#9aa6bc");
    pub const ACCENT: Color32 = hex_color!("#3b82f6");
    pub const ACCENT_FILL: Color32 = hex_color!("#2563eb");

    pub fn glass_card() -> egui::Frame {
        egui::Frame::new()
        .fill(Self::BG_PANEL)
        .stroke(Stroke::new(1.0, Self::BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
    }

    pub fn compact_pill() -> egui::Frame {
        egui::Frame::new()
        .fill(Self::BG_PANEL)
        .stroke(Stroke::new(1.0, Self::BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 6))
    }
}

pub fn apply_monu_theme_to_ctx(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(10);
    style.spacing.slider_width = 130.0;
    style.animation_time = 0.0;

    let mut visuals = Visuals::dark();

    visuals.window_fill = MonuPalette::BG_PANEL_SOLID;
    visuals.panel_fill = MonuPalette::BG_PANEL_SOLID;
    visuals.faint_bg_color = MonuPalette::BG_DARKEST;
    visuals.extreme_bg_color = MonuPalette::BG_DARKEST;

    visuals.window_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    visuals.window_corner_radius = CornerRadius::ZERO;

    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MonuPalette::TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(4);
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = MonuPalette::BG_WIDGET;
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, MonuPalette::TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = MonuPalette::BG_WIDGET_HOVER;
    visuals.widgets.hovered.weak_bg_fill = MonuPalette::BG_WIDGET_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::NONE;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = MonuPalette::BG_WIDGET_HOVER;
    visuals.widgets.open.weak_bg_fill = MonuPalette::BG_WIDGET_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::NONE;
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = CornerRadius::same(4);
    visuals.widgets.open.expansion = 0.0;

    visuals.selection.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    style.visuals = visuals;
    ctx.set_global_style(style);
}



pub fn build_dock_style_from_ctx(ctx: &egui::Context) -> DockStyle {
    let mut dock_style = DockStyle::from_egui(ctx.global_style().as_ref());

    dock_style.dock_area_padding = Some(egui::Margin::ZERO);
    dock_style.main_surface_border_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    dock_style.main_surface_border_rounding = CornerRadius::ZERO;

    dock_style.tab_bar.bg_fill = MonuPalette::BG_DARKEST;
   // dock_style.tab_bar.bg_fill = MonuPalette::BG_PANEL_SOLID;
    dock_style.tab_bar.height = 26.0;
    dock_style.tab_bar.hline_color = MonuPalette::BORDER;
    dock_style.tab_bar.corner_radius = CornerRadius::ZERO;

    dock_style.tab.active.bg_fill = MonuPalette::BG_PANEL_SOLID;
    dock_style.tab.active.text_color = Color32::WHITE;
    dock_style.tab.active.outline_color = MonuPalette::BORDER;

    dock_style.tab.focused.bg_fill = MonuPalette::BG_PANEL_SOLID;
    dock_style.tab.focused.text_color = Color32::WHITE;
    dock_style.tab.focused.outline_color = MonuPalette::ACCENT;

    dock_style.tab.inactive.bg_fill = MonuPalette::BG_PANEL_SOLID;
    dock_style.tab.inactive.text_color = MonuPalette::TEXT_MUTED;
    dock_style.tab.inactive.outline_color = Color32::TRANSPARENT;

    for tab_style in [
        &mut dock_style.tab.active,
        &mut dock_style.tab.inactive,
        &mut dock_style.tab.focused,
        &mut dock_style.tab.hovered,
        &mut dock_style.tab.inactive_with_kb_focus,
    ] {
        tab_style.corner_radius = CornerRadius::ZERO;
    }

    dock_style.tab.hovered.bg_fill = MonuPalette::BG_WIDGET;
    dock_style.tab.hovered.text_color = Color32::WHITE;

    dock_style.separator.width = 1.0;
    dock_style.separator.color_idle = MonuPalette::BORDER;
    dock_style.separator.color_hovered = MonuPalette::ACCENT;
    dock_style.separator.color_dragged = MonuPalette::ACCENT;

    dock_style.tab.tab_body.bg_fill = MonuPalette::BG_PANEL_SOLID;
    dock_style.tab.tab_body.inner_margin = egui::Margin::same(6);
    dock_style.tab.tab_body.stroke = Stroke::NONE;
    dock_style.tab.tab_body.corner_radius = CornerRadius::ZERO;
    
    dock_style
}

pub fn install_unicode_fallback_font(ctx: &egui::Context) {
    let candidates = [
        // Windows
        "C:\\Windows\\Fonts\\seguisym.ttf",
        "C:\\Windows\\Fonts\\seguiemj.ttf",
        "C:\\Windows\\Fonts\\arialuni.ttf",
        // Linux
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
    ];

    let mut fonts = egui::FontDefinitions::default();
    let mut loaded_any = false;

    for (idx, path) in candidates.iter().enumerate() {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("unicode_fallback_{idx}");
            fonts.font_data.insert(
                name.clone(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );

            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push(name.clone());
            }
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Monospace) {
                family.push(name);
            }
            info!("Подключён Unicode fallback шрифт: {path}");
            loaded_any = true;
        }
    }

    if loaded_any {
        ctx.set_fonts(fonts);
    }
}



