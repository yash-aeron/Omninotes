use std::fmt::Write as _;

use base64::Engine as _;
use lopdf::content::{Content, Operation};
use lopdf::{dictionary, Document, Object, ObjectId, Stream};

use crate::engine::ink::{build_stroke_ribbon, stroke_to_svg_path};
use crate::engine::pdf_render::render_pdf_page_sync;
use crate::engine::raster::render_page_to_png;
use crate::engine::storage::resolve_pdf_path;
use crate::model::{Page, PaperPattern, PenType, StickerKind};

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

fn image_mime(base64_data: &str) -> &'static str {
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(base64_data) else {
        return "image/png";
    };
    if raw.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if raw.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if raw.len() >= 12 && &raw[0..4] == b"RIFF" && &raw[8..12] == b"WEBP" {
        "image/webp"
    } else if raw.starts_with(b"GIF8") {
        "image/gif"
    } else {
        "image/png"
    }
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
        StickerKind::CheckBox => {
            format!("[{}] {text}", if checked { "x" } else { " " })
        }
        _ if kind.is_editable() => text.to_string(),
        StickerKind::Star => "*".to_string(),
        _ => kind.label().to_string(),
    }
}

fn pdf_line(ops: &mut Vec<Operation>, h: f32, x1: f32, y1: f32, x2: f32, y2: f32) {
    ops.push(Operation::new(
        "m",
        vec![x1.into(), (h - y1).into()],
    ));
    ops.push(Operation::new(
        "l",
        vec![x2.into(), (h - y2).into()],
    ));
    ops.push(Operation::new("S", vec![]));
}

fn pdf_dot(ops: &mut Vec<Operation>, h: f32, x: f32, y: f32, radius: f32) {
    ops.push(Operation::new(
        "re",
        vec![
            (x - radius).into(),
            (h - y - radius).into(),
            (radius * 2.0).into(),
            (radius * 2.0).into(),
        ],
    ));
    ops.push(Operation::new("f", vec![]));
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
        let visible_layers: std::collections::HashSet<&str> = page
            .layers
            .iter()
            .filter(|l| l.visible)
            .map(|l| l.id.as_str())
            .collect();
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
        ops.push(Operation::new("rg", vec![lr.into(), lg.into(), lb.into()]));
        ops.push(Operation::new("w", vec![0.8.into()]));

        match page.pattern {
            PaperPattern::Blank => {}
            PaperPattern::Ruled | PaperPattern::DailyJournal | PaperPattern::MeetingNotes => {
                let mut y = 96.0_f32;
                while y < h - 32.0 {
                    pdf_line(&mut ops, h, 0.0, y, w, y);
                    y += 32.0;
                }
                if page.pattern == PaperPattern::Ruled {
                    ops.push(Operation::new("RG", vec![ar.into(), ag.into(), ab.into()]));
                    ops.push(Operation::new("w", vec![1.5.into()]));
                    pdf_line(&mut ops, h, 82.0, 0.0, 82.0, h);
                    ops.push(Operation::new("RG", vec![lr.into(), lg.into(), lb.into()]));
                    ops.push(Operation::new("w", vec![0.8.into()]));
                }
            }
            PaperPattern::Grid => {
                let mut x = 28.0_f32;
                while x < w {
                    pdf_line(&mut ops, h, x, 0.0, x, h);
                    x += 28.0;
                }
                let mut y = 28.0_f32;
                while y < h {
                    pdf_line(&mut ops, h, 0.0, y, w, y);
                    y += 28.0;
                }
            }
            PaperPattern::Dotted => {
                let step = 28.0_f32;
                let mut y = step;
                while y < h {
                    let mut x = step;
                    while x < w {
                        pdf_dot(&mut ops, h, x, y, 1.4);
                        x += step;
                    }
                    y += step;
                }
            }
            PaperPattern::Cornell | PaperPattern::LectureNotes => {
                let header_y = 100.0_f32;
                let cue_x = 220.0_f32;
                let summary_y = h - 180.0_f32;
                ops.push(Operation::new("RG", vec![ar.into(), ag.into(), ab.into()]));
                ops.push(Operation::new("w", vec![1.5.into()]));
                pdf_line(&mut ops, h, 0.0, header_y, w, header_y);
                pdf_line(&mut ops, h, cue_x, header_y, cue_x, summary_y);
                pdf_line(&mut ops, h, 0.0, summary_y, w, summary_y);
                ops.push(Operation::new("RG", vec![lr.into(), lg.into(), lb.into()]));
                ops.push(Operation::new("w", vec![0.9.into()]));
                let mut y = header_y + 30.0;
                while y < summary_y - 8.0 {
                    pdf_line(&mut ops, h, cue_x + 8.0, y, w - 16.0, y);
                    y += 30.0;
                }
                ops.push(Operation::new("w", vec![0.8.into()]));
            }
            PaperPattern::CodeSplit => {
                let split_x = w * 0.46;
                ops.push(Operation::new("RG", vec![ar.into(), ag.into(), ab.into()]));
                ops.push(Operation::new("w", vec![1.5.into()]));
                pdf_line(&mut ops, h, split_x, 0.0, split_x, h);
                ops.push(Operation::new("RG", vec![lr.into(), lg.into(), lb.into()]));
                ops.push(Operation::new("w", vec![0.9.into()]));
                let mut y = 64.0_f32;
                while y < h - 24.0 {
                    pdf_line(&mut ops, h, 16.0, y, split_x - 16.0, y);
                    y += 30.0;
                }
                ops.push(Operation::new("w", vec![0.8.into()]));
            }
            PaperPattern::Music => {
                let mut staff_top = 80.0_f32;
                while staff_top + 60.0 < h {
                    for line_i in 0..5 {
                        let y = staff_top + (line_i as f32) * 10.0;
                        pdf_line(&mut ops, h, 44.0, y, w - 44.0, y);
                    }
                    staff_top += 96.0;
                }
            }
            PaperPattern::Isometric => {
                let step = 32.0_f32;
                let mut row = 0usize;
                let mut y = step;
                while y < h {
                    let offset = if row % 2 == 1 { step * 0.5 } else { 0.0 };
                    let mut x = step + offset;
                    while x < w {
                        pdf_dot(&mut ops, h, x, y, 1.3);
                        x += step;
                    }
                    y += step * 0.866;
                    row += 1;
                }
            }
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

        // Study tape strips on visible layers
        for tape in &page.tape_strips {
            if !visible_layers.contains(tape.layer_id.as_str()) {
                continue;
            }
            let (tr, tg, tb) = rgb_norm(tape.color);
            ops.push(Operation::new("rg", vec![tr.into(), tg.into(), tb.into()]));
            ops.push(Operation::new(
                "re",
                vec![
                    tape.x.into(),
                    (h - tape.y - tape.height).into(),
                    tape.width.into(),
                    tape.height.into(),
                ],
            ));
            if tape.revealed {
                ops.push(Operation::new("RG", vec![tr.into(), tg.into(), tb.into()]));
                ops.push(Operation::new("w", vec![1.5.into()]));
                ops.push(Operation::new("S", vec![]));
                ops.push(Operation::new("w", vec![0.8.into()]));
                ops.push(Operation::new("RG", vec![lr.into(), lg.into(), lb.into()]));
            } else {
                ops.push(Operation::new("f", vec![]));
                let label = sanitize_pdf_ascii("TAPE (Click to Reveal)");
                let approx_w = label.chars().count() as f32 * 10.0 * 0.5;
                let tx = (tape.x + (tape.width - approx_w) / 2.0).max(tape.x + 4.0);
                let ty = tape.y + tape.height / 2.0 + 3.5;
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("rg", vec![1.0.into(), 1.0.into(), 1.0.into()]));
                ops.push(Operation::new("Tf", vec!["F1".into(), 10.0.into()]));
                ops.push(Operation::new("Td", vec![tx.into(), (h - ty).into()]));
                ops.push(Operation::new("Tj", vec![Object::string_literal(label)]));
                ops.push(Operation::new("ET", vec![]));
            }
        }

        // Stickers and sticky notes on visible layers
        for st in &page.stickers {
            if !visible_layers.contains(st.layer_id.as_str()) {
                continue;
            }
            let (bg, fg) = sticker_colors(st.kind);
            let (br, bg_g, bb) = rgb_norm(bg);
            let (fr, fg_g, fb) = rgb_norm(fg);
            ops.push(Operation::new("rg", vec![br.into(), bg_g.into(), bb.into()]));
            ops.push(Operation::new(
                "re",
                vec![
                    st.x.into(),
                    (h - st.y - st.height).into(),
                    st.width.into(),
                    st.height.into(),
                ],
            ));
            ops.push(Operation::new("f", vec![]));
            let label = sanitize_pdf_ascii(&sticker_text(st.kind, &st.text, st.checked));
            if !label.is_empty() {
                ops.push(Operation::new("BT", vec![]));
                ops.push(Operation::new("rg", vec![fr.into(), fg_g.into(), fb.into()]));
                ops.push(Operation::new("Tf", vec!["F1".into(), 12.0.into()]));
                ops.push(Operation::new(
                    "Td",
                    vec![(st.x + 10.0).into(), (h - (st.y + 20.0)).into()],
                ));
                ops.push(Operation::new("Tj", vec![Object::string_literal(label)]));
                ops.push(Operation::new("ET", vec![]));
            }
        }

        // Text blocks on visible layers
        for tb in page
            .text_blocks
            .iter()
            .filter(|tb| visible_layers.contains(tb.layer_id.as_str()))
        {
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

        // Code blocks on visible layers
        for cb in page
            .code_blocks
            .iter()
            .filter(|cb| visible_layers.contains(cb.layer_id.as_str()))
        {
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

    let visible_layers: std::collections::HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| l.id.as_str())
        .collect();

    match page.pattern {
        PaperPattern::Blank => {}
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
        PaperPattern::Dotted => {
            let step = 28.0_f32;
            let mut y = step;
            while y < h {
                let mut x = step;
                while x < w {
                    let _ = writeln!(
                        svg,
                        "  <circle cx=\"{x}\" cy=\"{y}\" r=\"1.4\" fill=\"{line}\" />"
                    );
                    x += step;
                }
                y += step;
            }
        }
        PaperPattern::Cornell | PaperPattern::LectureNotes => {
            let header_y = 100.0_f32;
            let cue_x = 220.0_f32;
            let summary_y = h - 180.0_f32;
            let _ = writeln!(
                svg,
                "  <line x1=\"0\" y1=\"{header_y}\" x2=\"{w}\" y2=\"{header_y}\" stroke=\"{accent}\" stroke-width=\"1.5\" />"
            );
            let _ = writeln!(
                svg,
                "  <line x1=\"{cue_x}\" y1=\"{header_y}\" x2=\"{cue_x}\" y2=\"{summary_y}\" stroke=\"{accent}\" stroke-width=\"1.5\" />"
            );
            let _ = writeln!(
                svg,
                "  <line x1=\"0\" y1=\"{summary_y}\" x2=\"{w}\" y2=\"{summary_y}\" stroke=\"{accent}\" stroke-width=\"1.5\" />"
            );
            let mut y = header_y + 30.0;
            while y < summary_y - 8.0 {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{line}\" stroke-width=\"0.9\" />",
                    cue_x + 8.0,
                    w - 16.0
                );
                y += 30.0;
            }
        }
        PaperPattern::CodeSplit => {
            let split_x = w * 0.46;
            let _ = writeln!(
                svg,
                "  <line x1=\"{split_x}\" y1=\"0\" x2=\"{split_x}\" y2=\"{h}\" stroke=\"{accent}\" stroke-width=\"1.5\" />"
            );
            let mut y = 64.0_f32;
            while y < h - 24.0 {
                let _ = writeln!(
                    svg,
                    "  <line x1=\"16\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{line}\" stroke-width=\"0.9\" />",
                    split_x - 16.0
                );
                y += 30.0;
            }
        }
        PaperPattern::Music => {
            let mut staff_top = 80.0_f32;
            while staff_top + 60.0 < h {
                for line_i in 0..5 {
                    let y = staff_top + (line_i as f32) * 10.0;
                    let _ = writeln!(
                        svg,
                        "  <line x1=\"44\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{line}\" stroke-width=\"1\" />",
                        w - 44.0
                    );
                }
                staff_top += 96.0;
            }
        }
        PaperPattern::Isometric => {
            let step = 32.0_f32;
            let mut row = 0usize;
            let mut y = step;
            while y < h {
                let offset = if row % 2 == 1 { step * 0.5 } else { 0.0 };
                let mut x = step + offset;
                while x < w {
                    let _ = writeln!(
                        svg,
                        "  <circle cx=\"{x}\" cy=\"{y}\" r=\"1.3\" fill=\"{line}\" />"
                    );
                    x += step;
                }
                y += step * 0.866;
                row += 1;
            }
        }
    }

    for layer in &page.layers {
        if !layer.visible {
            continue;
        }
        for img_el in page.images.iter().filter(|i| i.layer_id == layer.id) {
            if img_el.base64_data.is_empty() {
                continue;
            }
            let mime = image_mime(&img_el.base64_data);
            let _ = writeln!(
                svg,
                "  <image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"data:{mime};base64,{}\" preserveAspectRatio=\"none\" opacity=\"{:.3}\" />",
                img_el.x,
                img_el.y,
                img_el.width,
                img_el.height,
                img_el.base64_data,
                layer.opacity.clamp(0.0, 1.0)
            );
        }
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

    for tape in &page.tape_strips {
        if !visible_layers.contains(tape.layer_id.as_str()) {
            continue;
        }
        let color = hex_color(tape.color);
        if tape.revealed {
            let _ = writeln!(
                svg,
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"4\" fill=\"{color}\" fill-opacity=\"0.13\" stroke=\"{color}\" stroke-width=\"1.5\" />",
                tape.x, tape.y, tape.width, tape.height
            );
        } else {
            let _ = writeln!(
                svg,
                "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"4\" fill=\"{color}\" fill-opacity=\"0.95\" />",
                tape.x, tape.y, tape.width, tape.height
            );
            let _ = writeln!(
                svg,
                "  <text x=\"{}\" y=\"{}\" fill=\"#ffffff\" font-size=\"10.5\" font-family=\"sans-serif\" text-anchor=\"middle\">TAPE (Click to Reveal)</text>",
                tape.x + tape.width / 2.0,
                tape.y + tape.height / 2.0 + 3.5
            );
        }
    }

    for st in &page.stickers {
        if !visible_layers.contains(st.layer_id.as_str()) {
            continue;
        }
        let (bg, fg) = sticker_colors(st.kind);
        let bg_hex = hex_color(bg);
        let fg_hex = hex_color(fg);
        let _ = writeln!(
            svg,
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"{bg_hex}\" stroke=\"#00000028\" stroke-width=\"1\" />",
            st.x, st.y, st.width, st.height
        );
        let label = sticker_text(st.kind, &st.text, st.checked);
        if !label.is_empty() {
            let escaped = xml_escape(&label);
            let lines: Vec<&str> = escaped.lines().collect();
            let line_count = lines.len().max(1);
            let first_y = st.y + (st.height - (line_count as f32 - 1.0) * 17.0) / 2.0 + 5.0;
            for (i, line) in lines.iter().enumerate() {
                let _ = writeln!(
                    svg,
                    "  <text x=\"{}\" y=\"{}\" fill=\"{fg_hex}\" font-size=\"12.5\" font-family=\"sans-serif\">{line}</text>",
                    st.x + 10.0,
                    first_y + i as f32 * 17.0
                );
            }
        }
    }

    for tb in page
        .text_blocks
        .iter()
        .filter(|tb| visible_layers.contains(tb.layer_id.as_str()))
    {
        let fill = hex_color(tb.color);
        let escaped = xml_escape(&tb.text);
        let line_h = tb.font_size * 1.32;
        let base_y = tb.y + tb.font_size;
        let _ = writeln!(
            svg,
            "  <text x=\"{}\" y=\"{base_y}\" fill=\"{fill}\" font-size=\"{}\" font-family=\"sans-serif\">",
            tb.x, tb.font_size
        );
        for (i, line) in escaped.split('\n').enumerate() {
            let dy = if i == 0 { 0.0 } else { line_h };
            let _ = writeln!(svg, "    <tspan x=\"{}\" dy=\"{dy:.2}\">{line}</tspan>", tb.x);
        }
        svg.push_str("  </text>\n");
    }

    for cb in page
        .code_blocks
        .iter()
        .filter(|cb| visible_layers.contains(cb.layer_id.as_str()))
    {
        let escaped = xml_escape(&cb.code);
        let _ = writeln!(
            svg,
            "  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"8\" fill=\"#0f172a\" />",
            cb.x, cb.y, cb.width, cb.height
        );
        let text_x = cb.x + 12.0;
        let _ = writeln!(
            svg,
            "  <text x=\"{text_x}\" y=\"{}\" fill=\"#e2e8f0\" font-size=\"12\" font-family=\"monospace\">",
            cb.y + 24.0
        );
        for (i, line) in escaped.split('\n').enumerate() {
            let dy = if i == 0 { 0.0 } else { 16.0 };
            let _ = writeln!(svg, "    <tspan x=\"{text_x}\" dy=\"{dy:.2}\">{line}</tspan>");
        }
        svg.push_str("  </text>\n");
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

    #[test]
    fn export_skips_hidden_layer_text_and_includes_svg_media_and_templates() {
        use crate::model::{ImageElement, StickerElement, TapeStrip};
        let mut page = Page::new("Hidden Layer Test", PaperPattern::Cornell, PaperTheme::White);
        page.layers[0].visible = false; // default layer-1 is hidden
        page.text_blocks.push(TextBlock {
            id: "t-hidden".into(),
            layer_id: "layer-1".into(),
            x: 40.0,
            y: 40.0,
            width: 200.0,
            height: 40.0,
            text: "SECRET_TYPED_TEXT".into(),
            font_size: 16.0,
            color: [15, 23, 42, 255],
        });
        page.code_blocks.push(CodeBlock {
            id: "c-hidden".into(),
            layer_id: "layer-1".into(),
            x: 40.0,
            y: 100.0,
            width: 200.0,
            height: 80.0,
            language: "rust".into(),
            code: "SECRET_TYPED_CODE".into(),
        });
        page.text_blocks.push(TextBlock {
            id: "t-visible".into(),
            layer_id: "layer-2".into(),
            x: 40.0,
            y: 300.0,
            width: 200.0,
            height: 40.0,
            text: "VISIBLE_NOTE".into(),
            font_size: 16.0,
            color: [15, 23, 42, 255],
        });
        page.images.push(ImageElement {
            id: "img-1".into(),
            layer_id: "layer-2".into(),
            x: 100.0,
            y: 400.0,
            width: 100.0,
            height: 100.0,
            base64_data: "iVBORw0KGgo=".into(),
            name: "dot.png".into(),
        });
        page.stickers.push(StickerElement {
            id: "st-1".into(),
            layer_id: "layer-2".into(),
            x: 300.0,
            y: 400.0,
            width: 190.0,
            height: 140.0,
            kind: StickerKind::StickyNoteYellow,
            text: "STICKY_NOTE".into(),
            checked: false,
        });
        page.tape_strips.push(TapeStrip {
            id: "tape-1".into(),
            layer_id: "layer-2".into(),
            x: 300.0,
            y: 600.0,
            width: 180.0,
            height: 32.0,
            color: [203, 213, 225, 255],
            revealed: false,
            label: String::new(),
        });

        let svg = export_page_to_svg(&page);
        assert!(!svg.contains("SECRET_TYPED_TEXT"), "hidden layer text leaked into SVG");
        assert!(!svg.contains("SECRET_TYPED_CODE"), "hidden layer code leaked into SVG");
        assert!(svg.contains("VISIBLE_NOTE"));
        assert!(
            svg.contains("href=\"data:image/png;base64,iVBORw0KGgo=\"")
                && svg.contains("opacity=\"1.000\""),
            "SVG image href and opacity attributes must not be swapped"
        );
        assert!(svg.contains("<tspan "), "SVG text/code should emit <tspan> lines");
        assert!(svg.contains("STICKY_NOTE"), "SVG should render stickers");
        assert!(svg.contains("TAPE (Click to Reveal)"), "SVG should render tape strips");
        assert!(svg.contains("y1=\"580\""), "Cornell summary line should be rendered");

        let pdf = export_notebook_to_pdf(&[page], "Hidden Layer").unwrap();
        let parsed = Document::load_mem(&pdf).unwrap();
        let text = parsed.extract_text(&[1]).unwrap_or_default();
        assert!(!text.contains("SECRET_TYPED_TEXT"), "hidden layer text leaked into PDF");
        assert!(!text.contains("SECRET_TYPED_CODE"), "hidden layer code leaked into PDF");
        assert!(text.contains("VISIBLE_NOTE"));
        assert!(text.contains("STICKY_NOTE"));
        assert!(text.contains("TAPE (Click to Reveal)"));
    }
}
