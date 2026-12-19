use std::io::Cursor;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use base64::Engine as _;
use image::imageops::FilterType;
use image::ImageEncoder;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint, Rect as SkiaRect,
    Stroke as SkiaStroke, Transform,
};

use crate::engine::ink::build_stroke_ribbon;
use crate::engine::pdf_render::render_pdf_page_sync;
use crate::engine::security::MAX_RASTER_DIM;
use crate::engine::storage::resolve_pdf_path;
use crate::model::{Page, PaperPattern, PenType, StickerKind};

fn premultiply_rgba_pixmap(w: u32, h: u32, rgba: &[u8]) -> Option<Pixmap> {
    let mut pm = Pixmap::new(w, h)?;
    let dst = pm.data_mut();
    for (dst_px, src_px) in dst.as_chunks_mut::<4>().0.iter_mut().zip(rgba.as_chunks::<4>().0) {
        let a = src_px[3] as u16;
        if a == 255 {
            dst_px.copy_from_slice(src_px);
        } else if a == 0 {
            dst_px.copy_from_slice(&[0, 0, 0, 0]);
        } else {
            dst_px[0] = ((src_px[0] as u16 * a + 127) / 255) as u8;
            dst_px[1] = ((src_px[1] as u16 * a + 127) / 255) as u8;
            dst_px[2] = ((src_px[2] as u16 * a + 127) / 255) as u8;
            dst_px[3] = src_px[3];
        }
    }
    Some(pm)
}

fn to_skia_color(rgba: [u8; 4], alpha_mul: f32) -> Color {
    let a = ((rgba[3] as f32 / 255.0) * alpha_mul).clamp(0.0, 1.0);
    Color::from_rgba(
        rgba[0] as f32 / 255.0,
        rgba[1] as f32 / 255.0,
        rgba[2] as f32 / 255.0,
        a,
    )
    .unwrap_or(Color::BLACK)
}

fn font_bytes(mono: bool) -> &'static [u8] {
    if mono {
        epaint_default_fonts::HACK_REGULAR
    } else {
        epaint_default_fonts::UBUNTU_LIGHT
    }
}

fn measure_text_width(text: &str, font_size_px: f32, mono: bool) -> f32 {
    let Ok(font) = FontRef::try_from_slice(font_bytes(mono)) else {
        return 0.0;
    };
    let scaled = font.as_scaled(PxScale::from(font_size_px.max(4.0)));
    let mut max_width = 0.0_f32;
    for line in text.split('\n') {
        let mut width = 0.0_f32;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in line.chars() {
            let id = scaled.glyph_id(ch);
            if let Some(prev_id) = prev {
                width += scaled.kern(prev_id, id);
            }
            width += scaled.h_advance(id);
            prev = Some(id);
        }
        max_width = max_width.max(width);
    }
    max_width
}

/// Draw text directly onto a premultiplied RGBA pixmap using an embedded font.
#[allow(clippy::too_many_arguments)]
fn draw_text_skia(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y: f32,
    font_size_px: f32,
    color: Color,
    mono: bool,
) {
    if text.is_empty() || color.alpha() <= 0.0 {
        return;
    }
    let Ok(font) = FontRef::try_from_slice(font_bytes(mono)) else {
        return;
    };
    let scale = PxScale::from(font_size_px.max(4.0));
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let line_height = (scaled.height() + scaled.line_gap()).max(font_size_px * 0.9);
    let pm_w = pixmap.width() as i32;
    let pm_h = pixmap.height() as i32;
    let mut baseline = y + ascent;
    for line in text.split('\n') {
        let mut caret = x;
        let mut prev: Option<ab_glyph::GlyphId> = None;
        for ch in line.chars() {
            if ch == '\t' {
                caret += scaled.h_advance(scaled.glyph_id(' ')) * 4.0;
                prev = None;
                continue;
            }
            let id = scaled.glyph_id(ch);
            if let Some(prev_id) = prev {
                caret += scaled.kern(prev_id, id);
            }
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                let data = pixmap.data_mut();
                outlined.draw(|gx, gy, coverage| {
                    if coverage <= 0.0 {
                        return;
                    }
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    if px < 0 || py < 0 || px >= pm_w || py >= pm_h {
                        return;
                    }
                    let idx = ((py * pm_w + px) * 4) as usize;
                    let sa = (coverage * color.alpha()).clamp(0.0, 1.0);
                    let inv = 1.0 - sa;
                    let dr = data[idx] as f32 / 255.0;
                    let dg = data[idx + 1] as f32 / 255.0;
                    let db = data[idx + 2] as f32 / 255.0;
                    let da = data[idx + 3] as f32 / 255.0;
                    let out_a = sa + da * inv;
                    let out_r = color.red() * sa + dr * inv;
                    let out_g = color.green() * sa + dg * inv;
                    let out_b = color.blue() * sa + db * inv;
                    data[idx] = (out_r * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[idx + 1] = (out_g * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[idx + 2] = (out_b * 255.0).round().clamp(0.0, 255.0) as u8;
                    data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
                });
            }
            caret += scaled.h_advance(id);
            prev = Some(id);
        }
        baseline += line_height;
    }
}

fn fill_rect_skia(pixmap: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, color: Color) {
    let Some(rect) = SkiaRect::from_xywh(x, y, w.max(1.0), h.max(1.0)) else {
        return;
    };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
}

fn sticker_colors(kind: StickerKind) -> ([u8; 4], [u8; 4]) {
    match kind {
        StickerKind::StickyNoteYellow => ([254, 240, 138, 255], [30, 41, 59, 255]),
        StickerKind::StickyNoteBlue => ([191, 219, 254, 255], [15, 23, 42, 255]),
        StickerKind::StickyNotePink => ([251, 207, 232, 255], [30, 27, 46, 255]),
        StickerKind::StickyNoteMint => ([167, 243, 208, 255], [15, 41, 30, 255]),
        StickerKind::BadgeImportant => ([175, 48, 41, 255], [255, 255, 255, 255]),
        StickerKind::BadgeTodo => ([188, 82, 21, 255], [255, 255, 255, 255]),
        StickerKind::BadgeExam => ([173, 131, 1, 255], [0, 0, 0, 255]),
        StickerKind::BadgeIdea => ([102, 128, 11, 255], [255, 255, 255, 255]),
        StickerKind::CheckBox => ([241, 245, 249, 255], [15, 23, 42, 255]),
        StickerKind::Star => ([250, 204, 21, 255], [120, 53, 15, 255]),
        StickerKind::CalloutArrow => ([99, 102, 241, 255], [255, 255, 255, 255]),
    }
}

fn sticker_text(kind: StickerKind, text: &str, checked: bool) -> String {
    match kind {
        StickerKind::CheckBox => format!("[{}] {text}", if checked { "x" } else { " " }),
        _ if kind.is_editable() => text.to_string(),
        StickerKind::Star => "*".to_string(),
        _ => kind.label().to_string(),
    }
}

fn draw_line_skia(
    pixmap: &mut Pixmap,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Color,
    width: f32,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    let Some(path) = pb.finish() else { return };
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    let stroke = SkiaStroke {
        width,
        line_cap: LineCap::Butt,
        ..Default::default()
    };
    pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
}

fn draw_template_skia(pixmap: &mut Pixmap, page: &Page, scale: f32) {
    let palette = page.theme.palette();
    let line_color = to_skia_color(palette.line, 1.0);
    let accent_color = to_skia_color(palette.accent, 0.75);
    let w = page.width * scale;
    let h = page.height * scale;

    match page.pattern {
        PaperPattern::Blank => {}
        PaperPattern::Ruled | PaperPattern::DailyJournal | PaperPattern::MeetingNotes => {
            let spacing = 32.0 * scale;
            let mut y = 96.0 * scale;
            while y < h - 32.0 * scale {
                draw_line_skia(pixmap, 0.0, y, w, y, line_color, 1.0 * scale);
                y += spacing;
            }
            if matches!(page.pattern, PaperPattern::Ruled) {
                draw_line_skia(pixmap, 82.0 * scale, 0.0, 82.0 * scale, h, accent_color, 1.5 * scale);
            }
        }
        PaperPattern::Grid => {
            let step = 28.0 * scale;
            let mut x = step;
            while x < w {
                draw_line_skia(pixmap, x, 0.0, x, h, line_color, 0.8 * scale);
                x += step;
            }
            let mut y = step;
            while y < h {
                draw_line_skia(pixmap, 0.0, y, w, y, line_color, 0.8 * scale);
                y += step;
            }
        }
        PaperPattern::Dotted => {
            let step = 28.0 * scale;
            let mut paint = Paint::default();
            paint.set_color(line_color);
            paint.anti_alias = true;
            let mut y = step;
            while y < h {
                let mut x = step;
                while x < w {
                    if let Some(path) = PathBuilder::from_circle(x, y, 1.4 * scale) {
                        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                    }
                    x += step;
                }
                y += step;
            }
        }
        PaperPattern::Cornell | PaperPattern::LectureNotes => {
            let header_y = 100.0 * scale;
            let cue_x = 220.0 * scale;
            let summary_y = h - 180.0 * scale;
            draw_line_skia(pixmap, 0.0, header_y, w, header_y, accent_color, 1.5 * scale);
            draw_line_skia(pixmap, cue_x, header_y, cue_x, summary_y, accent_color, 1.5 * scale);
            draw_line_skia(pixmap, 0.0, summary_y, w, summary_y, accent_color, 1.5 * scale);
            let spacing = 30.0 * scale;
            let mut y = header_y + spacing;
            while y < summary_y - 8.0 * scale {
                draw_line_skia(pixmap, cue_x + 8.0 * scale, y, w - 16.0 * scale, y, line_color, 0.9 * scale);
                y += spacing;
            }
        }
        PaperPattern::CodeSplit => {
            let split_x = w * 0.46;
            draw_line_skia(pixmap, split_x, 0.0, split_x, h, accent_color, 1.5 * scale);
            let spacing = 30.0 * scale;
            let mut y = 64.0 * scale;
            while y < h - 24.0 * scale {
                draw_line_skia(pixmap, 16.0 * scale, y, split_x - 16.0 * scale, y, line_color, 0.9 * scale);
                y += spacing;
            }
        }
        PaperPattern::Music => {
            let mut staff_top = 80.0 * scale;
            while staff_top + 60.0 * scale < h {
                for line_i in 0..5 {
                    let y = staff_top + (line_i as f32) * 10.0 * scale;
                    draw_line_skia(pixmap, 44.0 * scale, y, w - 44.0 * scale, y, line_color, 1.0 * scale);
                }
                staff_top += 96.0 * scale;
            }
        }
        PaperPattern::Isometric => {
            let step = 32.0 * scale;
            let mut paint = Paint::default();
            paint.set_color(line_color);
            paint.anti_alias = true;
            let mut row = 0usize;
            let mut y = step;
            while y < h {
                let offset = if row % 2 == 1 { step * 0.5 } else { 0.0 };
                let mut x = step + offset;
                while x < w {
                    if let Some(path) = PathBuilder::from_circle(x, y, 1.3 * scale) {
                        pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
                    }
                    x += step;
                }
                y += step * 0.866;
                row += 1;
            }
        }
    }
}

/// Rasterize a page (background, template, visible strokes) into PNG bytes for export or Vision OCR.
pub fn render_page_to_png(page: &Page, scale: f32) -> Result<Vec<u8>, String> {
    let scale = scale.clamp(0.25, 3.0);
    let px_w = ((page.width.clamp(200.0, 2400.0) * scale).round() as u32).clamp(16, MAX_RASTER_DIM);
    let px_h = ((page.height.clamp(200.0, 2400.0) * scale).round() as u32).clamp(16, MAX_RASTER_DIM);

    let mut pixmap =
        Pixmap::new(px_w, px_h).ok_or_else(|| "Failed to allocate raster pixmap".to_string())?;
    let palette = page.theme.palette();
    pixmap.fill(to_skia_color(palette.bg, 1.0));

    draw_template_skia(&mut pixmap, page, scale);

    if let Some(ref pdf) = page.pdf_backing {
        if let Some(ref file) = pdf.pdf_file {
            if let Some(path) = resolve_pdf_path(file) {
                if let Ok((iw, ih, rgba)) =
                    render_pdf_page_sync(&path, pdf.page_index, px_w.clamp(64, 2400))
                {
                    let resized = if iw as u32 != px_w || ih as u32 != px_h {
                        image::RgbaImage::from_raw(iw as u32, ih as u32, rgba).map(|im| {
                            image::imageops::resize(&im, px_w, px_h, FilterType::Triangle)
                                .into_raw()
                        })
                    } else {
                        Some(rgba)
                    };
                    if let Some(buf) = resized {
                        if let Some(pm) = premultiply_rgba_pixmap(px_w, px_h, &buf) {
                            pixmap.draw_pixmap(
                                0,
                                0,
                                pm.as_ref(),
                                &PixmapPaint::default(),
                                Transform::identity(),
                                None,
                            );
                        }
                    }
                }
            }
        }
    }

    for layer in &page.layers {
        if !layer.visible {
            continue;
        }
        for img_el in page.images.iter().filter(|i| i.layer_id == layer.id) {
            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&img_el.base64_data)
            else {
                continue;
            };
            let Ok(dyn_img) = image::load_from_memory(&bytes) else {
                continue;
            };
            let dst_w = ((img_el.width * scale).round() as u32).clamp(1, MAX_RASTER_DIM);
            let dst_h = ((img_el.height * scale).round() as u32).clamp(1, MAX_RASTER_DIM);
            let resized = dyn_img
                .resize_exact(dst_w, dst_h, FilterType::Triangle)
                .to_rgba8();
            if let Some(pm) = premultiply_rgba_pixmap(dst_w, dst_h, resized.as_raw()) {
                let paint = PixmapPaint {
                    opacity: layer.opacity.clamp(0.0, 1.0),
                    ..Default::default()
                };
                pixmap.draw_pixmap(
                    (img_el.x * scale).round() as i32,
                    (img_el.y * scale).round() as i32,
                    pm.as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
            }
        }
        for stroke in page.strokes.iter().filter(|s| s.layer_id == layer.id) {
            let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
            if ribbon.outline.len() < 3 {
                continue;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(ribbon.outline[0][0] * scale, ribbon.outline[0][1] * scale);
            for pt in &ribbon.outline[1..] {
                pb.line_to(pt[0] * scale, pt[1] * scale);
            }
            pb.close();
            let Some(path) = pb.finish() else { continue };

            let mut paint = Paint::default();
            let pen_alpha = if stroke.style.pen_type == PenType::Highlighter {
                stroke.style.opacity * layer.opacity * 0.36
            } else {
                stroke.style.opacity * layer.opacity
            };
            paint.set_color(to_skia_color(stroke.style.color, pen_alpha));
            paint.anti_alias = true;
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    let visible_layer_ids: std::collections::HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| l.id.as_str())
        .collect();

    // Study tape strips on visible layers
    for tape in &page.tape_strips {
        if !visible_layer_ids.contains(tape.layer_id.as_str()) {
            continue;
        }
        let sx = tape.x * scale;
        let sy = tape.y * scale;
        let sw = tape.width * scale;
        let sh = tape.height * scale;
        if tape.revealed {
            fill_rect_skia(
                &mut pixmap,
                sx,
                sy,
                sw,
                sh,
                to_skia_color(tape.color, 32.0 / 255.0),
            );
        } else {
            fill_rect_skia(
                &mut pixmap,
                sx,
                sy,
                sw,
                sh,
                to_skia_color(tape.color, 242.0 / 255.0),
            );
            let label = "TAPE (Click to Reveal)";
            let fs = (10.5 * scale).clamp(8.5, 12.0);
            let tw = measure_text_width(label, fs, false);
            let tx = sx + (sw - tw) / 2.0;
            let ty = sy + (sh - fs) / 2.0;
            draw_text_skia(
                &mut pixmap,
                label,
                tx,
                ty,
                fs,
                to_skia_color([255, 255, 255, 255], 1.0),
                false,
            );
        }
    }

    // Stickers and sticky notes on visible layers
    for st in &page.stickers {
        if !visible_layer_ids.contains(st.layer_id.as_str()) {
            continue;
        }
        let (bg, fg) = sticker_colors(st.kind);
        let sx = st.x * scale;
        let sy = st.y * scale;
        let sw = st.width * scale;
        let sh = st.height * scale;
        fill_rect_skia(&mut pixmap, sx, sy, sw, sh, to_skia_color(bg, 1.0));
        let label = sticker_text(st.kind, &st.text, st.checked);
        if !label.is_empty() {
            let fs = (12.5 * scale).clamp(9.0, 16.0);
            let line_count = label.split('\n').count().max(1) as f32;
            let ty = sy + ((sh - line_count * fs * 1.25) / 2.0).max(2.0);
            draw_text_skia(
                &mut pixmap,
                &label,
                sx + 8.0 * scale,
                ty,
                fs,
                to_skia_color(fg, 1.0),
                false,
            );
        }
    }

    // Typed notes on visible layers
    for tb in page
        .text_blocks
        .iter()
        .filter(|tb| visible_layer_ids.contains(tb.layer_id.as_str()))
    {
        draw_text_skia(
            &mut pixmap,
            &tb.text,
            tb.x * scale,
            tb.y * scale,
            tb.font_size * scale,
            to_skia_color(tb.color, 1.0),
            false,
        );
    }

    // Code blocks on visible layers
    for cb in page
        .code_blocks
        .iter()
        .filter(|cb| visible_layer_ids.contains(cb.layer_id.as_str()))
    {
        fill_rect_skia(
            &mut pixmap,
            cb.x * scale,
            cb.y * scale,
            cb.width * scale,
            cb.height * scale,
            to_skia_color([15, 23, 42, 255], 1.0),
        );
        if !cb.language.is_empty() {
            draw_text_skia(
                &mut pixmap,
                &cb.language,
                (cb.x + 8.0) * scale,
                (cb.y + 4.0) * scale,
                10.0 * scale,
                to_skia_color([129, 140, 248, 255], 1.0),
                true,
            );
        }
        draw_text_skia(
            &mut pixmap,
            &cb.code,
            (cb.x + 8.0) * scale,
            (cb.y + 18.0) * scale,
            11.0 * scale,
            to_skia_color([226, 232, 240, 255], 1.0),
            true,
        );
    }

    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_bytes));
    encoder
        .write_image(
            pixmap.data(),
            px_w,
            px_h,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("PNG encoding error: {e}"))?;

    Ok(png_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PaperTheme, Point, Stroke, StrokeStyle};

    #[test]
    fn renders_valid_png_signature() {
        let mut page = Page::new("Raster Test", PaperPattern::Grid, PaperTheme::Ivory);
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![
                Point::new(50.0, 50.0, 0.5, 0),
                Point::new(150.0, 120.0, 0.8, 10),
                Point::new(250.0, 90.0, 0.6, 20),
            ],
            StrokeStyle::default(),
        ));
        let png = render_page_to_png(&page, 0.5).expect("PNG render");
        assert!(png.len() > 64);
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }

    #[test]
    fn renders_embedded_image_element_into_png() {
        use crate::model::ImageElement;
        let mut page = Page::new("Image Raster Test", PaperPattern::Blank, PaperTheme::White);
        let mut src_rgba = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            src_rgba.extend_from_slice(&[20, 165, 90, 255]);
        }
        let mut raw_png = Vec::new();
        image::codecs::png::PngEncoder::new(Cursor::new(&mut raw_png))
            .write_image(&src_rgba, 16, 16, image::ExtendedColorType::Rgba8)
            .expect("encode src png");
        let b64 = base64::engine::general_purpose::STANDARD.encode(raw_png);
        page.images.push(ImageElement {
            id: "img-1".into(),
            layer_id: "layer-2".into(),
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 200.0,
            base64_data: b64,
            name: "swatch.png".into(),
        });

        let png = render_page_to_png(&page, 0.5).expect("PNG render with image");
        let decoded = image::load_from_memory(&png).expect("decode output png").to_rgba8();
        // Scaled position is center of (50..150, 50..150) => (100, 100)
        let px = decoded.get_pixel(100, 100).0;
        assert!(px[1] > 140 && px[0] < 60, "Expected green image pixel, got {px:?}");
    }

    #[test]
    fn renders_text_blocks_stickers_and_code_into_png() {
        use crate::model::{CodeBlock, StickerElement, TextBlock};
        let mut page = Page::new("Text Raster Test", PaperPattern::Blank, PaperTheme::White);
        page.text_blocks.push(TextBlock {
            id: "t1".into(),
            layer_id: "layer-2".into(),
            x: 60.0,
            y: 60.0,
            width: 300.0,
            height: 60.0,
            text: "HELLO".into(),
            font_size: 32.0,
            color: [10, 10, 10, 255],
        });
        page.code_blocks.push(CodeBlock {
            id: "c1".into(),
            layer_id: "layer-2".into(),
            x: 60.0,
            y: 200.0,
            width: 320.0,
            height: 120.0,
            language: "rust".into(),
            code: "let x = 1;".into(),
        });
        page.stickers.push(StickerElement {
            id: "s1".into(),
            layer_id: "layer-2".into(),
            x: 420.0,
            y: 60.0,
            width: 190.0,
            height: 140.0,
            kind: StickerKind::StickyNoteYellow,
            text: "NOTE".into(),
            checked: false,
        });

        let png = render_page_to_png(&page, 1.0).expect("PNG render with text");
        let decoded = image::load_from_memory(&png).expect("decode output png").to_rgba8();

        let mut dark_text_px = 0usize;
        for y in 55..110 {
            for x in 55..260 {
                let px = decoded.get_pixel(x, y).0;
                if px[0] < 120 && px[1] < 120 && px[2] < 120 {
                    dark_text_px += 1;
                }
            }
        }
        assert!(dark_text_px > 40, "Expected rendered text glyph pixels, got {dark_text_px}");

        let code_bg = decoded.get_pixel(70, 210).0;
        assert!(code_bg[0] < 40 && code_bg[2] < 70, "Expected dark code block, got {code_bg:?}");

        let sticky = decoded.get_pixel(500, 100).0;
        assert!(
            sticky[0] > 240 && sticky[1] > 220 && sticky[2] < 180,
            "Expected yellow sticky note, got {sticky:?}"
        );
    }
}
