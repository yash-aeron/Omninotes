use std::io::Cursor;

use image::ImageEncoder;
use tiny_skia::{Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Stroke as SkiaStroke, Transform};

use crate::engine::ink::build_stroke_ribbon;
use crate::engine::security::MAX_RASTER_DIM;
use crate::model::{Page, PaperPattern, PenType};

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

    for layer in &page.layers {
        if !layer.visible {
            continue;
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
}
