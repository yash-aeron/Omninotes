use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

use crate::model::UiTheme;

pub const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_premultiplied(99, 102, 241, 42);
pub const SUCCESS: Color32 = Color32::from_rgb(34, 197, 94);
pub const WARN: Color32 = Color32::from_rgb(245, 158, 11);
pub const DANGER: Color32 = Color32::from_rgb(239, 68, 68);

pub const INK_PALETTE: [[u8; 4]; 10] = [
    [24, 32, 48, 255],    // Obsidian Ink
    [255, 255, 255, 255], // Pure White (dark paper)
    [37, 99, 235, 255],   // Cobalt Blue
    [220, 38, 38, 255],   // Crimson Red
    [22, 163, 74, 255],   // Forest Green
    [147, 51, 234, 255],  // Royal Purple
    [234, 88, 12, 255],   // Tangerine
    [234, 179, 8, 255],   // Highlighter Yellow
    [20, 184, 166, 255],  // Teal
    [236, 72, 153, 255],  // Magenta
];

pub const NOTEBOOK_COLORS: [[u8; 4]; 8] = [
    [99, 102, 241, 255],
    [59, 130, 246, 255],
    [16, 185, 129, 255],
    [245, 158, 11, 255],
    [239, 68, 68, 255],
    [168, 85, 247, 255],
    [236, 72, 153, 255],
    [20, 184, 166, 255],
];

pub fn to_color32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

pub fn apply_studio_theme(ctx: &egui::Context, theme: UiTheme) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(7.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(12);

    let mut visuals = match theme {
        UiTheme::Dark => {
            let mut v = Visuals::dark();
            v.panel_fill = Color32::from_rgb(14, 17, 26);
            v.window_fill = Color32::from_rgb(19, 23, 35);
            v.extreme_bg_color = Color32::from_rgb(10, 12, 18);
            v.faint_bg_color = Color32::from_rgb(26, 31, 46);
            v.widgets.noninteractive.bg_fill = Color32::from_rgb(22, 26, 39);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(39, 45, 65));
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(218, 224, 238));
            v.widgets.inactive.bg_fill = Color32::from_rgb(28, 33, 49);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(44, 51, 74));
            v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(226, 232, 244));
            v.widgets.hovered.bg_fill = Color32::from_rgb(38, 45, 68);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
            v.widgets.active.bg_fill = ACCENT;
            v.widgets.active.fg_stroke = Stroke::new(1.5_f32, Color32::WHITE);
            v.selection.bg_fill = ACCENT_SOFT;
            v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
            v
        }
        UiTheme::Light => {
            let mut v = Visuals::light();
            v.panel_fill = Color32::from_rgb(244, 246, 251);
            v.window_fill = Color32::from_rgb(255, 255, 255);
            v.extreme_bg_color = Color32::from_rgb(232, 236, 244);
            v.faint_bg_color = Color32::from_rgb(238, 241, 248);
            v.widgets.inactive.bg_fill = Color32::from_rgb(236, 240, 248);
            v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(209, 216, 230));
            v.widgets.hovered.bg_fill = Color32::from_rgb(224, 230, 245);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
            v.selection.bg_fill = Color32::from_rgba_premultiplied(99, 102, 241, 52);
            v.selection.stroke = Stroke::new(1.0_f32, ACCENT);
            v
        }
    };

    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(7);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);

    style.visuals = visuals;
    ctx.set_style(style);
}
