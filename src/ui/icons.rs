use std::collections::HashMap;

use eframe::egui::{self, Color32, Pos2, Rect, TextureHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolIcon {
    AppLogo,
    Home,
    Sidebar,
    Search,
    Sparkles,
    PdfImport,
    Lasso,
    Pen,
    Highlighter,
    Eraser,
    Text,
    Stickers,
    Image,
    Shapes,
    Tape,
    Laser,
    Hand,
    Tools,
    AddPage,
    Export,
    More,
    Undo,
    Redo,
    CheckCircle,
    Grid,
    List,
    Bookmark,
    ColorWheel,
    Settings,
    PenBallpoint,
    PenFountain,
    PenCalligraphy,
    PenBrush,
    PenHighlighter,
    EraserStandard,
    EraserStroke,
    ShapeLine,
    ShapeArrow,
    ShapeRect,
    ShapeCircle,
    ShapeTriangle,
    Code,
    Ruler,
    ZoomBox,
    Flashcards,
    Layers,
}

impl ToolIcon {
    #[cfg(test)]
    pub const ALL: &'static [ToolIcon] = &[
        ToolIcon::AppLogo,
        ToolIcon::Home,
        ToolIcon::Sidebar,
        ToolIcon::Search,
        ToolIcon::Sparkles,
        ToolIcon::PdfImport,
        ToolIcon::Lasso,
        ToolIcon::Pen,
        ToolIcon::Highlighter,
        ToolIcon::Eraser,
        ToolIcon::Text,
        ToolIcon::Stickers,
        ToolIcon::Image,
        ToolIcon::Shapes,
        ToolIcon::Tape,
        ToolIcon::Laser,
        ToolIcon::Hand,
        ToolIcon::Tools,
        ToolIcon::AddPage,
        ToolIcon::Export,
        ToolIcon::More,
        ToolIcon::Undo,
        ToolIcon::Redo,
        ToolIcon::CheckCircle,
        ToolIcon::Grid,
        ToolIcon::List,
        ToolIcon::Bookmark,
        ToolIcon::ColorWheel,
        ToolIcon::Settings,
        ToolIcon::PenBallpoint,
        ToolIcon::PenFountain,
        ToolIcon::PenCalligraphy,
        ToolIcon::PenBrush,
        ToolIcon::PenHighlighter,
        ToolIcon::EraserStandard,
        ToolIcon::EraserStroke,
        ToolIcon::ShapeLine,
        ToolIcon::ShapeArrow,
        ToolIcon::ShapeRect,
        ToolIcon::ShapeCircle,
        ToolIcon::ShapeTriangle,
        ToolIcon::Code,
        ToolIcon::Ruler,
        ToolIcon::ZoomBox,
        ToolIcon::Flashcards,
        ToolIcon::Layers,
    ];

    pub fn png_bytes(self) -> &'static [u8] {
        match self {
            ToolIcon::AppLogo => include_bytes!("../../assets/app-icon.png"),
            ToolIcon::Home => include_bytes!("../../assets/icons/home.png"),
            ToolIcon::Sidebar => include_bytes!("../../assets/icons/sidebar.png"),
            ToolIcon::Search => include_bytes!("../../assets/icons/search.png"),
            ToolIcon::Sparkles => include_bytes!("../../assets/icons/sparkles.png"),
            ToolIcon::PdfImport => include_bytes!("../../assets/icons/pdf_import.png"),
            ToolIcon::Lasso => include_bytes!("../../assets/icons/lasso.png"),
            ToolIcon::Pen => include_bytes!("../../assets/icons/pen.png"),
            ToolIcon::Highlighter => include_bytes!("../../assets/icons/highlighter.png"),
            ToolIcon::Eraser => include_bytes!("../../assets/icons/eraser.png"),
            ToolIcon::Text => include_bytes!("../../assets/icons/text.png"),
            ToolIcon::Stickers => include_bytes!("../../assets/icons/stickers.png"),
            ToolIcon::Image => include_bytes!("../../assets/icons/image.png"),
            ToolIcon::Shapes => include_bytes!("../../assets/icons/shapes.png"),
            ToolIcon::Tape => include_bytes!("../../assets/icons/tape.png"),
            ToolIcon::Laser => include_bytes!("../../assets/icons/laser.png"),
            ToolIcon::Hand => include_bytes!("../../assets/icons/hand.png"),
            ToolIcon::Tools => include_bytes!("../../assets/icons/tools.png"),
            ToolIcon::AddPage => include_bytes!("../../assets/icons/add_page.png"),
            ToolIcon::Export => include_bytes!("../../assets/icons/export.png"),
            ToolIcon::More => include_bytes!("../../assets/icons/more.png"),
            ToolIcon::Undo => include_bytes!("../../assets/icons/undo.png"),
            ToolIcon::Redo => include_bytes!("../../assets/icons/redo.png"),
            ToolIcon::CheckCircle => include_bytes!("../../assets/icons/check_circle.png"),
            ToolIcon::Grid => include_bytes!("../../assets/icons/grid.png"),
            ToolIcon::List => include_bytes!("../../assets/icons/list.png"),
            ToolIcon::Bookmark => include_bytes!("../../assets/icons/bookmark.png"),
            ToolIcon::ColorWheel => include_bytes!("../../assets/icons/color_wheel.png"),
            ToolIcon::Settings => include_bytes!("../../assets/icons/settings.png"),
            ToolIcon::PenBallpoint => include_bytes!("../../assets/icons/pen_ballpoint.png"),
            ToolIcon::PenFountain => include_bytes!("../../assets/icons/pen_fountain.png"),
            ToolIcon::PenCalligraphy => include_bytes!("../../assets/icons/pen_calligraphy.png"),
            ToolIcon::PenBrush => include_bytes!("../../assets/icons/pen_brush.png"),
            ToolIcon::PenHighlighter => include_bytes!("../../assets/icons/pen_highlighter.png"),
            ToolIcon::EraserStandard => include_bytes!("../../assets/icons/eraser_standard.png"),
            ToolIcon::EraserStroke => include_bytes!("../../assets/icons/eraser_stroke.png"),
            ToolIcon::ShapeLine => include_bytes!("../../assets/icons/shape_line.png"),
            ToolIcon::ShapeArrow => include_bytes!("../../assets/icons/shape_arrow.png"),
            ToolIcon::ShapeRect => include_bytes!("../../assets/icons/shape_rect.png"),
            ToolIcon::ShapeCircle => include_bytes!("../../assets/icons/shape_circle.png"),
            ToolIcon::ShapeTriangle => include_bytes!("../../assets/icons/shape_triangle.png"),
            ToolIcon::Code => include_bytes!("../../assets/icons/code.png"),
            ToolIcon::Ruler => include_bytes!("../../assets/icons/ruler.png"),
            ToolIcon::ZoomBox => include_bytes!("../../assets/icons/zoom_box.png"),
            ToolIcon::Flashcards => include_bytes!("../../assets/icons/flashcards.png"),
            ToolIcon::Layers => include_bytes!("../../assets/icons/layers.png"),
        }
    }
}

/// Lazily decode and cache Goodnotes-style illustrated PNG icon textures in egui context memory.
pub fn tool_icon_texture(ctx: &egui::Context, icon: ToolIcon) -> Option<TextureHandle> {
    let cache_id = egui::Id::new("omninotes_tool_icon_textures_v1");
    if let Some(existing) = ctx.data(|d| {
        d.get_temp::<HashMap<ToolIcon, TextureHandle>>(cache_id)
            .and_then(|m| m.get(&icon).cloned())
    }) {
        return Some(existing);
    }

    let img = image::load_from_memory(icon.png_bytes()).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    let tex = ctx.load_texture(
        format!("omninotes_icon_{icon:?}"),
        color_image,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| {
        let mut map = d
            .get_temp::<HashMap<ToolIcon, TextureHandle>>(cache_id)
            .unwrap_or_default();
        map.insert(icon, tex.clone());
        d.insert_temp(cache_id, map);
    });
    Some(tex)
}

/// Paint an illustrated Goodnotes-style PNG tool icon centered inside `rect`.
pub fn paint_tool_icon(ui: &egui::Ui, rect: Rect, icon: ToolIcon, opacity: f32) {
    if let Some(tex) = tool_icon_texture(ui.ctx(), icon) {
        let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_white_alpha(alpha),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_embedded_tool_icons_decode_cleanly() {
        for &icon in ToolIcon::ALL {
            let decoded = image::load_from_memory(icon.png_bytes())
                .unwrap_or_else(|e| panic!("failed to decode {icon:?}: {e}"));
            assert!(
                decoded.width() >= 32 && decoded.height() >= 32,
                "{icon:?} dimensions unexpectedly small: {}x{}",
                decoded.width(),
                decoded.height()
            );
        }
    }
}
