use std::collections::HashMap;

use crate::model::{
    CanvasLayer, CodeBlock, ImageElement, Page, StickerElement, Stroke, TapeStrip, TextBlock,
};

const MAX_HISTORY_PER_PAGE: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub struct PageContentState {
    pub strokes: Vec<Stroke>,
    pub text_blocks: Vec<TextBlock>,
    pub code_blocks: Vec<CodeBlock>,
    pub images: Vec<ImageElement>,
    pub tape_strips: Vec<TapeStrip>,
    pub stickers: Vec<StickerElement>,
    pub layers: Vec<CanvasLayer>,
    pub active_layer_id: String,
}

impl PageContentState {
    pub fn capture(page: &Page) -> Self {
        Self {
            strokes: page.strokes.clone(),
            text_blocks: page.text_blocks.clone(),
            code_blocks: page.code_blocks.clone(),
            images: page.images.clone(),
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
        page.images = self.images.clone();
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
    pub fn push(&mut self, page_id: &str, state_before: PageContentState) {
        let entry = self.pages.entry(page_id.to_string()).or_default();
        if entry.undo_stack.last() == Some(&state_before) {
            return;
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
        let current = PageContentState::capture(page);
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
        let current = PageContentState::capture(page);
        entry.undo_stack.push(current);
        next.apply_to(page);
        true
    }

    pub fn can_undo(&self, page_id: &str) -> bool {
        self.pages
            .get(page_id)
            .is_some_and(|s| !s.undo_stack.is_empty())
    }

    pub fn can_redo(&self, page_id: &str) -> bool {
        self.pages
            .get(page_id)
            .is_some_and(|s| !s.redo_stack.is_empty())
    }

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
        let before = PageContentState::capture(&page);
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(0.0, 0.0, 0.5, 1), Point::new(10.0, 10.0, 0.7, 2)],
            StrokeStyle::default(),
        ));
        history.push(&page.id, before);

        assert!(history.can_undo(&page.id));
        assert_eq!(page.strokes.len(), 1);

        assert!(history.undo(&mut page));
        assert_eq!(page.strokes.len(), 0);
        assert!(history.can_redo(&page.id));

        assert!(history.redo(&mut page));
        assert_eq!(page.strokes.len(), 1);

        history.clear(&page.id);
        assert!(!history.can_undo(&page.id));
    }
}
