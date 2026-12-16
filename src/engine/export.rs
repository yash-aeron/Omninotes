use std::fmt::Write as _;

use base64::Engine as _;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};

use crate::engine::ink::{build_stroke_ribbon, stroke_to_svg_path};
use crate::engine::pdf_render::render_pdf_page_sync;
use crate::engine::raster::render_page_to_png;
use crate::engine::storage::resolve_pdf_path;
use crate::model::{Page, PaperPattern, PenType};

fn rgb_norm(c: [u8; 4]) -> (f32, f32, f32) {
    (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0)
}

fn hex_color(c: [u8; 4]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn sanitize_pdf_ascii(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c
            } else if c == '\n' || c == '\t' {
                ' '
            } else {
                '?'
            }
        })
        .collect()
}

/// Export one or more pages to a true multi-page vector PDF using `lopdf`.
pub fn export_notebook_to_pdf(pages: &[Page], _title: &str) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("No pages to export".to_string());
    }

    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let mono_font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Courier",
    });
    let resources_id = doc.add_object(dictionary! {
        "Font" => dictionary! {
            "F1" => font_id,
            "F2" => mono_font_id,
        },
    });

    let mut page_ids = Vec::with_capacity(pages.len());

    for page in pages {
        let w = page.width.max(200.0);
        let h = page.height.max(200.0);
        let palette = page.theme.palette();
        let mut ops: Vec<Operation> = Vec::new();

        // Background fill
        let (br, bg, bb) = rgb_norm(palette.bg);
        ops.push(Operation::new("rg", vec![br.into(), bg.into(), bb.into()]));
        ops.push(Operation::new("re", vec![0.0.into(), 0.0.into(), w.into(), h.into()]));
        ops.push(Operation::new("f", vec![]));

        // Embed rendered PDF backing page if available in managed cache
        let mut xobjects: Vec<(String, ObjectId)> = Vec::new();
        if let Some(ref pdf) = page.pdf_backing {
            if let Some(ref file) = pdf.pdf_file {
                if let Some(path) = resolve_pdf_path(file) {
                    if let Ok((iw, ih, rgba)) = render_pdf_page_sync(&path, pdf.page_index, 1400) {
                        let mut rgb = Vec::with_capacity((rgba.len() / 4) * 3);
                        for px in rgba.as_chunks::<4>().0 {
                            let a = px[3] as f32 / 255.0;
                            let inv = 1.0 - a;
                            rgb.push(((px[0] as f32 * a) + 255.0 * inv).round() as u8);
                            rgb.push(((px[1] as f32 * a) + 255.0 * inv).round() as u8);
                            rgb.push(((px[2] as f32 * a) + 255.0 * inv).round() as u8);
                        }
                        let mut jpg = Vec::new();
                        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88);
                        if enc
                            .encode(&rgb, iw as u32, ih as u32, image::ExtendedColorType::Rgb8)
                            .is_ok()
                        {
                            let xobj_id = doc.add_object(Stream::new(
                                dictionary! {
                                    "Type" => "XObject",
                                    "Subtype" => "Image",
                                    "Width" => iw as i64,
                                    "Height" => ih as i64,
                                    "ColorSpace" => "DeviceRGB",
                                    "BitsPerComponent" => 8,
                                    "Filter" => "DCTDecode",
                                },
                                jpg,
                            ));
                            xobjects.push(("Im0".to_string(), xobj_id));
                            ops.push(Operation::new("q", vec![]));
                            ops.push(Operation::new(
                                "cm",
                                vec![w.into(), 0.0.into(), 0.0.into(), h.into(), 0.0.into(), 0.0.into()],
                            ));
                            ops.push(Operation::new("Do", vec!["Im0".into()]));
                            ops.push(Operation::new("Q", vec![]));
                        }
                    }
                }
            }
        }

        // Embed pasted canvas images on visible layers
        for layer in &page.layers {
            if !layer.visible {
                continue;
            }
            for img_el in page.images.iter().filter(|i| i.layer_id == layer.id) {
                let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(&img_el.base64_data)
                else {
                    continue;
                };
                let Ok(dyn_img) = image::load_from_memory(&raw) else {
                    continue;
                };
                let rgba_img = dyn_img.to_rgba8();
                let iw = rgba_img.width();
                let ih = rgba_img.height();
                if iw == 0 || ih == 0 {
                    continue;
                }
                let mut rgb = Vec::with_capacity((iw * ih * 3) as usize);
                for px in rgba_img.as_raw().as_chunks::<4>().0 {
                    let a = px[3] as f32 / 255.0;
                    let inv = 1.0 - a;
                    rgb.push(((px[0] as f32 * a) + 255.0 * inv).round() as u8);
                    rgb.push(((px[1] as f32 * a) + 255.0 * inv).round() as u8);
                    rgb.push(((px[2] as f32 * a) + 255.0 * inv).round() as u8);
                }
                let mut jpg = Vec::new();
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 88);
                if enc
                    .encode(&rgb, iw, ih, image::ExtendedColorType::Rgb8)
                    .is_ok()
                {
                    let name = format!("Im{}", xobjects.len() + 1);
                    let xobj_id = doc.add_object(Stream::new(
                        dictionary! {
                            "Type" => "XObject",
                            "Subtype" => "Image",
                            "Width" => iw as i64,
                            "Height" => ih as i64,
                            "ColorSpace" => "DeviceRGB",
                            "BitsPerComponent" => 8,
                            "Filter" => "DCTDecode",
                        },
                        jpg,
                    ));
                    xobjects.push((name.clone(), xobj_id));
                    ops.push(Operation::new("q", vec![]));
                    ops.push(Operation::new(
                        "cm",
                        vec![
                            img_el.width.into(),
                            0.0.into(),
                            0.0.into(),
                            img_el.height.into(),
                            img_el.x.into(),
                            (h - img_el.y - img_el.height).into(),
                        ],
                    ));
                    ops.push(Operation::new("Do", vec![name.into()]));
                    ops.push(Operation::new("Q", vec![]));
                }
            }
        }

        // Template lines (PDF origin is bottom-left, so invert Y via h - y)
        let (lr, lg, lb) = rgb_norm(palette.line);
        let (ar, ag, ab) = rgb_norm(palette.accent);
        ops.push(Operation::new("RG", vec![lr.into(), lg.into(), lb.into()]));
        ops.push(Operation::new("w", vec![0.8.into()]));

        match page.pattern {
            PaperPattern::Ruled | PaperPattern::DailyJournal | PaperPattern::MeetingNotes => {
                let mut y = 96.0_f32;
                while y < h - 32.0 {
                    ops.push(Operation::new("m", vec![0.0.into(), (h - y).into()]));
                    ops.push(Operation::new("l", vec![w.into(), (h - y).into()]));
                    ops.push(Operation::new("S", vec![]));
                    y += 32.0;
                }
                if page.pattern == PaperPattern::Ruled {
                    ops.push(Operation::new("RG", vec![ar.into(), ag.into(), ab.into()]));
                    ops.push(Operation::new("m", vec![82.0.into(), 0.0.into()]));
                    ops.push(Operation::new("l", vec![82.0.into(), h.into()]));
                    ops.push(Operation::new("S", vec![]));
                }
            }
            PaperPattern::Grid => {
                let mut x = 28.0_f32;
                while x < w {
                    ops.push(Operation::new("m", vec![x.into(), 0.0.into()]));
                    ops.push(Operation::new("l", vec![x.into(), h.into()]));
                    ops.push(Operation::new("S", vec![]));
                    x += 28.0;
                }
                let mut y = 28.0_f32;
                while y < h {
                    ops.push(Operation::new("m", vec![0.0.into(), (h - y).into()]));
                    ops.push(Operation::new("l", vec![w.into(), (h - y).into()]));
                    ops.push(Operation::new("S", vec![]));
                    y += 28.0;
                }
            }
            PaperPattern::Cornell | PaperPattern::LectureNotes => {
                ops.push(Operation::new("RG", vec![ar.into(), ag.into(), ab.into()]));
                ops.push(Operation::new("m", vec![0.0.into(), (h - 100.0).into()]));
                ops.push(Operation::new("l", vec![w.into(), (h - 100.0).into()]));
                ops.push(Operation::new("S", vec![]));
                ops.push(Operation::new("m", vec![220.0.into(), (h - 100.0).into()]));
                ops.push(Operation::new("l", vec![220.0.into(), 180.0.into()]));
                ops.push(Operation::new("S", vec![]));
            }
            _ => {}
        }

        // Vector ink strokes
        for layer in &page.layers {
            if !layer.visible {
                continue;
            }
            for stroke in page.strokes.iter().filter(|s| s.layer_id == layer.id) {
                let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
                if ribbon.outline.len() < 3 {
                    continue;
                }
                let (sr, sg, sb) = rgb_norm(stroke.style.color);
                ops.push(Operation::new("rg", vec![sr.into(), sg.into(), sb.into()]));
                ops.push(Operation::new(
                    "m",
                    vec![ribbon.outline[0][0].into(), (h - ribbon.outline[0][1]).into()],
                ));
                for pt in &ribbon.outline[1..] {
                    ops.push(Operation::new(
                        "l",
                        vec![pt[0].into(), (h - pt[1]).into()],
                    ));
                }
                ops.push(Operation::new("h", vec![]));
                ops.push(Operation::new("f", vec![]));
            }
        }

        // Text blocks
        for tb in &page.text_blocks {
            let (tr, tg, tb_col) = rgb_norm(tb.color);
            let mut y_cursor = tb.y + tb.font_size;
            for line in tb.text.lines() {
                let clean = sanitize_pdf_ascii(line);
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("rg", vec![tr.into(), tg.into(), tb_col.into()]));
                ops.push(Operation::new("Tf", vec!["F1".into(), tb.font_size.into()]));
                ops.push(Operation::new("Td", vec![tb.x.into(), (h - y_cursor).into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal(clean)]));
                ops.push(Operation::new("ET", vec![]));
                y_cursor += tb.font_size * 1.35;
            }
        }

        // Code blocks
        for cb in &page.code_blocks {
            let (dr, dg, db) = rgb_norm(palette.default_ink);
            let mut y_cursor = cb.y + 18.0;
            for line in cb.code.lines() {
                let clean = sanitize_pdf_ascii(line);
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("rg", vec![dr.into(), dg.into(), db.into()]));
                ops.push(Operation::new("Tf", vec!["F2".into(), 11.0.into()]));
                ops.push(Operation::new("Td", vec![(cb.x + 8.0).into(), (h - y_cursor).into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal(clean)]));
                ops.push(Operation::new("ET", vec![]));
                y_cursor += 15.0;
            }
        }

        let content = Content { operations: ops };
        let encoded = content.encode().map_err(|e| format!("PDF content encode error: {e}"))?;
        let content_id = doc.add_object(Stream::new(dictionary! {}, encoded));
        let page_res_id = if !xobjects.is_empty() {
            let mut xdict = lopdf::Dictionary::new();
            for (name, id) in xobjects {
                xdict.set(name, id);
            }
            doc.add_object(dictionary! {
                "Font" => dictionary! {
                    "F1" => font_id,
                    "F2" => mono_font_id,
                },
                "XObject" => xdict,
            })
        } else {
            resources_id
        };

        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), w.into(), h.into()],
            "Contents" => content_id,
            "Resources" => page_res_id,
        });
        page_ids.push(page_id);
    }

    let kids: Vec<Object> = page_ids.iter().copied().map(Object::Reference).collect();
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => kids,
            "Count" => page_ids.len() as i64,
        }),
    );

    let catalog_id = doc.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    doc.trailer.set("Root", catalog_id);
    doc.compress();

    let mut out = Vec::new();
    doc.save_to(&mut out)
        .map_err(|e| format!("Failed to write PDF bytes: {e}"))?;
    Ok(out)
}

/// Export a single page as a standalone crisp vector SVG document.
pub fn export_page_to_svg(page: &Page) -> String {
    let palette = page.theme.palette();
    let w = page.width;
    let h = page.height;
    let bg = hex_color(palette.bg);
    let line = hex_color(palette.line);
    let accent = hex_color(palette.accent);

    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">"
    );
    let _ = writeln!(svg, "  <rect width=\"100%\" height=\"100%\" fill=\"{bg}\" />");

    match page.pattern {
        PaperPattern::Ruled | PaperPattern::DailyJournal | PaperPattern::MeetingNotes => {
            let mut y = 96.0_f32;
            while y < h - 32.0 {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"0\" y1=\"{y}\" x2=\"{w}\" y2=\"{y}\" stroke=\"{line}\" stroke-width=\"1\" />"
                );
                y += 32.0;
            }
            if page.pattern == PaperPattern::Ruled {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"82\" y1=\"0\" x2=\"82\" y2=\"{h}\" stroke=\"{accent}\" stroke-width=\"1.5\" />"
                );
            }
        }
        PaperPattern::Grid => {
            let mut x = 28.0_f32;
            while x < w {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"{x}\" y1=\"0\" x2=\"{x}\" y2=\"{h}\" stroke=\"{line}\" stroke-width=\"0.8\" />"
                );
                x += 28.0;
            }
            let mut y = 28.0_f32;
            while y < h {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"0\" y1=\"{y}\" x2=\"{w}\" y2=\"{y}\" stroke=\"{line}\" stroke-width=\"0.8\" />"
                );
                y += 28.0;
            }
        }
        _ => {}
    }

    for layer in &page.layers {
        if !layer.visible {
            continue;
        }
        for stroke in page.strokes.iter().filter(|s| s.layer_id == layer.id) {
            let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
            if ribbon.outline.is_empty() {
                continue;
            }
            let d = stroke_to_svg_path(&ribbon.outline);
            let fill = hex_color(stroke.style.color);
            let opacity = if stroke.style.pen_type == PenType::Highlighter {
                stroke.style.opacity * layer.opacity * 0.36
            } else {
                stroke.style.opacity * layer.opacity
            };
            let _ = writeln!(
                svg,
                "  <path d=\"{d}\" fill=\"{fill}\" fill-opacity=\"{opacity:.3}\" />"
            );
        }
    }

    for tb in &page.text_blocks {
        let fill = hex_color(tb.color);
        let escaped = xml_escape(&tb.text);
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"{}\" fill=\"{fill}\" font-size=\"{}\" font-family=\"sans-serif\">{escaped}</text>",
            tb.x,
            tb.y + tb.font_size,
            tb.font_size
        );
    }

    for cb in &page.code_blocks {
        let escaped = xml_escape(&cb.code);
        let _ = writeln!(
            svg,
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"#0f172a\" />",
            cb.x, cb.y, cb.width, cb.height
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"{}\" fill=\"#e2e8f0\" font-size=\"12\" font-family=\"monospace\">{escaped}</text>",
            cb.x + 12.0,
            cb.y + 24.0
        );
    }

    svg.push_str("</svg>\n");
    svg
}

pub fn export_page_to_markdown(page: &Page, notebook_title: &str) -> String {
    let mut md = String::new();
    let _ = writeln!(md, "# {}", page.title);
    let _ = writeln!(
        md,
        "**Notebook:** {} | **Template:** {} | **Theme:** {} | **Strokes:** {}",
        notebook_title,
        page.pattern.label(),
        page.theme.label(),
        page.strokes.len()
    );
    if !page.tags.is_empty() {
        let _ = writeln!(md, "**Tags:** {}", page.tags.join(", "));
    }
    md.push('\n');

    if let Some(ref tr) = page.ai_transcription {
        if !tr.trim().is_empty() {
            md.push_str("## AI Transcription & Notes\n\n");
            md.push_str(tr.trim());
            md.push_str("\n\n");
        }
    }

    if !page.text_blocks.is_empty() {
        md.push_str("## Typed Notes\n\n");
        for tb in &page.text_blocks {
            if !tb.text.trim().is_empty() {
                md.push_str(tb.text.trim());
                md.push_str("\n\n");
            }
        }
    }

    if !page.code_blocks.is_empty() {
        md.push_str("## Code Snippets\n\n");
        for cb in &page.code_blocks {
            let _ = writeln!(md, "```{}\n{}\n```\n", cb.language, cb.code.trim_end());
        }
    }

    if let Some(ref pdf) = page.pdf_backing {
        if !pdf.extracted_text.trim().is_empty() {
            let _ = writeln!(md, "## PDF Source ({} — Page {})\n\n{}", pdf.pdf_name, pdf.page_index + 1, pdf.extracted_text.trim());
        }
    }

    md
}

pub fn export_page_to_png(page: &Page, scale: f32) -> Result<Vec<u8>, String> {
    render_page_to_png(page, scale)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CodeBlock, PaperTheme, Point, Stroke, StrokeStyle, TextBlock};

    #[test]
    fn exports_svg_markdown_png_and_pdf() {
        let mut page = Page::new("Physics Notes", PaperPattern::Cornell, PaperTheme::White);
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![
                Point::new(100.0, 140.0, 0.5, 0),
                Point::new(220.0, 160.0, 0.8, 10),
            ],
            StrokeStyle::default(),
        ));
        page.text_blocks.push(TextBlock {
            id: "t1".into(),
            layer_id: "layer-2".into(),
            x: 240.0,
            y: 120.0,
            width: 240.0,
            height: 80.0,
            text: "F = m * a".into(),
            font_size: 16.0,
            color: [15, 23, 42, 255],
        });
        page.code_blocks.push(CodeBlock {
            id: "c1".into(),
            layer_id: "layer-2".into(),
            x: 240.0,
            y: 260.0,
            width: 300.0,
            height: 120.0,
            language: "rust".into(),
            code: "let force = mass * accel;".into(),
        });
        page.ai_transcription = Some("Newton's second law".into());

        let svg = export_page_to_svg(&page);
        assert!(svg.contains("<svg") && svg.contains("<path") && svg.contains("F = m * a"));

        let md = export_page_to_markdown(&page, "Science");
        assert!(md.contains("# Physics Notes"));
        assert!(md.contains("```rust"));
        assert!(md.contains("Newton's second law"));

        let png = export_page_to_png(&page, 0.5).unwrap();
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);

        let pdf = export_notebook_to_pdf(&[page], "Science").unwrap();
        let parsed = Document::load_mem(&pdf).unwrap();
        assert_eq!(parsed.get_pages().len(), 1);
    }

    #[test]
    fn exports_selected_subset_of_pages_to_valid_pdf() {
        let mut pages = Vec::new();
        for idx in 1..=4 {
            let mut p = Page::new(format!("Page {idx}"), PaperPattern::Blank, PaperTheme::White);
            p.text_blocks.push(TextBlock {
                id: format!("t-{idx}"),
                layer_id: "layer-2".into(),
                x: 60.0,
                y: 80.0,
                width: 240.0,
                height: 40.0,
                text: format!("MARKER_PAGE_{idx}"),
                font_size: 16.0,
                color: [16, 15, 15, 255],
            });
            pages.push(p);
        }
        let selected = [pages[0].clone(), pages[2].clone()];
        let pdf = export_notebook_to_pdf(&selected, "Selection").unwrap();
        let parsed = Document::load_mem(&pdf).unwrap();
        assert_eq!(parsed.get_pages().len(), 2);
        let p1_text = parsed.extract_text(&[1]).unwrap_or_default();
        let p2_text = parsed.extract_text(&[2]).unwrap_or_default();
        assert!(p1_text.contains("MARKER_PAGE_1"));
        assert!(p2_text.contains("MARKER_PAGE_3"));
    }
}
