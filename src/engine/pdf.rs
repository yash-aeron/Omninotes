use std::path::Path;

use lopdf::Document;

use crate::engine::security::{MAX_PDF_BYTES, MAX_PDF_PAGES};
use crate::model::{Page, PaperPattern, PaperTheme, PdfPageBacking};

fn extract_media_box(doc: &Document, page_id: lopdf::ObjectId) -> (f32, f32) {
    let default_dims = (612.0_f32, 792.0_f32);
    let Ok(page_dict) = doc.get_dictionary(page_id) else {
        return default_dims;
    };
    let Ok(obj) = page_dict.get(b"MediaBox") else {
        return default_dims;
    };
    let Ok(arr) = obj.as_array() else {
        return default_dims;
    };
    if arr.len() != 4 {
        return default_dims;
    }
    let to_f32 = |o: &lopdf::Object| -> Option<f32> {
        o.as_f32()
            .ok()
            .or_else(|| o.as_i64().ok().map(|v| v as f32))
    };
    if let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
        to_f32(&arr[0]),
        to_f32(&arr[1]),
        to_f32(&arr[2]),
        to_f32(&arr[3]),
    ) {
        let w = (x1 - x0).abs();
        let h = (y1 - y0).abs();
        if w > 10.0 && h > 10.0 {
            return (w, h);
        }
    }
    default_dims
}

/// Import a PDF from raw bytes into annotatable Omninotes pages via pure-Rust `lopdf`.
pub fn import_pdf_bytes(bytes: &[u8], pdf_name: &str) -> Result<Vec<Page>, String> {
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
    let total = page_map.len();
    for (idx, (&page_num, &page_id)) in page_map.iter().enumerate() {
        let (orig_w, orig_h) = extract_media_box(&doc, page_id);
        let target_width = 820.0_f32;
        let aspect = (orig_h / orig_w.max(1.0)).clamp(0.4, 2.5);
        let target_height = (target_width * aspect).round();

        let extracted_text = doc
            .extract_text(&[page_num])
            .unwrap_or_default()
            .trim()
            .to_string();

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

    Ok(pages)
}

pub fn import_pdf_file(path: &Path) -> Result<Vec<Page>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Could not stat PDF file: {e}"))?;
    if meta.len() > MAX_PDF_BYTES as u64 {
        return Err(format!(
            "PDF exceeds maximum allowed size ({} MB)",
            MAX_PDF_BYTES / (1024 * 1024)
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read PDF file: {e}"))?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Imported PDF");
    import_pdf_bytes(&bytes, name)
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
}
