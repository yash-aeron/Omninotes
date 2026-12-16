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
}

struct PdfRenderRequest {
    key: PdfRenderKey,
}

/// Asynchronous PDF page rasterizer backed by the native Windows PDF engine (`Windows.Data.Pdf`).
pub struct PdfRenderWorker {
    tx: Sender<PdfRenderRequest>,
    rx: Receiver<RenderedPdfPage>,
    pending: HashSet<PdfRenderKey>,
    failed: HashSet<PdfRenderKey>,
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
            failed: HashSet::new(),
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
        if self.pending.contains(&key) || self.failed.contains(&key) {
            return;
        }
        self.pending.insert(key.clone());
        let _ = self.tx.send(PdfRenderRequest { key });
    }

    pub fn try_recv(&mut self) -> Option<RenderedPdfPage> {
        let item = self.rx.try_recv().ok()?;
        self.pending.remove(&item.key);
        if item.rgba.is_empty() {
            self.failed.insert(item.key.clone());
            return None;
        }
        Some(item)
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
        Win32::System::WinRT::{RoInitialize, RO_INIT_SINGLETHREADED},
    };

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
        unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
        }
        let cached = open_pdf_doc(path)?;
        render_doc_page(&cached.doc, page_index, width_px)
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
                        if lru.len() >= 4 {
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
                },
                Err(_) => RenderedPdfPage {
                    key,
                    width: 0,
                    height: 0,
                    rgba: Vec::new(),
                },
            };
            let _ = tx_res.send(msg);
        }
    }
}

#[cfg(windows)]
pub use win_pdf::render_pdf_page_sync;

#[cfg(not(windows))]
fn worker_loop(rx_req: Receiver<PdfRenderRequest>, tx_res: Sender<RenderedPdfPage>) {
    while let Ok(req) = rx_req.recv() {
        let _ = tx_res.send(RenderedPdfPage {
            key: req.key,
            width: 0,
            height: 0,
            rgba: Vec::new(),
        });
    }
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
}
