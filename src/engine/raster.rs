use std::io::Cursor;

use base64::Engine as _;
use image::imageops::FilterType;
use image::ImageEncoder;
use tiny_skia::{
    Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke as SkiaStroke,
    Transform,
};

use crate::engine::ink::build_stroke_ribbon;
use crate::engine::pdf_render::render_pdf_page_sync;
use crate::engine::security::MAX_RASTER_DIM;
use crate::engine::storage::resolve_pdf_path;
use crate::model::{Page, PaperPattern, PenType};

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
}
