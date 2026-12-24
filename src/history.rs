use std::collections::HashMap;
use std::sync::Arc;

use crate::model::{
    CanvasLayer, CodeBlock, ImageElement, Page, StickerElement, Stroke, TapeStrip, TextBlock,
};

const MAX_HISTORY_PER_PAGE: usize = 100;

/// Snapshot representation of `ImageElement` that shares base64 payloads via `Arc<String>`
/// so repeated undo snapshots on image-heavy pages don't duplicate multi-MB buffers.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSnapshot {
    pub id: String,
    pub layer_id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub base64_data: Arc<String>,
    pub name: String,
}

impl ImageSnapshot {
    fn from_image(img: &ImageElement, prev_images: &[ImageSnapshot]) -> Self {
        let base64_data = prev_images
            .iter()
            .find(|p| p.id == img.id && *p.base64_data == img.base64_data)
            .map(|p| Arc::clone(&p.base64_data))
            .unwrap_or_else(|| Arc::new(img.base64_data.clone()));
        Self {
            id: img.id.clone(),
            layer_id: img.layer_id.clone(),
            x: img.x,
            y: img.y,
            width: img.width,
            height: img.height,
            base64_data,
            name: img.name.clone(),
        }
    }

    fn to_image(&self) -> ImageElement {
        ImageElement {
            id: self.id.clone(),
            layer_id: self.layer_id.clone(),
            x: self.x,
            y: self.y,
            width: self.width,
            height: self.height,
            base64_data: (*self.base64_data).clone(),
            name: self.name.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageContentState {
    pub strokes: Vec<Stroke>,
    pub text_blocks: Vec<TextBlock>,
    pub code_blocks: Vec<CodeBlock>,
    pub images: Vec<ImageSnapshot>,
    pub tape_strips: Vec<TapeStrip>,
    pub stickers: Vec<StickerElement>,
    pub layers: Vec<CanvasLayer>,
    pub active_layer_id: String,
}

impl PageContentState {
    pub fn capture(page: &Page) -> Self {
        Self::capture_with_hint(page, &[])
    }

    fn capture_with_hint(page: &Page, prev_images: &[ImageSnapshot]) -> Self {
        Self {
            strokes: page.strokes.clone(),
            text_blocks: page.text_blocks.clone(),
            code_blocks: page.code_blocks.clone(),
            images: page
                .images
                .iter()
                .map(|img| ImageSnapshot::from_image(img, prev_images))
                .collect(),
            tape_strips: page.tape_strips.clone(),
            stickers: page.stickers.clone(),
            layers: page.layers.clone(),
            active_layer_id: page.active_layer_id.clone(),
        }
    }

    pub fn apply_to(&self, page: &mut Page) {
        page.strokes = self.strokes.clone();
        page.text_blocks = self.text_blocks.clone();
        page.code_blocks = self.code_blocks.clone();
        page.images = self.images.iter().map(ImageSnapshot::to_image).collect();
        page.tape_strips = self.tape_strips.clone();
        page.stickers = self.stickers.clone();
        page.layers = self.layers.clone();
        page.active_layer_id = self.active_layer_id.clone();
        page.touch();
    }
}

#[derive(Debug, Default)]
struct PageStacks {
    undo_stack: Vec<PageContentState>,
    redo_stack: Vec<PageContentState>,
}

#[derive(Debug, Default)]
pub struct PageHistory {
    pages: HashMap<String, PageStacks>,
}

impl PageHistory {
    pub fn push(&mut self, page_id: &str, mut state_before: PageContentState) {
        let entry = self.pages.entry(page_id.to_string()).or_default();
        if let Some(prev) = entry.undo_stack.last() {
            // Re-intern identical image payloads to avoid accumulating duplicate Arcs.
            for img in &mut state_before.images {
                if let Some(existing) = prev
                    .images
                    .iter()
                    .find(|p| p.id == img.id && *p.base64_data == *img.base64_data)
                {
                    img.base64_data = Arc::clone(&existing.base64_data);
                }
            }
            if prev == &state_before {
                return;
            }
        }
        entry.undo_stack.push(state_before);
        if entry.undo_stack.len() > MAX_HISTORY_PER_PAGE {
            entry.undo_stack.remove(0);
        }
        entry.redo_stack.clear();
    }

    pub fn undo(&mut self, page: &mut Page) -> bool {
        let Some(entry) = self.pages.get_mut(&page.id) else {
            return false;
        };
        let Some(prev) = entry.undo_stack.pop() else {
            return false;
        };
        let current = PageContentState::capture_with_hint(page, &prev.images);
        entry.redo_stack.push(current);
        prev.apply_to(page);
        true
    }

    pub fn redo(&mut self, page: &mut Page) -> bool {
        let Some(entry) = self.pages.get_mut(&page.id) else {
            return false;
        };
        let Some(next) = entry.redo_stack.pop() else {
            return false;
        };
        let current = PageContentState::capture_with_hint(page, &next.images);
        entry.undo_stack.push(current);
        next.apply_to(page);
        true
    }

    #[cfg(test)]
    pub fn can_undo(&self, page_id: &str) -> bool {
        self.undo_len(page_id) > 0
    }

    #[cfg(test)]
    pub fn can_redo(&self, page_id: &str) -> bool {
        self.redo_len(page_id) > 0
    }

    pub fn undo_len(&self, page_id: &str) -> usize {
        self.pages
            .get(page_id)
            .map_or(0, |s| s.undo_stack.len())
    }

    pub fn redo_len(&self, page_id: &str) -> usize {
        self.pages
            .get(page_id)
            .map_or(0, |s| s.redo_stack.len())
    }

    #[cfg(test)]
    pub fn clear(&mut self, page_id: &str) {
        self.pages.remove(page_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PaperPattern, PaperTheme, Point, StrokeStyle};

    #[test]
    fn undo_redo_round_trip() {
        let mut page = Page::new("Test", PaperPattern::Blank, PaperTheme::White);
        let mut history = PageHistory::default();

        assert!(!history.can_undo(&page.id));
        assert_eq!(history.undo_len(&page.id), 0);
        let before = PageContentState::capture(&page);
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(0.0, 0.0, 0.5, 1), Point::new(10.0, 10.0, 0.7, 2)],
            StrokeStyle::default(),
        ));
        history.push(&page.id, before);

        assert!(history.can_undo(&page.id));
        assert_eq!(history.undo_len(&page.id), 1);
        assert_eq!(page.strokes.len(), 1);

        assert!(history.undo(&mut page));
        assert_eq!(page.strokes.len(), 0);
        assert!(history.can_redo(&page.id));
        assert_eq!(history.redo_len(&page.id), 1);

        assert!(history.redo(&mut page));
        assert_eq!(page.strokes.len(), 1);

        history.clear(&page.id);
        assert!(!history.can_undo(&page.id));
    }

    #[test]
    fn image_snapshots_share_arc_payload_across_history() {
        let mut page = Page::new("ImgTest", PaperPattern::Blank, PaperTheme::White);
        page.images.push(ImageElement {
            id: "img-1".into(),
            layer_id: "layer-2".into(),
            x: 10.0,
            y: 20.0,
            width: 100.0,
            height: 100.0,
            base64_data: "AAAA".repeat(100),
            name: "test.png".into(),
        });
        let mut history = PageHistory::default();
        let s1 = PageContentState::capture(&page);
        page.images[0].x = 40.0;
        history.push(&page.id, s1);

        let s2 = PageContentState::capture(&page);
        page.images[0].x = 80.0;
        history.push(&page.id, s2);

        let stack = &history.pages[&page.id].undo_stack;
        assert!(Arc::ptr_eq(
            &stack[0].images[0].base64_data,
            &stack[1].images[0].base64_data
        ));
        assert!(history.undo(&mut page));
        assert_eq!(page.images[0].x, 40.0);
        assert!(history.undo(&mut page));
        assert_eq!(page.images[0].x, 10.0);
    }
}
