use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};

use crate::engine::storage::resolve_pdf_path;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PdfRenderKey {
    pub pdf_file: String,
    pub page_index: usize,
    pub width_px: u32,
}

pub struct RenderedPdfPage {
    pub key: PdfRenderKey,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub error: Option<String>,
}

struct PdfRenderRequest {
    key: PdfRenderKey,
}

/// Asynchronous PDF page rasterizer backed by the native Windows PDF engine (`Windows.Data.Pdf`).
pub struct PdfRenderWorker {
    tx: Sender<PdfRenderRequest>,
    rx: Receiver<RenderedPdfPage>,
    pending: HashSet<PdfRenderKey>,
    failed: HashMap<PdfRenderKey, String>,
}

impl Default for PdfRenderWorker {
    fn default() -> Self {
        let (tx_req, rx_req) = mpsc::channel::<PdfRenderRequest>();
        let (tx_res, rx_res) = mpsc::channel::<RenderedPdfPage>();

        std::thread::spawn(move || {
            worker_loop(rx_req, tx_res);
        });

        Self {
            tx: tx_req,
            rx: rx_res,
            pending: HashSet::new(),
            failed: HashMap::new(),
        }
    }
}

impl PdfRenderWorker {
    pub fn request_page(&mut self, pdf_file: String, page_index: usize, width_px: u32) {
        let key = PdfRenderKey {
            pdf_file,
            page_index,
            width_px,
        };
        if self.pending.contains(&key) || self.failed.contains_key(&key) {
            return;
        }
        self.pending.insert(key.clone());
        let _ = self.tx.send(PdfRenderRequest { key });
    }

    pub fn try_recv(&mut self) -> Option<RenderedPdfPage> {
        let item = self.rx.try_recv().ok()?;
        self.pending.remove(&item.key);
        if item.error.is_some() || item.rgba.is_empty() {
            let err = item
                .error
                .unwrap_or_else(|| "Rendered page was empty".to_string());
            self.failed.insert(item.key, err);
            return None;
        }
        Some(item)
    }

    pub fn error_for(&self, pdf_file: &str, page_index: usize, width_px: u32) -> Option<&str> {
        let key = PdfRenderKey {
            pdf_file: pdf_file.to_string(),
            page_index,
            width_px,
        };
        self.failed.get(&key).map(|s| s.as_str())
    }

    pub fn clear_file(&mut self, pdf_file: &str) {
        self.pending.retain(|k| k.pdf_file != pdf_file);
        self.failed.retain(|k, _| k.pdf_file != pdf_file);
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }
}

#[cfg(windows)]
mod win_pdf {
    use super::*;
    use windows::{
        Data::Pdf::{PdfDocument, PdfPageRenderOptions},
        Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
        Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_SINGLETHREADED},
    };

    struct RoScope(bool);
    impl RoScope {
        fn enter() -> Self {
            let ok = unsafe { RoInitialize(RO_INIT_SINGLETHREADED).is_ok() };
            Self(ok)
        }
    }
    impl Drop for RoScope {
        fn drop(&mut self) {
            if self.0 {
                unsafe {
                    RoUninitialize();
                }
            }
        }
    }

    pub(super) struct CachedPdfDoc {
        _stream: InMemoryRandomAccessStream,
        doc: PdfDocument,
    }

    pub(super) fn open_pdf_doc(path: &Path) -> Result<CachedPdfDoc, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("Failed reading PDF file: {e}"))?;
        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
        let out = stream
            .GetOutputStreamAt(0)
            .map_err(|e| format!("GetOutputStreamAt failed: {e}"))?;
        let writer = DataWriter::CreateDataWriter(&out)
            .map_err(|e| format!("DataWriter failed: {e}"))?;
        writer
            .WriteBytes(&bytes)
            .map_err(|e| format!("WriteBytes failed: {e}"))?;
        writer
            .StoreAsync()
            .map_err(|e| format!("StoreAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("StoreAsync wait failed: {e}"))?;
        drop(bytes);
        let _ = writer.DetachStream();
        stream
            .Seek(0)
            .map_err(|e| format!("Stream seek failed: {e}"))?;
        let doc = PdfDocument::LoadFromStreamAsync(&stream)
            .map_err(|e| format!("LoadFromStreamAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("PdfDocument load failed: {e}"))?;
        Ok(CachedPdfDoc {
            _stream: stream,
            doc,
        })
    }

    pub(super) fn render_doc_page(
        doc: &PdfDocument,
        page_index: usize,
        width_px: u32,
    ) -> Result<(usize, usize, Vec<u8>), String> {
        let count = doc
            .PageCount()
            .map_err(|e| format!("PageCount failed: {e}"))?;
        if (page_index as u32) >= count {
            return Err(format!("PDF page index {page_index} out of bounds ({count})"));
        }
        let page = doc
            .GetPage(page_index as u32)
            .map_err(|e| format!("GetPage failed: {e}"))?;
        let size = page.Size().map_err(|e| format!("Page Size failed: {e}"))?;
        let w = width_px.clamp(64, 2400);
        let aspect = (size.Height / size.Width.max(1.0)).clamp(0.3, 3.0);
        let h = ((w as f32) * aspect).round().clamp(64.0, 4000.0) as u32;

        let opts = PdfPageRenderOptions::new().map_err(|e| format!("RenderOptions failed: {e}"))?;
        let _ = opts.SetIsIgnoringHighContrast(true);
        opts.SetDestinationWidth(w)
            .map_err(|e| format!("SetDestinationWidth failed: {e}"))?;
        opts.SetDestinationHeight(h)
            .map_err(|e| format!("SetDestinationHeight failed: {e}"))?;

        let stream = InMemoryRandomAccessStream::new()
            .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
        page.RenderWithOptionsToStreamAsync(&stream, &opts)
            .map_err(|e| format!("RenderWithOptionsToStreamAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("PDF render wait failed: {e}"))?;

        let stream_size = stream
            .Size()
            .map_err(|e| format!("Stream Size failed: {e}"))? as usize;
        if stream_size == 0 || stream_size > 64 * 1024 * 1024 {
            return Err("Invalid rendered PDF stream size".to_string());
        }
        let input = stream
            .GetInputStreamAt(0)
            .map_err(|e| format!("GetInputStreamAt failed: {e}"))?;
        let reader =
            DataReader::CreateDataReader(&input).map_err(|e| format!("DataReader failed: {e}"))?;
        reader
            .LoadAsync(stream_size as u32)
            .map_err(|e| format!("DataReader LoadAsync failed: {e}"))?
            .get()
            .map_err(|e| format!("DataReader wait failed: {e}"))?;

        let mut encoded = vec![0u8; stream_size];
        reader
            .ReadBytes(&mut encoded)
            .map_err(|e| format!("ReadBytes failed: {e}"))?;

        let img = image::load_from_memory(&encoded)
            .map_err(|e| format!("Image decode failed: {e}"))?
            .to_rgba8();
        Ok((img.width() as usize, img.height() as usize, img.into_raw()))
    }

    pub fn render_pdf_page_sync(
        path: &Path,
        page_index: usize,
        width_px: u32,
    ) -> Result<(usize, usize, Vec<u8>), String> {
        let _ro = RoScope::enter();
        let cached = open_pdf_doc(path)?;
        render_doc_page(&cached.doc, page_index, width_px)
    }

    pub fn inspect_pdf_page_sizes(path: &Path) -> Result<Vec<(f32, f32)>, String> {
        let _ro = RoScope::enter();
        let cached = open_pdf_doc(path)?;
        let count = cached
            .doc
            .PageCount()
            .map_err(|e| format!("PageCount failed: {e}"))?;
        let mut sizes = Vec::with_capacity(count as usize);
        for i in 0..count {
            let page = cached
                .doc
                .GetPage(i)
                .map_err(|e| format!("GetPage {i} failed: {e}"))?;
            let size = page
                .Size()
                .map_err(|e| format!("Page Size {i} failed: {e}"))?;
            // Windows.Data.Pdf reports Page.Size() in 96-DPI DIPs; scale back to 72-DPI PDF points.
            let w_pts = (size.Width * 72.0 / 96.0).max(10.0);
            let h_pts = (size.Height * 72.0 / 96.0).max(10.0);
            sizes.push((w_pts, h_pts));
        }
        Ok(sizes)
    }

    pub(super) fn worker_loop(rx_req: Receiver<PdfRenderRequest>, tx_res: Sender<RenderedPdfPage>) {
        unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        }
        let mut open_docs: HashMap<String, CachedPdfDoc> = HashMap::new();
        let mut lru: Vec<String> = Vec::new();

        while let Ok(req) = rx_req.recv() {
            let key = req.key;
            let outcome = if let Some(cached) = open_docs.get(&key.pdf_file) {
                render_doc_page(&cached.doc, key.page_index, key.width_px)
            } else if let Some(path) = resolve_pdf_path(&key.pdf_file) {
                match open_pdf_doc(&path) {
                    Ok(cached) => {
                        if lru.len() >= 2 {
                            if let Some(oldest) = lru.first().cloned() {
                                lru.remove(0);
                                open_docs.remove(&oldest);
                            }
                        }
                        lru.push(key.pdf_file.clone());
                        let res = render_doc_page(&cached.doc, key.page_index, key.width_px);
                        open_docs.insert(key.pdf_file.clone(), cached);
                        res
                    }
                    Err(e) => Err(e),
                }
            } else {
                Err("PDF file missing from local cache".to_string())
            };

            let msg = match outcome {
                Ok((width, height, rgba)) => RenderedPdfPage {
                    key,
                    width,
                    height,
                    rgba,
                    error: None,
                },
                Err(e) => RenderedPdfPage {
                    key,
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                    error: Some(e),
                },
            };
            let _ = tx_res.send(msg);
        }
    }
}

#[cfg(windows)]
pub use win_pdf::{inspect_pdf_page_sizes, render_pdf_page_sync};

#[cfg(not(windows))]
fn worker_loop(rx_req: Receiver<PdfRenderRequest>, tx_res: Sender<RenderedPdfPage>) {
    while let Ok(req) = rx_req.recv() {
        let _ = tx_res.send(RenderedPdfPage {
            key: req.key,
            width: 0,
            height: 0,
            rgba: Vec::new(),
            error: Some("Native PDF rendering requires Windows WinRT".to_string()),
        });
    }
}

#[cfg(not(windows))]
pub fn inspect_pdf_page_sizes(_path: &Path) -> Result<Vec<(f32, f32)>, String> {
    Err("Native PDF rendering requires Windows WinRT".to_string())
}

#[cfg(not(windows))]
pub fn render_pdf_page_sync(
    _path: &Path,
    _page_index: usize,
    _width_px: u32,
) -> Result<(usize, usize, Vec<u8>), String> {
    Err("Native PDF rendering requires Windows WinRT".to_string())
}

#[cfg(windows)]
use win_pdf::worker_loop;

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::engine::export::export_notebook_to_pdf;
    use crate::model::{Page, PaperPattern, PaperTheme, Point, Stroke, StrokeStyle, TextBlock};
    use uuid::Uuid;

    #[test]
    fn renders_real_pdf_page_to_non_blank_rgba_pixels() {
        let mut page = Page::new("Render Test", PaperPattern::Blank, PaperTheme::White);
        page.text_blocks.push(TextBlock {
            id: "tb-render".into(),
            layer_id: "layer-2".into(),
            x: 80.0,
            y: 120.0,
            width: 300.0,
            height: 60.0,
            text: "Omninotes Native PDF Render Check".into(),
            font_size: 20.0,
            color: [16, 15, 15, 255],
        });
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![
                Point::new(80.0, 260.0, 0.8, 0),
                Point::new(420.0, 320.0, 0.9, 10),
            ],
            StrokeStyle::default(),
        ));

        let bytes = export_notebook_to_pdf(&[page], "PDF Render Verification").expect("export PDF");
        let tmp_path =
            std::env::temp_dir().join(format!("omninotes_render_test_{}.pdf", Uuid::new_v4()));
        std::fs::write(&tmp_path, &bytes).expect("write test pdf");

        let (w, h, rgba) =
            render_pdf_page_sync(&tmp_path, 0, 600).expect("WinRT PDF render");
        let _ = std::fs::remove_file(&tmp_path);

        assert_eq!(w, 600);
        assert!(h > 400);
        assert_eq!(rgba.len(), w * h * 4);
        // Must contain dark/colored ink/text pixels, NOT blank white!
        let non_white_pixels = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 240 || px[1] < 240 || px[2] < 240)
            .count();
        assert!(
            non_white_pixels > 500,
            "Rendered PDF was nearly blank (only {non_white_pixels} non-white pixels)"
        );
    }

    #[test]
    fn renders_pdf_with_embedded_jpeg_and_flate_images() {
        use image::ExtendedColorType;
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Document, Object, Stream};

        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });

        // 1. Embedded JPEG image XObject (crimson & cobalt halves, 64x64)
        let mut jpg_rgb = Vec::with_capacity(64 * 64 * 3);
        for _y in 0..64 {
            for x in 0..64 {
                if x < 32 {
                    jpg_rgb.extend_from_slice(&[210, 30, 30]);
                } else {
                    jpg_rgb.extend_from_slice(&[30, 90, 210]);
                }
            }
        }
        let mut jpg_bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg_bytes, 95)
            .encode(&jpg_rgb, 64, 64, ExtendedColorType::Rgb8)
            .expect("encode jpeg");
        let jpg_xobj = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 64i64,
                "Height" => 64i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
                "Filter" => "DCTDecode",
            },
            jpg_bytes,
        ));

        // 2. Embedded raw/Flate-compressible RGB image XObject (vivid green, 48x48)
        let mut rgb_raw = Vec::with_capacity(48 * 48 * 3);
        for _ in 0..(48 * 48) {
            rgb_raw.extend_from_slice(&[24, 175, 72]);
        }
        let mut rgb_stream = Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "Width" => 48i64,
                "Height" => 48i64,
                "ColorSpace" => "DeviceRGB",
                "BitsPerComponent" => 8,
            },
            rgb_raw,
        );
        let _ = rgb_stream.compress();
        let rgb_xobj = doc.add_object(rgb_stream);

        // Place JPEG at top-left (x=40..240, y=540..740 on 600x800 page -> top y=60..260)
        // Place Green Flate image at top-right (x=340..540, y=540..740 -> top y=60..260)
        let ops = vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![200.0.into(), 0.0.into(), 0.0.into(), 200.0.into(), 40.0.into(), 540.0.into()],
            ),
            Operation::new("Do", vec!["ImJpg".into()]),
            Operation::new("Q", vec![]),
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![200.0.into(), 0.0.into(), 0.0.into(), 200.0.into(), 340.0.into(), 540.0.into()],
            ),
            Operation::new("Do", vec!["ImRgb".into()]),
            Operation::new("Q", vec![]),
            Operation::new("BT", vec![]),
            Operation::new("Tf", vec!["F1".into(), 18.0.into()]),
            Operation::new("Td", vec![40.0.into(), 460.0.into()]),
            Operation::new("Tj", vec![Object::string_literal("Embedded Images Check")]),
            Operation::new("ET", vec![]),
        ];
        let content_bytes = Content { operations: ops }.encode().expect("encode content");
        let content_id = doc.add_object(Stream::new(dictionary! {}, content_bytes));
        let res_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
            "XObject" => dictionary! { "ImJpg" => jpg_xobj, "ImRgb" => rgb_xobj },
        });
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.0.into(), 0.0.into(), 600.0.into(), 800.0.into()],
            "Contents" => content_id,
            "Resources" => res_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => vec![Object::Reference(page_id)],
                "Count" => 1i64,
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);

        let mut pdf_bytes = Vec::new();
        doc.save_to(&mut pdf_bytes).expect("save pdf");

        let tmp_path =
            std::env::temp_dir().join(format!("omninotes_img_pdf_{}.pdf", Uuid::new_v4()));
        std::fs::write(&tmp_path, &pdf_bytes).expect("write pdf");
        let sizes = inspect_pdf_page_sizes(&tmp_path).expect("inspect sizes");
        assert_eq!(sizes.len(), 1);
        assert!((sizes[0].0 - 600.0).abs() < 2.0, "unexpected width {:?}", sizes[0]);
        assert!((sizes[0].1 - 800.0).abs() < 2.0, "unexpected height {:?}", sizes[0]);

        let (w, h, rgba) = render_pdf_page_sync(&tmp_path, 0, 600).expect("render image pdf");
        let _ = std::fs::remove_file(&tmp_path);

        let px_at = |x: usize, y: usize| -> [u8; 4] {
            let idx = (y * w + x) * 4;
            [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
        };
        assert_eq!(w, 600);
        assert_eq!(h, 800);
        // Crimson left half of JPEG (x ~ 90, y ~ 160)
        let red_px = px_at(90, 160);
        assert!(red_px[0] > 160 && red_px[1] < 80, "Expected red JPEG px, got {red_px:?}");
        // Cobalt right half of JPEG (x ~ 190, y ~ 160)
        let blue_px = px_at(190, 160);
        assert!(blue_px[2] > 160 && blue_px[0] < 80, "Expected blue JPEG px, got {blue_px:?}");
        // Green Flate RGB image (x ~ 440, y ~ 160)
        let green_px = px_at(440, 160);
        assert!(green_px[1] > 140 && green_px[0] < 80, "Expected green RGB px, got {green_px:?}");
    }
}
