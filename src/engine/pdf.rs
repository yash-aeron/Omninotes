use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use lopdf::{Document, ObjectId};

use crate::engine::pdf_render::inspect_pdf_page_sizes;
use crate::engine::security::{MAX_PDF_BYTES, MAX_PDF_PAGES};
use crate::engine::storage::{resolve_pdf_path, store_pdf_copy};
use crate::model::{Page, PaperPattern, PaperTheme, PdfOutlineEntry, PdfPageBacking};

const MAX_OUTLINE_ENTRIES: usize = 200;

fn pdf_string_to_rust(obj: &lopdf::Object) -> Option<String> {
    let bytes = obj.as_str().ok()?;
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect();
        Some(String::from_utf16_lossy(&u16s).trim().to_string())
    } else {
        Some(String::from_utf8_lossy(bytes).trim().to_string())
    }
}

fn resolve_dest_page_index(
    doc: &Document,
    dest_obj: &lopdf::Object,
    page_id_to_index: &HashMap<ObjectId, usize>,
) -> Option<usize> {
    let resolved = doc.dereference(dest_obj).ok()?.1;
    if let Ok(arr) = resolved.as_array() {
        if let Some(first) = arr.first() {
            if let Ok(id) = first.as_reference() {
                return page_id_to_index.get(&id).copied();
            }
        }
    }
    if let Ok(id) = resolved.as_reference() {
        return page_id_to_index.get(&id).copied();
    }
    None
}

fn walk_outline_node(
    doc: &Document,
    node_id: ObjectId,
    depth: u8,
    page_id_to_index: &HashMap<ObjectId, usize>,
    visited: &mut HashSet<ObjectId>,
    out: &mut Vec<PdfOutlineEntry>,
) {
    let mut cur = Some(node_id);
    while let Some(id) = cur {
        if out.len() >= MAX_OUTLINE_ENTRIES || !visited.insert(id) {
            return;
        }
        let Ok(dict) = doc.get_dictionary(id) else {
            return;
        };
        let title = dict
            .get(b"Title")
            .ok()
            .and_then(|o| doc.dereference(o).ok().map(|(_, v)| v))
            .and_then(pdf_string_to_rust)
            .unwrap_or_default();

        let page_index = dict
            .get(b"Dest")
            .ok()
            .and_then(|d| resolve_dest_page_index(doc, d, page_id_to_index))
            .or_else(|| {
                let action = dict.get(b"A").ok()?;
                let adict = doc.dereference(action).ok()?.1.as_dict().ok()?;
                if adict.get(b"S").ok().and_then(|s| s.as_name().ok()) != Some(b"GoTo") {
                    return None;
                }
                let d = adict.get(b"D").ok()?;
                resolve_dest_page_index(doc, d, page_id_to_index)
            });

        if !title.is_empty() {
            if let Some(pidx) = page_index {
                out.push(PdfOutlineEntry {
                    title,
                    page_index: pidx,
                    depth,
                });
            }
        }

        if depth < 4 {
            if let Ok(first_child) = dict.get(b"First").and_then(|o| o.as_reference()) {
                walk_outline_node(doc, first_child, depth + 1, page_id_to_index, visited, out);
            }
        }

        cur = dict.get(b"Next").and_then(|o| o.as_reference()).ok();
    }
}

/// Extract bounded, cycle-safe PDF `/Outlines` bookmarks as clickable TOC entries.
pub fn extract_pdf_outline(
    doc: &Document,
    page_id_to_index: &HashMap<ObjectId, usize>,
) -> Vec<PdfOutlineEntry> {
    let Ok(catalog) = doc.catalog() else {
        return Vec::new();
    };
    let Ok(outlines_ref) = catalog.get(b"Outlines").and_then(|o| o.as_reference()) else {
        return Vec::new();
    };
    let Ok(outlines_dict) = doc.get_dictionary(outlines_ref) else {
        return Vec::new();
    };
    let Ok(first_ref) = outlines_dict.get(b"First").and_then(|o| o.as_reference()) else {
        return Vec::new();
    };
    let mut visited = HashSet::new();
    let mut entries = Vec::new();
    walk_outline_node(doc, first_ref, 0, page_id_to_index, &mut visited, &mut entries);
    entries
}

fn parse_box_dims(doc: &Document, obj: &lopdf::Object) -> Option<(f32, f32)> {
    let resolved = doc.dereference(obj).ok()?.1;
    let arr = resolved.as_array().ok()?;
    if arr.len() != 4 {
        return None;
    }
    let to_f32 = |o: &lopdf::Object| -> Option<f32> {
        let val = doc.dereference(o).ok().map(|(_, inner)| inner).unwrap_or(o);
        val.as_f32()
            .ok()
            .or_else(|| val.as_i64().ok().map(|v| v as f32))
    };
    let (x0, y0, x1, y1) = (
        to_f32(&arr[0])?,
        to_f32(&arr[1])?,
        to_f32(&arr[2])?,
        to_f32(&arr[3])?,
    );
    let w = (x1 - x0).abs();
    let h = (y1 - y0).abs();
    if w > 10.0 && h > 10.0 {
        Some((w, h))
    } else {
        None
    }
}

fn extract_media_box(doc: &Document, page_id: lopdf::ObjectId) -> (f32, f32) {
    let default_dims = (612.0_f32, 792.0_f32);
    let mut found_dims: Option<(f32, f32)> = None;
    let mut found_rotate: Option<i64> = None;
    let mut cur_id = Some(page_id);

    for _depth in 0..16 {
        let Some(oid) = cur_id else { break };
        let Ok(dict) = doc.get_dictionary(oid) else { break };
        if found_dims.is_none() {
            if let Ok(obj) = dict.get(b"CropBox") {
                found_dims = parse_box_dims(doc, obj);
            }
            if found_dims.is_none() {
                if let Ok(obj) = dict.get(b"MediaBox") {
                    found_dims = parse_box_dims(doc, obj);
                }
            }
        }
        if found_rotate.is_none() {
            if let Ok(rot) = dict.get(b"Rotate") {
                let r = doc.dereference(rot).ok().map(|(_, inner)| inner).unwrap_or(rot);
                if let Ok(deg) = r.as_i64() {
                    found_rotate = Some(deg);
                }
            }
        }
        if found_dims.is_some() && found_rotate.is_some() {
            break;
        }
        cur_id = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }

    let (w, h) = found_dims.unwrap_or(default_dims);
    if matches!(found_rotate.map(|r| r.rem_euclid(180)), Some(90)) {
        (h, w)
    } else {
        (w, h)
    }
}

/// Clean noisy vertical token breaks emitted by `lopdf::extract_text` while keeping paragraphs.
pub fn clean_extracted_pdf_text(raw: &str) -> String {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let raw_lines: Vec<&str> = normalized.lines().collect();
    let mut blocks: Vec<String> = Vec::new();
    let mut prev_blank = false;

    for raw_line in raw_lines {
        let line = raw_line.trim();
        if line.is_empty() {
            prev_blank = true;
            continue;
        }
        if let Some(last) = blocks.last_mut() {
            let last_ends_sentence = last.ends_with(['.', '!', '?', ':', ';']);
            let last_ends_op = last.ends_with(['=', '+', '-', '*', '/', '(', '[']);
            let starts_op = line.starts_with(['=', '+', '-', '*', '/', ',', ')', ']', ':']);
            let is_fragment_pair = prev_blank
                && ((last_ends_op && line.len() <= 40)
                    || starts_op
                    || (!last_ends_sentence && last.len() <= 24 && line.len() <= 16));
            if is_fragment_pair {
                last.push(' ');
                last.push_str(line);
                prev_blank = false;
                continue;
            }
        }
        if !prev_blank {
            if let Some(last) = blocks.last_mut() {
                if last.len() <= 32 && line.len() <= 20 && !last.ends_with(['.', '!', '?']) {
                    last.push(' ');
                    last.push_str(line);
                    continue;
                }
            }
        }
        blocks.push(line.to_string());
        prev_blank = false;
    }

    blocks.join("\n\n")
}

/// Import a PDF from raw bytes into annotatable Omninotes pages via pure-Rust `lopdf`.
pub fn import_pdf_bytes_with_outline<F>(
    bytes: &[u8],
    pdf_name: &str,
    pdf_file: Option<String>,
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<(Vec<Page>, Vec<PdfOutlineEntry>), String>
where
    F: FnMut(usize, usize),
{
    if bytes.len() > MAX_PDF_BYTES {
        return Err(format!(
            "PDF exceeds maximum allowed size ({} MB)",
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }
    let doc = Document::load_mem(bytes).map_err(|e| format!("Failed to parse PDF: {e}"))?;
    let page_map = doc.get_pages();
    if page_map.is_empty() {
        return Err("PDF contains no pages".to_string());
    }
    if page_map.len() > MAX_PDF_PAGES {
        return Err(format!(
            "PDF has {} pages, exceeding safety cap of {MAX_PDF_PAGES}",
            page_map.len()
        ));
    }

    let mut pages = Vec::with_capacity(page_map.len());
    let mut page_id_to_index = HashMap::with_capacity(page_map.len());
    let total = page_map.len();
    for (idx, (&page_num, &page_id)) in page_map.iter().enumerate() {
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return Err("CANCELLED".to_string());
        }
        page_id_to_index.insert(page_id, idx);
        if idx % 10 == 0 || idx + 1 == total {
            on_progress(idx + 1, total);
        }
        let (orig_w, orig_h) = extract_media_box(&doc, page_id);
        let target_width = 820.0_f32;
        let aspect = (orig_h / orig_w.max(1.0)).clamp(0.4, 2.5);
        let target_height = (target_width * aspect).round();

        let raw_text = doc
            .extract_text(&[page_num])
            .unwrap_or_default()
            .trim()
            .to_string();
        let cleaned_text = clean_extracted_pdf_text(&raw_text);
        let extracted_text: String = cleaned_text.chars().take(6000).collect();

        let title = if total == 1 {
            pdf_name.to_string()
        } else {
            format!("{pdf_name} — Page {}", idx + 1)
        };

        let mut page = Page::new(title, PaperPattern::Blank, PaperTheme::White);
        page.width = target_width;
        page.height = target_height;
        page.pdf_backing = Some(PdfPageBacking {
            pdf_name: pdf_name.to_string(),
            pdf_file: pdf_file.clone(),
            page_index: idx,
            original_width: orig_w,
            original_height: orig_h,
            extracted_text: extracted_text.clone(),
        });
        if !extracted_text.is_empty() {
            page.ai_transcription = Some(extracted_text);
        }
        pages.push(page);
    }

    let outline = extract_pdf_outline(&doc, &page_id_to_index);
    Ok((pages, outline))
}

#[cfg(test)]
pub fn import_pdf_bytes_with_progress<F>(
    bytes: &[u8],
    pdf_name: &str,
    pdf_file: Option<String>,
    on_progress: F,
) -> Result<Vec<Page>, String>
where
    F: FnMut(usize, usize),
{
    import_pdf_bytes_with_outline(bytes, pdf_name, pdf_file, None, on_progress).map(|(p, _)| p)
}

#[cfg(test)]
pub fn import_pdf_bytes(bytes: &[u8], pdf_name: &str) -> Result<Vec<Page>, String> {
    import_pdf_bytes_with_progress(bytes, pdf_name, None, |_, _| {})
}

pub enum PdfImportUpdate {
    Progress {
        current: usize,
        total: usize,
        filename: String,
    },
    Cancelled,
    Finished {
        into_current_notebook: bool,
        title: String,
        outline: Vec<PdfOutlineEntry>,
        result: Result<Vec<Page>, String>,
    },
}

/// Background PDF book importer so multi-hundred-page books never block the UI thread.
pub struct PdfImportWorker {
    tx: Sender<PdfImportUpdate>,
    rx: Receiver<PdfImportUpdate>,
    cancel_flag: Arc<AtomicBool>,
}

impl Default for PdfImportWorker {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            cancel_flag: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl PdfImportWorker {
    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    pub fn start_import(&self, path: PathBuf, into_current_notebook: bool) {
        self.cancel_flag.store(false, Ordering::Relaxed);
        let cancel = Arc::clone(&self.cancel_flag);
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let title = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Imported PDF")
                .to_string();
            let _ = tx.send(PdfImportUpdate::Progress {
                current: 0,
                total: 1,
                filename: title.clone(),
            });

            let mut stored_file_for_cleanup: Option<String> = None;
            let result = (|| -> Result<(Vec<Page>, Vec<PdfOutlineEntry>), String> {
                let stored_pdf_file = store_pdf_copy(&path)?;
                stored_file_for_cleanup = Some(stored_pdf_file.clone());
                let resolved_path = resolve_pdf_path(&stored_pdf_file);
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("Could not read PDF file: {e}"))?;

                let (mut pages, outline) = match import_pdf_bytes_with_outline(
                    &bytes,
                    &title,
                    Some(stored_pdf_file.clone()),
                    Some(&cancel),
                    |cur, tot| {
                        let _ = tx.send(PdfImportUpdate::Progress {
                            current: cur,
                            total: tot,
                            filename: title.clone(),
                        });
                    },
                ) {
                    Ok(res) => res,
                    Err(err) if err == "CANCELLED" => return Err(err),
                    Err(lopdf_err) => {
                        if let Some(ref rp) = resolved_path {
                            let sizes = inspect_pdf_page_sizes(rp).map_err(|win_err| {
                                format!("{lopdf_err}; native renderer error: {win_err}")
                            })?;
                            let total = sizes.len();
                            if total == 0 {
                                return Err("PDF contains no pages".to_string());
                            }
                            if total > MAX_PDF_PAGES {
                                return Err(format!(
                                    "PDF has {total} pages, exceeding safety cap of {MAX_PDF_PAGES}"
                                ));
                            }
                            let mut fallback_pages = Vec::with_capacity(total);
                            for (idx, (orig_w, orig_h)) in sizes.into_iter().enumerate() {
                                if cancel.load(Ordering::Relaxed) {
                                    return Err("CANCELLED".to_string());
                                }
                                if idx % 10 == 0 || idx + 1 == total {
                                    let _ = tx.send(PdfImportUpdate::Progress {
                                        current: idx + 1,
                                        total,
                                        filename: title.clone(),
                                    });
                                }
                                let target_width = 820.0_f32;
                                let aspect = (orig_h / orig_w.max(1.0)).clamp(0.4, 2.5);
                                let target_height = (target_width * aspect).round();
                                let page_title = if total == 1 {
                                    title.clone()
                                } else {
                                    format!("{title} — Page {}", idx + 1)
                                };
                                let mut page =
                                    Page::new(page_title, PaperPattern::Blank, PaperTheme::White);
                                page.width = target_width;
                                page.height = target_height;
                                page.pdf_backing = Some(PdfPageBacking {
                                    pdf_name: title.clone(),
                                    pdf_file: Some(stored_pdf_file.clone()),
                                    page_index: idx,
                                    original_width: orig_w,
                                    original_height: orig_h,
                                    extracted_text: String::new(),
                                });
                                fallback_pages.push(page);
                            }
                            (fallback_pages, Vec::new())
                        } else {
                            return Err(lopdf_err);
                        }
                    }
                };

                if cancel.load(Ordering::Relaxed) {
                    return Err("CANCELLED".to_string());
                }

                if let Some(ref rp) = resolved_path {
                    if let Ok(sizes) = inspect_pdf_page_sizes(rp) {
                        if sizes.len() == pages.len() {
                            for (page, (orig_w, orig_h)) in pages.iter_mut().zip(sizes) {
                                let aspect = (orig_h / orig_w.max(1.0)).clamp(0.4, 2.5);
                                page.height = (page.width * aspect).round();
                                if let Some(ref mut backing) = page.pdf_backing {
                                    backing.original_width = orig_w;
                                    backing.original_height = orig_h;
                                }
                            }
                        }
                    }
                }

                Ok((pages, outline))
            })();

            match result {
                Err(ref e) if e == "CANCELLED" => {
                    if let Some(fname) = stored_file_for_cleanup {
                        if let Some(p) = resolve_pdf_path(&fname) {
                            let _ = std::fs::remove_file(p);
                        }
                    }
                    let _ = tx.send(PdfImportUpdate::Cancelled);
                }
                Ok((pages, outline)) => {
                    let _ = tx.send(PdfImportUpdate::Finished {
                        into_current_notebook,
                        title,
                        outline,
                        result: Ok(pages),
                    });
                }
                Err(err) => {
                    let _ = tx.send(PdfImportUpdate::Finished {
                        into_current_notebook,
                        title,
                        outline: Vec::new(),
                        result: Err(err),
                    });
                }
            }
        });
    }

    pub fn try_recv(&self) -> Option<PdfImportUpdate> {
        self.rx.try_recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::export::export_notebook_to_pdf;
    use crate::model::{Point, Stroke, StrokeStyle, TextBlock};

    #[test]
    fn round_trip_pdf_export_and_import() {
        let mut p1 = Page::new("Lecture 1", PaperPattern::Ruled, PaperTheme::White);
        p1.text_blocks.push(TextBlock {
            id: "tb-1".into(),
            layer_id: "layer-2".into(),
            x: 60.0,
            y: 80.0,
            width: 300.0,
            height: 60.0,
            text: "Rust Ownership Summary".into(),
            font_size: 16.0,
            color: [20, 20, 20, 255],
        });
        p1.strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(40.0, 200.0, 0.6, 0), Point::new(220.0, 220.0, 0.7, 10)],
            StrokeStyle::default(),
        ));

        let pdf_bytes = export_notebook_to_pdf(&[p1], "Test Notebook").expect("export PDF");
        assert!(pdf_bytes.starts_with(b"%PDF-"));

        let imported = import_pdf_bytes(&pdf_bytes, "RoundTrip").expect("import PDF");
        assert_eq!(imported.len(), 1);
        let backing = imported[0].pdf_backing.as_ref().expect("pdf backing");
        assert_eq!(backing.pdf_name, "RoundTrip");
        assert!(backing.extracted_text.contains("Rust Ownership Summary"));
    }

    #[test]
    fn supports_large_book_page_counts_above_legacy_200_limit() {
        const {
            assert!(MAX_PDF_PAGES >= 5_000);
            assert!(MAX_PDF_BYTES >= 512 * 1024 * 1024);
        }

        let pages: Vec<Page> = (1..=250)
            .map(|i| {
                let mut p = Page::new(format!("Chapter Page {i}"), PaperPattern::Blank, PaperTheme::White);
                p.text_blocks.push(TextBlock {
                    id: format!("tb-{i}"),
                    layer_id: "layer-2".into(),
                    x: 40.0,
                    y: 40.0,
                    width: 240.0,
                    height: 40.0,
                    text: format!("Book content page {i}"),
                    font_size: 14.0,
                    color: [20, 20, 20, 255],
                });
                p
            })
            .collect();

        let pdf_bytes = export_notebook_to_pdf(&pages, "Big Book").expect("export 250p book");
        let mut progress_hits = 0usize;
        let imported = import_pdf_bytes_with_progress(&pdf_bytes, "BigBook", None, |_, _| {
            progress_hits += 1;
        })
        .expect("import 250p book");
        assert_eq!(imported.len(), 250);
        assert!(progress_hits >= 25);
        assert!(imported[249]
            .pdf_backing
            .as_ref()
            .unwrap()
            .extracted_text
            .contains("Book content page 250"));
    }

    #[test]
    fn cleans_vertical_pdf_token_splits_while_preserving_paragraphs() {
        let noisy = "my_value\r\n\r\n=\r\n\r\n42\r\n\r\nFirst sentence.\r\n\r\nSecond paragraph has normal full prose.";
        let cleaned = clean_extracted_pdf_text(noisy);
        assert!(cleaned.contains("my_value = 42"), "got: {cleaned}");
        assert!(cleaned.contains("First sentence.\n\nSecond paragraph"), "got: {cleaned}");
    }

    #[test]
    fn import_cancel_flag_aborts_early_and_outlines_extract_cleanly() {
        let p = Page::new("Ch1", PaperPattern::Blank, PaperTheme::White);
        let pdf_bytes = export_notebook_to_pdf(&[p], "Cancel Test").expect("export");
        let cancel = AtomicBool::new(true);
        let err = import_pdf_bytes_with_outline(&pdf_bytes, "Test", None, Some(&cancel), |_, _| {})
            .unwrap_err();
        assert_eq!(err, "CANCELLED");

        let mut doc = Document::load_mem(&pdf_bytes).expect("load");
        let (&_num, &page_id) = doc.get_pages().iter().next().unwrap();
        let mut ch_dict = lopdf::Dictionary::new();
        ch_dict.set("Title", lopdf::Object::string_literal("Chapter 1"));
        ch_dict.set(
            "Dest",
            lopdf::Object::Array(vec![
                lopdf::Object::Reference(page_id),
                lopdf::Object::Name(b"Fit".to_vec()),
            ]),
        );
        let ch_id = doc.add_object(ch_dict);
        let mut outlines_dict = lopdf::Dictionary::new();
        outlines_dict.set("Type", lopdf::Object::Name(b"Outlines".to_vec()));
        outlines_dict.set("First", lopdf::Object::Reference(ch_id));
        outlines_dict.set("Last", lopdf::Object::Reference(ch_id));
        let outlines_id = doc.add_object(outlines_dict);
        let cat_id = doc.catalog().unwrap();
        let _ = cat_id;
        let root_ref = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
        doc.get_object_mut(root_ref)
            .unwrap()
            .as_dict_mut()
            .unwrap()
            .set("Outlines", outlines_id);
        let mut map = HashMap::new();
        map.insert(page_id, 0);
        let outline = extract_pdf_outline(&doc, &map);
        assert_eq!(outline.len(), 1);
        assert_eq!(outline[0].title, "Chapter 1");
        assert_eq!(outline[0].page_index, 0);
    }
}
