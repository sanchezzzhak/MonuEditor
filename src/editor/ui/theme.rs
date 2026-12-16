use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, Stroke, Visuals};
use bevy_egui::EguiContexts;
use egui_dock::Style as DockStyle;

// pub mod icons;

#[derive(Resource)]
pub struct EditorDockStyle(pub DockStyle);

pub fn setup_editor_theme(mut commands: Commands, mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    egui_extras::install_image_loaders(ctx);
    apply_monu_theme_to_ctx(ctx);

    let dock_style = build_dock_style_from_ctx(ctx);
    commands.insert_resource(EditorDockStyle(dock_style));
}

pub struct MonuPalette;

impl MonuPalette {
    pub const BG_DARKEST: Color32 = Color32::from_rgb(18, 20, 24);
    pub const BG_PANEL: Color32 = Color32::from_rgb(26, 29, 35);
    pub const BG_WIDGET: Color32 = Color32::from_rgb(38, 42, 50);
    pub const BG_HOVER: Color32 = Color32::from_rgb(50, 56, 67);
    pub const BORDER: Color32 = Color32::from_rgb(48, 53, 63);
    pub const TEXT: Color32 = Color32::from_rgb(225, 229, 236);
    pub const MUTED: Color32 = Color32::from_rgb(138, 145, 158);
    pub const ACCENT: Color32 = Color32::from_rgb(224, 138, 30);
    pub const ACCENT_FILL: Color32 = Color32::from_rgb(190, 112, 20);
}

pub fn apply_monu_theme_to_ctx(ctx: &egui::Context) {
    let mut style = (*ctx.global_style()).clone();

    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.window_margin = egui::Margin::same(8);
    style.spacing.slider_width = 130.0;

    let mut visuals = Visuals::dark();

    visuals.window_fill = MonuPalette::BG_PANEL;
    visuals.panel_fill = MonuPalette::BG_PANEL;
    visuals.faint_bg_color = MonuPalette::BG_DARKEST;
    visuals.extreme_bg_color = MonuPalette::BG_DARKEST;

    visuals.widgets.noninteractive.expansion = 0.0;
    visuals.widgets.inactive.expansion = 0.0;
    visuals.widgets.hovered.expansion = 0.0;
    visuals.widgets.active.expansion = 0.0;
    visuals.widgets.open.expansion = 0.0;

    visuals.window_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MonuPalette::TEXT);
    visuals.window_corner_radius = CornerRadius::ZERO;
    visuals.widgets.noninteractive.corner_radius = CornerRadius::ZERO;


    visuals.widgets.inactive.bg_fill = MonuPalette::BG_WIDGET;
    visuals.widgets.inactive.weak_bg_fill = MonuPalette::BG_WIDGET;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, MonuPalette::TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(4);

    visuals.widgets.hovered.bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, MonuPalette::ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(4);

    visuals.widgets.active.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.weak_bg_fill = MonuPalette::ACCENT_FILL;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, MonuPalette::ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    visuals.widgets.active.corner_radius = CornerRadius::same(4);

    visuals.widgets.open.bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.open.weak_bg_fill = MonuPalette::BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, MonuPalette::ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.corner_radius = CornerRadius::same(4);

    visuals.selection.bg_fill = MonuPalette::ACCENT_FILL;
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);

    style.visuals = visuals;
    ctx.set_global_style(style);
}

pub fn build_dock_style_from_ctx(ctx: &egui::Context) -> DockStyle {
    let mut dock_style = DockStyle::from_egui(ctx.global_style().as_ref());

    // Убираем скругление самой док-поверхности и шапки вкладок
    dock_style.tab_bar.corner_radius = CornerRadius::ZERO;
    dock_style.tab.tab_body.corner_radius = CornerRadius::ZERO;
    dock_style.tab.focused_with_kb_focus.corner_radius = CornerRadius::ZERO;

    dock_style.buttons.close_tab_bg_fill = MonuPalette::BG_HOVER;
    dock_style.buttons.close_tab_color = MonuPalette::MUTED;
    dock_style.buttons.close_tab_active_color = Color32::WHITE;

    dock_style.tab_bar.bg_fill = MonuPalette::BG_DARKEST;
    dock_style.tab_bar.height = 26.0;
    dock_style.tab_bar.hline_color = MonuPalette::BORDER;

    dock_style.tab.active.bg_fill = MonuPalette::BG_PANEL;
    dock_style.tab.active.text_color = Color32::WHITE;
    dock_style.tab.active.outline_color = MonuPalette::BORDER;
    dock_style.tab.active.corner_radius = CornerRadius::ZERO;
    
    dock_style.tab.inactive.corner_radius = CornerRadius::ZERO;
    dock_style.tab.inactive.bg_fill = MonuPalette::BG_DARKEST;
    dock_style.tab.inactive.text_color = MonuPalette::MUTED;
    dock_style.tab.inactive.outline_color = Color32::TRANSPARENT;

    dock_style.tab.hovered.bg_fill = MonuPalette::BG_WIDGET;
    dock_style.tab.hovered.text_color = Color32::WHITE;
    dock_style.tab.hovered.corner_radius = CornerRadius::ZERO;
    dock_style.tab.focused.corner_radius = CornerRadius::ZERO;

    dock_style.main_surface_border_stroke = Stroke::new(1.0, MonuPalette::BORDER);
    dock_style.separator.width = 3.0;
    dock_style.separator.extra_interact_width = 4.0;
    dock_style.separator.color_idle = MonuPalette::BG_DARKEST;
    dock_style.separator.color_hovered = MonuPalette::ACCENT;
    dock_style.separator.color_dragged = MonuPalette::ACCENT;

    dock_style.main_surface_border_stroke = Stroke::new(1.0, MonuPalette::BG_DARKEST);
    dock_style.tab.tab_body.inner_margin = egui::Margin::ZERO;
    dock_style.tab.tab_body.stroke = Stroke::NONE;
    dock_style.tab.tab_body.bg_fill = MonuPalette::BG_PANEL;

    dock_style
}
