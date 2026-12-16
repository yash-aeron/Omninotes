use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals};

use crate::model::UiTheme;

/// Flexoki archival terracotta accent tokens (zero electric indigo/neon).
pub const ACCENT: Color32 = Color32::from_rgb(188, 82, 21);       // Flexoki Orange 600 (#BC5215)
pub const ACCENT_DARK: Color32 = Color32::from_rgb(157, 67, 16);  // Deep Rust 700 (#9D4310)
pub const ACCENT_WARM: Color32 = Color32::from_rgb(218, 112, 44); // Flexoki Orange 400 (#DA702C)
pub const SUCCESS: Color32 = Color32::from_rgb(102, 128, 11);     // Flexoki Moss (#66800B)
pub const WARN: Color32 = Color32::from_rgb(173, 131, 1);         // Flexoki Ochre (#AD8301)
pub const DANGER: Color32 = Color32::from_rgb(175, 48, 41);       // Flexoki Vermilion (#AF3029)

/// 10 archival fountain-pen inks calibrated to Flexoki paper.
pub const INK_PALETTE: [[u8; 4]; 10] = [
    [16, 15, 15, 255],    // Sumi Black (#100F0F)
    [255, 252, 240, 255], // Archival Chalk (#FFFCF0)
    [32, 94, 166, 255],   // Prussian Blue (#205EA6)
    [175, 48, 41, 255],   // Vermilion Red (#AF3029)
    [102, 128, 11, 255],  // Moss Green (#66800B)
    [188, 82, 21, 255],   // Terracotta Ink (#BC5215)
    [173, 131, 1, 255],   // Ochre Highlighter (#AD8301)
    [36, 131, 123, 255],  // Verdigris Teal (#24837B)
    [94, 64, 157, 255],   // Plum Ink (#5E409D)
    [160, 47, 111, 255],  // Carmine Rose (#A02F6F)
];

/// 8 cloth-bound bookbinding cover colors for the library shelf.
pub const NOTEBOOK_COLORS: [[u8; 4]; 8] = [
    [188, 82, 21, 255],  // Terracotta Cloth
    [45, 90, 74, 255],   // Forest Linen
    [32, 94, 166, 255],  // Prussian Cloth
    [148, 40, 34, 255],  // Oxblood Leather
    [142, 106, 0, 255],  // Antique Ochre
    [36, 131, 123, 255], // Verdigris Bind
    [94, 64, 157, 255],  // Damson Plum
    [64, 62, 60, 255],   // Charcoal Buckram
];

pub fn to_color32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

pub fn accent_for(theme: UiTheme) -> Color32 {
    match theme {
        UiTheme::Light => ACCENT,
        UiTheme::Dark => ACCENT_WARM,
    }
}

pub fn accent_soft_for(theme: UiTheme) -> Color32 {
    match theme {
        UiTheme::Light => Color32::from_rgba_unmultiplied(188, 82, 21, 30),
        UiTheme::Dark => Color32::from_rgba_unmultiplied(218, 112, 44, 44),
    }
}

pub fn muted_text_for(theme: UiTheme) -> Color32 {
    match theme {
        UiTheme::Light => Color32::from_rgb(111, 110, 105), // Base 600
        UiTheme::Dark => Color32::from_rgb(135, 133, 128),  // Base 500
    }
}

pub fn capsule_colors(theme: UiTheme) -> (Color32, Color32) {
    match theme {
        UiTheme::Light => (
            Color32::from_rgb(255, 252, 240), // Flexoki Paper #FFFCF0
            Color32::from_rgb(206, 205, 195), // Base 200 hairline
        ),
        UiTheme::Dark => (
            Color32::from_rgb(40, 39, 38), // Base 900 #282726
            Color32::from_rgb(64, 62, 60), // Base 800 hairline
        ),
    }
}

/// Editorial serif font family registered at startup (`Georgia` with safe proportional fallback).
pub fn serif_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("serif".into()))
}

/// Load native OS editorial typography (`Segoe UI`, `Georgia`, `Cascadia Mono`) once at startup.
pub fn install_editorial_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let load_sys_font = |candidates: &[&str]| -> Option<Vec<u8>> {
        for path in candidates {
            if let Ok(bytes) = std::fs::read(path) {
                return Some(bytes);
            }
        }
        None
    };

    if let Some(ui_bytes) = load_sys_font(&[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\calibri.ttf",
    ]) {
        fonts
            .font_data
            .insert("editorial_sans".to_owned(), FontData::from_owned(ui_bytes).into());
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "editorial_sans".to_owned());
        }
    }

    if let Some(mono_bytes) = load_sys_font(&[
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ]) {
        fonts
            .font_data
            .insert("editorial_mono".to_owned(), FontData::from_owned(mono_bytes).into());
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
            fam.insert(0, "editorial_mono".to_owned());
        }
    }

    let mut serif_stack = Vec::new();
    if let Some(serif_bytes) = load_sys_font(&[
        "C:\\Windows\\Fonts\\georgia.ttf",
        "C:\\Windows\\Fonts\\cambriab.ttf",
    ]) {
        fonts
            .font_data
            .insert("editorial_serif".to_owned(), FontData::from_owned(serif_bytes).into());
        serif_stack.push("editorial_serif".to_owned());
    }
    if fonts.font_data.contains_key("editorial_sans") {
        serif_stack.push("editorial_sans".to_owned());
    }
    if let Some(default_prop) = fonts.families.get(&FontFamily::Proportional) {
        for name in default_prop {
            if !serif_stack.contains(name) {
                serif_stack.push(name.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("serif".into()), serif_stack);

    ctx.set_fonts(fonts);
}

pub fn apply_studio_theme(ctx: &egui::Context, theme: UiTheme) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(7.0, 6.0);
    style.spacing.button_padding = egui::vec2(9.0, 4.5);
    style.spacing.window_margin = egui::Margin::same(14);

    let mut visuals = match theme {
        UiTheme::Light => {
            let mut v = Visuals::light();
            v.panel_fill = Color32::from_rgb(242, 240, 229);      // Flexoki Base 50 (#F2F0E5)
            v.window_fill = Color32::from_rgb(255, 252, 240);     // Flexoki Paper (#FFFCF0)
            v.extreme_bg_color = Color32::from_rgb(230, 228, 217); // Desk Base 100 (#E6E4D9)
            v.faint_bg_color = Color32::from_rgb(234, 231, 220);
            v.override_text_color = Some(Color32::from_rgb(16, 15, 15)); // Sumi Black #100F0F

            v.widgets.noninteractive.bg_fill = Color32::from_rgb(242, 240, 229);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(218, 216, 206)); // Base 150
            v.widgets.noninteractive.fg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(16, 15, 15));

            v.widgets.inactive.bg_fill = Color32::from_rgb(235, 232, 221);
            v.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(206, 205, 195)); // Base 200
            v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(40, 39, 38));

            v.widgets.hovered.bg_fill = Color32::from_rgb(225, 222, 210);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(183, 181, 172));
            v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(16, 15, 15));

            v.widgets.active.bg_fill = Color32::from_rgb(218, 215, 202);
            v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
            v.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_DARK);

            v.selection.bg_fill = accent_soft_for(UiTheme::Light);
            v.selection.stroke = Stroke::new(1.0_f32, ACCENT_DARK);
            v.text_cursor.stroke = Stroke::new(1.8_f32, ACCENT);
            v
        }
        UiTheme::Dark => {
            let mut v = Visuals::dark();
            v.panel_fill = Color32::from_rgb(28, 27, 26);       // Base 950 (#1C1B1A)
            v.window_fill = Color32::from_rgb(40, 39, 38);      // Base 900 (#282726)
            v.extreme_bg_color = Color32::from_rgb(16, 15, 15); // Flexoki Black (#100F0F)
            v.faint_bg_color = Color32::from_rgb(34, 33, 31);
            v.override_text_color = Some(Color32::from_rgb(232, 228, 218)); // Warm bone

            v.widgets.noninteractive.bg_fill = Color32::from_rgb(32, 31, 30);
            v.widgets.noninteractive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(56, 54, 51));
            v.widgets.noninteractive.fg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(218, 214, 204));

            v.widgets.inactive.bg_fill = Color32::from_rgb(42, 41, 39);
            v.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(68, 66, 63));
            v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(216, 212, 202));

            v.widgets.hovered.bg_fill = Color32::from_rgb(56, 54, 51);
            v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_WARM);
            v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(245, 240, 232));

            v.widgets.active.bg_fill = Color32::from_rgb(66, 63, 59);
            v.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_WARM);
            v.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT_WARM);

            v.selection.bg_fill = accent_soft_for(UiTheme::Dark);
            v.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(245, 220, 198));
            v.text_cursor.stroke = Stroke::new(1.8_f32, ACCENT_WARM);
            v
        }
    };

    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(6);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.corner_radius = CornerRadius::same(6);

    style.visuals = visuals;
    ctx.set_style(style);
}
