use std::collections::HashSet;

use uuid::Uuid;

use crate::engine::ink::{is_point_near_stroke, BBox};
use crate::model::{now_ms, CodeBlock, ImageElement, Page, Point, StickerElement, Stroke, TextBlock};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LassoSelection {
    pub stroke_ids: Vec<String>,
    pub text_ids: Vec<String>,
    pub code_ids: Vec<String>,
    pub image_ids: Vec<String>,
    pub sticker_ids: Vec<String>,
}

impl LassoSelection {
    pub fn is_empty(&self) -> bool {
        self.stroke_ids.is_empty()
            && self.text_ids.is_empty()
            && self.code_ids.is_empty()
            && self.image_ids.is_empty()
            && self.sticker_ids.is_empty()
    }

    pub fn clear(&mut self) {
        self.stroke_ids.clear();
        self.text_ids.clear();
        self.code_ids.clear();
        self.image_ids.clear();
        self.sticker_ids.clear();
    }

    pub fn total_count(&self) -> usize {
        self.stroke_ids.len()
            + self.text_ids.len()
            + self.code_ids.len()
            + self.image_ids.len()
            + self.sticker_ids.len()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CanvasClipboard {
    pub strokes: Vec<Stroke>,
    pub text_blocks: Vec<TextBlock>,
    pub code_blocks: Vec<CodeBlock>,
    pub images: Vec<ImageElement>,
    pub stickers: Vec<StickerElement>,
    pub source_page_id: String,
}

impl CanvasClipboard {
    pub fn total_count(&self) -> usize {
        self.strokes.len()
            + self.text_blocks.len()
            + self.code_blocks.len()
            + self.images.len()
            + self.stickers.len()
    }
}

pub fn select_all_on_page(page: &Page) -> LassoSelection {
    let editable_layers: HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible && !l.locked)
        .map(|l| l.id.as_str())
        .collect();
    LassoSelection {
        stroke_ids: page
            .strokes
            .iter()
            .filter(|s| editable_layers.contains(s.layer_id.as_str()))
            .map(|s| s.id.clone())
            .collect(),
        text_ids: page
            .text_blocks
            .iter()
            .filter(|t| editable_layers.contains(t.layer_id.as_str()))
            .map(|t| t.id.clone())
            .collect(),
        code_ids: page
            .code_blocks
            .iter()
            .filter(|c| editable_layers.contains(c.layer_id.as_str()))
            .map(|c| c.id.clone())
            .collect(),
        image_ids: page
            .images
            .iter()
            .filter(|i| editable_layers.contains(i.layer_id.as_str()))
            .map(|i| i.id.clone())
            .collect(),
        sticker_ids: page
            .stickers
            .iter()
            .filter(|s| editable_layers.contains(s.layer_id.as_str()))
            .map(|s| s.id.clone())
            .collect(),
    }
}

pub fn snapshot_selection(page: &Page, sel: &LassoSelection) -> CanvasClipboard {
    CanvasClipboard {
        strokes: page
            .strokes
            .iter()
            .filter(|s| sel.stroke_ids.contains(&s.id))
            .cloned()
            .collect(),
        text_blocks: page
            .text_blocks
            .iter()
            .filter(|t| sel.text_ids.contains(&t.id))
            .cloned()
            .collect(),
        code_blocks: page
            .code_blocks
            .iter()
            .filter(|c| sel.code_ids.contains(&c.id))
            .cloned()
            .collect(),
        images: page
            .images
            .iter()
            .filter(|i| sel.image_ids.contains(&i.id))
            .cloned()
            .collect(),
        stickers: page
            .stickers
            .iter()
            .filter(|s| sel.sticker_ids.contains(&s.id))
            .cloned()
            .collect(),
        source_page_id: page.id.clone(),
    }
}

pub fn paste_canvas_clipboard(
    page: &mut Page,
    clip: &CanvasClipboard,
    same_page_offset: f32,
) -> LassoSelection {
    let (dx, dy) = if page.id == clip.source_page_id {
        (same_page_offset, same_page_offset)
    } else {
        (0.0, 0.0)
    };
    let target_layer = page.active_layer_id.clone();
    let ts = now_ms();
    let mut new_sel = LassoSelection::default();

    for s in &clip.strokes {
        let mut copy = s.clone();
        let new_id = Uuid::new_v4().to_string();
        copy.id = new_id.clone();
        copy.layer_id = target_layer.clone();
        copy.created_at = ts;
        for p in &mut copy.points {
            p.x += dx;
            p.y += dy;
        }
        page.strokes.push(copy);
        new_sel.stroke_ids.push(new_id);
    }
    for tb in &clip.text_blocks {
        let mut copy = tb.clone();
        let new_id = Uuid::new_v4().to_string();
        copy.id = new_id.clone();
        copy.layer_id = target_layer.clone();
        let max_x = (page.width - copy.width - 8.0).max(8.0);
        let max_y = (page.height - copy.height - 8.0).max(8.0);
        copy.x = (copy.x + dx).clamp(8.0, max_x);
        copy.y = (copy.y + dy).clamp(8.0, max_y);
        page.text_blocks.push(copy);
        new_sel.text_ids.push(new_id);
    }
    for cb in &clip.code_blocks {
        let mut copy = cb.clone();
        let new_id = Uuid::new_v4().to_string();
        copy.id = new_id.clone();
        copy.layer_id = target_layer.clone();
        let max_x = (page.width - copy.width - 8.0).max(8.0);
        let max_y = (page.height - copy.height - 8.0).max(8.0);
        copy.x = (copy.x + dx).clamp(8.0, max_x);
        copy.y = (copy.y + dy).clamp(8.0, max_y);
        page.code_blocks.push(copy);
        new_sel.code_ids.push(new_id);
    }
    for img in &clip.images {
        let mut copy = img.clone();
        let new_id = Uuid::new_v4().to_string();
        copy.id = new_id.clone();
        copy.layer_id = target_layer.clone();
        let max_x = (page.width - copy.width - 8.0).max(8.0);
        let max_y = (page.height - copy.height - 8.0).max(8.0);
        copy.x = (copy.x + dx).clamp(8.0, max_x);
        copy.y = (copy.y + dy).clamp(8.0, max_y);
        page.images.push(copy);
        new_sel.image_ids.push(new_id);
    }
    for st in &clip.stickers {
        let mut copy = st.clone();
        let new_id = Uuid::new_v4().to_string();
        copy.id = new_id.clone();
        copy.layer_id = target_layer.clone();
        let max_x = (page.width - copy.width - 8.0).max(8.0);
        let max_y = (page.height - copy.height - 8.0).max(8.0);
        copy.x = (copy.x + dx).clamp(8.0, max_x);
        copy.y = (copy.y + dy).clamp(8.0, max_y);
        page.stickers.push(copy);
        new_sel.sticker_ids.push(new_id);
    }

    new_sel
}

pub fn select_image_at_point(page: &Page, x: f32, y: f32) -> Option<String> {
    let editable_layers: HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible && !l.locked)
        .map(|l| l.id.as_str())
        .collect();
    page.images
        .iter()
        .rev()
        .find(|img| {
            editable_layers.contains(img.layer_id.as_str())
                && x >= img.x
                && x <= img.x + img.width
                && y >= img.y
                && y <= img.y + img.height
        })
        .map(|img| img.id.clone())
}

pub fn select_element_at_point(page: &Page, x: f32, y: f32) -> LassoSelection {
    let editable_layers: HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible && !l.locked)
        .map(|l| l.id.as_str())
        .collect();
    let hit_rect = |rx: f32, ry: f32, rw: f32, rh: f32| -> bool {
        x >= rx && x <= rx + rw && y >= ry && y <= ry + rh
    };

    let mut sel = LassoSelection::default();
    if let Some(st) = page
        .stickers
        .iter()
        .rev()
        .find(|st| editable_layers.contains(st.layer_id.as_str()) && hit_rect(st.x, st.y, st.width, st.height))
    {
        sel.sticker_ids.push(st.id.clone());
        return sel;
    }
    if let Some(cb) = page
        .code_blocks
        .iter()
        .rev()
        .find(|cb| editable_layers.contains(cb.layer_id.as_str()) && hit_rect(cb.x, cb.y, cb.width, cb.height))
    {
        sel.code_ids.push(cb.id.clone());
        return sel;
    }
    if let Some(tb) = page
        .text_blocks
        .iter()
        .rev()
        .find(|tb| editable_layers.contains(tb.layer_id.as_str()) && hit_rect(tb.x, tb.y, tb.width, tb.height))
    {
        sel.text_ids.push(tb.id.clone());
        return sel;
    }
    if let Some(img) = page
        .images
        .iter()
        .rev()
        .find(|img| editable_layers.contains(img.layer_id.as_str()) && hit_rect(img.x, img.y, img.width, img.height))
    {
        sel.image_ids.push(img.id.clone());
        return sel;
    }
    if let Some(s) = page
        .strokes
        .iter()
        .rev()
        .find(|s| editable_layers.contains(s.layer_id.as_str()) && is_point_near_stroke(x, y, s, 10.0))
    {
        sel.stroke_ids.push(s.id.clone());
    }
    sel
}

pub fn is_point_in_polygon(px: f32, py: f32, polygon: &[Point]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = polygon.len() - 1;
    for i in 0..polygon.len() {
        let xi = polygon[i].x;
        let yi = polygon[i].y;
        let xj = polygon[j].x;
        let yj = polygon[j].y;

        let denom = yj - yi;
        let intersects = (yi > py) != (yj > py)
            && denom.abs() > 1e-6
            && px < ((xj - xi) * (py - yi)) / denom + xi;
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn rect_in_lasso(x: f32, y: f32, w: f32, h: f32, polygon: &[Point]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let samples = [
        (x + w * 0.5, y + h * 0.5),
        (x, y),
        (x + w, y),
        (x, y + h),
        (x + w, y + h),
    ];
    if samples
        .iter()
        .any(|&(px, py)| is_point_in_polygon(px, py, polygon))
    {
        return true;
    }
    // Also match if lasso lies inside the element rectangle
    let cx = polygon.iter().map(|p| p.x).sum::<f32>() / polygon.len() as f32;
    let cy = polygon.iter().map(|p| p.y).sum::<f32>() / polygon.len() as f32;
    cx >= x && cx <= x + w && cy >= y && cy <= y + h
}

#[cfg(test)]
pub fn select_strokes_in_lasso(
    strokes: &[Stroke],
    polygon: &[Point],
    active_layer_only: Option<&str>,
) -> Vec<String> {
    if polygon.len() < 3 {
        return Vec::new();
    }
    let mut selected = Vec::new();
    for s in strokes {
        if let Some(layer) = active_layer_only {
            if s.layer_id != layer {
                continue;
            }
        }
        if s.points.is_empty() {
            continue;
        }
        let inside_count = s
            .points
            .iter()
            .filter(|p| is_point_in_polygon(p.x, p.y, polygon))
            .count();
        if (inside_count as f32 / s.points.len() as f32) >= 0.25 {
            selected.push(s.id.clone());
        }
    }
    selected
}

/// Select all unlocked/visible strokes, text blocks, code blocks, images, and stickers inside the lasso loop.
pub fn select_all_in_lasso(page: &Page, polygon: &[Point]) -> LassoSelection {
    if polygon.len() < 3 {
        return LassoSelection::default();
    }
    let visible_layers: HashSet<&str> = page
        .layers
        .iter()
        .filter(|l| l.visible && !l.locked)
        .map(|l| l.id.as_str())
        .collect();

    let mut sel = LassoSelection::default();
    for s in &page.strokes {
        if !visible_layers.contains(s.layer_id.as_str()) || s.points.is_empty() {
            continue;
        }
        let inside = s
            .points
            .iter()
            .filter(|p| is_point_in_polygon(p.x, p.y, polygon))
            .count();
        if (inside as f32 / s.points.len() as f32) >= 0.25 {
            sel.stroke_ids.push(s.id.clone());
        }
    }
    for tb in &page.text_blocks {
        if visible_layers.contains(tb.layer_id.as_str())
            && rect_in_lasso(tb.x, tb.y, tb.width, tb.height, polygon)
        {
            sel.text_ids.push(tb.id.clone());
        }
    }
    for cb in &page.code_blocks {
        if visible_layers.contains(cb.layer_id.as_str())
            && rect_in_lasso(cb.x, cb.y, cb.width, cb.height, polygon)
        {
            sel.code_ids.push(cb.id.clone());
        }
    }
    for img in &page.images {
        if visible_layers.contains(img.layer_id.as_str())
            && rect_in_lasso(img.x, img.y, img.width, img.height, polygon)
        {
            sel.image_ids.push(img.id.clone());
        }
    }
    for st in &page.stickers {
        if visible_layers.contains(st.layer_id.as_str())
            && rect_in_lasso(st.x, st.y, st.width, st.height, polygon)
        {
            sel.sticker_ids.push(st.id.clone());
        }
    }
    sel
}

pub fn strokes_bounding_box(strokes: &[&Stroke]) -> Option<BBox> {
    if strokes.is_empty() {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for s in strokes {
        for p in &s.points {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
    }
    if min_x.is_infinite() {
        None
    } else {
        Some(BBox {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }
}

pub fn selection_bounding_box(page: &Page, sel: &LassoSelection) -> Option<BBox> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut expand = |x0: f32, y0: f32, x1: f32, y1: f32| {
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    };

    for s in page
        .strokes
        .iter()
        .filter(|s| sel.stroke_ids.contains(&s.id))
    {
        for p in &s.points {
            expand(p.x, p.y, p.x, p.y);
        }
    }
    for tb in page
        .text_blocks
        .iter()
        .filter(|t| sel.text_ids.contains(&t.id))
    {
        expand(tb.x, tb.y, tb.x + tb.width, tb.y + tb.height);
    }
    for cb in page
        .code_blocks
        .iter()
        .filter(|c| sel.code_ids.contains(&c.id))
    {
        expand(cb.x, cb.y, cb.x + cb.width, cb.y + cb.height);
    }
    for img in page
        .images
        .iter()
        .filter(|i| sel.image_ids.contains(&i.id))
    {
        expand(img.x, img.y, img.x + img.width, img.y + img.height);
    }
    for st in page
        .stickers
        .iter()
        .filter(|s| sel.sticker_ids.contains(&s.id))
    {
        expand(st.x, st.y, st.x + st.width, st.y + st.height);
    }

    if min_x.is_infinite() {
        None
    } else {
        Some(BBox {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }
}

pub fn translate_strokes(strokes: &mut [Stroke], ids: &[String], dx: f32, dy: f32) {
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            for p in &mut s.points {
                p.x += dx;
                p.y += dy;
            }
        }
    }
}

pub fn translate_selection(page: &mut Page, sel: &LassoSelection, dx: f32, dy: f32) {
    translate_strokes(&mut page.strokes, &sel.stroke_ids, dx, dy);
    for tb in &mut page.text_blocks {
        if sel.text_ids.contains(&tb.id) {
            tb.x += dx;
            tb.y += dy;
        }
    }
    for cb in &mut page.code_blocks {
        if sel.code_ids.contains(&cb.id) {
            cb.x += dx;
            cb.y += dy;
        }
    }
    for img in &mut page.images {
        if sel.image_ids.contains(&img.id) {
            img.x += dx;
            img.y += dy;
        }
    }
    for st in &mut page.stickers {
        if sel.sticker_ids.contains(&st.id) {
            st.x += dx;
            st.y += dy;
        }
    }
}

pub fn recolor_strokes(strokes: &mut [Stroke], ids: &[String], color: [u8; 4]) {
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            s.style.color = color;
        }
    }
}

pub fn recolor_selection(page: &mut Page, sel: &LassoSelection, color: [u8; 4]) {
    recolor_strokes(&mut page.strokes, &sel.stroke_ids, color);
    for tb in &mut page.text_blocks {
        if sel.text_ids.contains(&tb.id) {
            tb.color = color;
        }
    }
}

/// Concepts-style post-draw vector scaling around the selection center.
#[cfg(test)]
pub fn scale_strokes(strokes: &mut [Stroke], ids: &[String], factor: f32) {
    let factor = factor.clamp(0.4, 2.5);
    let selected_refs: Vec<&Stroke> = strokes.iter().filter(|s| ids.contains(&s.id)).collect();
    let Some(bbox) = strokes_bounding_box(&selected_refs) else {
        return;
    };
    let cx = (bbox.min_x + bbox.max_x) * 0.5;
    let cy = (bbox.min_y + bbox.max_y) * 0.5;
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            for p in &mut s.points {
                p.x = cx + (p.x - cx) * factor;
                p.y = cy + (p.y - cy) * factor;
            }
        }
    }
}

/// Resize an entire lasso selection proportionally or non-uniformly relative to a corner anchor.
pub fn scale_selection_from_anchor(
    page: &mut Page,
    sel: &LassoSelection,
    anchor_x: f32,
    anchor_y: f32,
    sx: f32,
    sy: f32,
) {
    let sx = sx.clamp(0.2, 5.0);
    let sy = sy.clamp(0.2, 5.0);
    let uniform = (sx + sy) * 0.5;

    for s in &mut page.strokes {
        if sel.stroke_ids.contains(&s.id) {
            for p in &mut s.points {
                p.x = anchor_x + (p.x - anchor_x) * sx;
                p.y = anchor_y + (p.y - anchor_y) * sy;
            }
        }
    }
    for tb in &mut page.text_blocks {
        if sel.text_ids.contains(&tb.id) {
            tb.x = anchor_x + (tb.x - anchor_x) * sx;
            tb.y = anchor_y + (tb.y - anchor_y) * sy;
            tb.width = (tb.width * sx).clamp(60.0, 1600.0);
            tb.height = (tb.height * sy).clamp(30.0, 1600.0);
            tb.font_size = (tb.font_size * uniform).clamp(8.0, 72.0);
        }
    }
    for cb in &mut page.code_blocks {
        if sel.code_ids.contains(&cb.id) {
            cb.x = anchor_x + (cb.x - anchor_x) * sx;
            cb.y = anchor_y + (cb.y - anchor_y) * sy;
            cb.width = (cb.width * sx).clamp(80.0, 1600.0);
            cb.height = (cb.height * sy).clamp(40.0, 1600.0);
        }
    }
    for img in &mut page.images {
        if sel.image_ids.contains(&img.id) {
            img.x = anchor_x + (img.x - anchor_x) * sx;
            img.y = anchor_y + (img.y - anchor_y) * sy;
            img.width = (img.width * sx).clamp(24.0, 2000.0);
            img.height = (img.height * sy).clamp(24.0, 2000.0);
        }
    }
    for st in &mut page.stickers {
        if sel.sticker_ids.contains(&st.id) {
            st.x = anchor_x + (st.x - anchor_x) * sx;
            st.y = anchor_y + (st.y - anchor_y) * sy;
            st.width = (st.width * sx).clamp(24.0, 1200.0);
            st.height = (st.height * sy).clamp(24.0, 1200.0);
        }
    }
}

pub fn delete_selection(page: &mut Page, sel: &LassoSelection) {
    page.strokes.retain(|s| !sel.stroke_ids.contains(&s.id));
    page.text_blocks.retain(|t| !sel.text_ids.contains(&t.id));
    page.code_blocks.retain(|c| !sel.code_ids.contains(&c.id));
    page.images.retain(|i| !sel.image_ids.contains(&i.id));
    page.stickers.retain(|s| !sel.sticker_ids.contains(&s.id));
}

pub fn duplicate_selection(
    page: &mut Page,
    sel: &LassoSelection,
    offset_x: f32,
    offset_y: f32,
) -> LassoSelection {
    let mut dup_sel = LassoSelection::default();
    let new_strokes = duplicate_strokes(&page.strokes, &sel.stroke_ids, offset_x, offset_y);
    for s in new_strokes {
        dup_sel.stroke_ids.push(s.id.clone());
        page.strokes.push(s);
    }
    let mut new_texts = Vec::new();
    for tb in page
        .text_blocks
        .iter()
        .filter(|t| sel.text_ids.contains(&t.id))
    {
        let mut copy = tb.clone();
        copy.id = Uuid::new_v4().to_string();
        copy.x += offset_x;
        copy.y += offset_y;
        dup_sel.text_ids.push(copy.id.clone());
        new_texts.push(copy);
    }
    page.text_blocks.extend(new_texts);

    let mut new_codes = Vec::new();
    for cb in page
        .code_blocks
        .iter()
        .filter(|c| sel.code_ids.contains(&c.id))
    {
        let mut copy = cb.clone();
        copy.id = Uuid::new_v4().to_string();
        copy.x += offset_x;
        copy.y += offset_y;
        dup_sel.code_ids.push(copy.id.clone());
        new_codes.push(copy);
    }
    page.code_blocks.extend(new_codes);

    let mut new_images = Vec::new();
    for img in page.images.iter().filter(|i| sel.image_ids.contains(&i.id)) {
        let mut copy = img.clone();
        copy.id = Uuid::new_v4().to_string();
        copy.x += offset_x;
        copy.y += offset_y;
        dup_sel.image_ids.push(copy.id.clone());
        new_images.push(copy);
    }
    page.images.extend(new_images);

    let mut new_stickers = Vec::new();
    for st in page
        .stickers
        .iter()
        .filter(|s| sel.sticker_ids.contains(&s.id))
    {
        let mut copy = st.clone();
        copy.id = Uuid::new_v4().to_string();
        copy.x += offset_x;
        copy.y += offset_y;
        dup_sel.sticker_ids.push(copy.id.clone());
        new_stickers.push(copy);
    }
    page.stickers.extend(new_stickers);

    dup_sel
}

/// Concepts-style post-draw stroke thickness adjustment.
#[cfg(test)]
pub fn adjust_stroke_width(strokes: &mut [Stroke], ids: &[String], delta: f32) {
    for s in strokes.iter_mut() {
        if ids.contains(&s.id) {
            s.style.size = (s.style.size + delta).clamp(1.0, 48.0);
        }
    }
}

pub fn duplicate_strokes(
    strokes: &[Stroke],
    ids: &[String],
    offset_x: f32,
    offset_y: f32,
) -> Vec<Stroke> {
    let ts = now_ms();
    strokes
        .iter()
        .filter(|s| ids.contains(&s.id))
        .map(|s| {
            let mut copy = s.clone();
            copy.id = Uuid::new_v4().to_string();
            copy.created_at = ts;
            for p in &mut copy.points {
                p.x += offset_x;
                p.y += offset_y;
            }
            copy
        })
        .collect()
}

/// Normalize selected strokes relative to (0,0) so they can be saved as a reusable GoodNotes Element.
pub fn normalize_strokes_for_element(strokes: &[Stroke], ids: &[String]) -> Vec<Stroke> {
    let selected: Vec<&Stroke> = strokes.iter().filter(|s| ids.contains(&s.id)).collect();
    let Some(bbox) = strokes_bounding_box(&selected) else {
        return Vec::new();
    };
    selected
        .into_iter()
        .map(|s| {
            let mut copy = s.clone();
            for p in &mut copy.points {
                p.x -= bbox.min_x;
                p.y -= bbox.min_y;
            }
            copy
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ImageElement, PaperPattern, PaperTheme, StrokeStyle, TextBlock};

    #[test]
    fn lasso_selects_scales_widens_and_duplicates_strokes() {
        let mut strokes = vec![
            Stroke::new(
                "layer-2",
                vec![Point::new(50.0, 50.0, 0.5, 0), Point::new(80.0, 80.0, 0.5, 1)],
                StrokeStyle::default(),
            ),
            Stroke::new(
                "layer-2",
                vec![Point::new(400.0, 400.0, 0.5, 0), Point::new(440.0, 440.0, 0.5, 1)],
                StrokeStyle::default(),
            ),
        ];
        let poly = vec![
            Point::new(20.0, 20.0, 0.5, 0),
            Point::new(120.0, 20.0, 0.5, 0),
            Point::new(120.0, 120.0, 0.5, 0),
            Point::new(20.0, 120.0, 0.5, 0),
        ];
        let selected = select_strokes_in_lasso(&strokes, &poly, None);
        assert_eq!(selected, vec![strokes[0].id.clone()]);

        translate_strokes(&mut strokes, &selected, 15.0, -10.0);
        assert_eq!(strokes[0].points[0].x, 65.0);
        assert_eq!(strokes[0].points[0].y, 40.0);

        scale_strokes(&mut strokes, &selected, 2.0);
        assert_eq!(strokes[0].points[0].x, 50.0);

        adjust_stroke_width(&mut strokes, &selected, 2.5);
        assert_eq!(strokes[0].style.size, 6.0);

        recolor_strokes(&mut strokes, &selected, [220, 38, 38, 255]);
        assert_eq!(strokes[0].style.color, [220, 38, 38, 255]);

        let dupes = duplicate_strokes(&strokes, &selected, 20.0, 20.0);
        assert_eq!(dupes.len(), 1);
        assert_ne!(dupes[0].id, strokes[0].id);

        let normalized = normalize_strokes_for_element(&strokes, &selected);
        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].points[0].x, 0.0);
    }

    #[test]
    fn unified_lasso_handles_strokes_text_and_images_as_whole() {
        let mut page = Page::new("Lasso Test", PaperPattern::Blank, PaperTheme::White);
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(60.0, 60.0, 0.5, 0), Point::new(100.0, 90.0, 0.5, 1)],
            StrokeStyle::default(),
        ));
        page.text_blocks.push(TextBlock {
            id: "tb-1".into(),
            layer_id: "layer-2".into(),
            x: 80.0,
            y: 110.0,
            width: 140.0,
            height: 60.0,
            text: "Hello".into(),
            font_size: 16.0,
            color: [16, 15, 15, 255],
        });
        page.images.push(ImageElement {
            id: "im-1".into(),
            layer_id: "layer-2".into(),
            x: 500.0,
            y: 500.0,
            width: 120.0,
            height: 90.0,
            base64_data: String::new(),
            name: "outside.png".into(),
        });

        let poly = vec![
            Point::new(40.0, 40.0, 0.5, 0),
            Point::new(260.0, 40.0, 0.5, 0),
            Point::new(260.0, 220.0, 0.5, 0),
            Point::new(40.0, 220.0, 0.5, 0),
        ];
        let sel = select_all_in_lasso(&page, &poly);
        assert_eq!(sel.stroke_ids.len(), 1);
        assert_eq!(sel.text_ids, vec!["tb-1"]);
        assert!(sel.image_ids.is_empty());

        let bbox = selection_bounding_box(&page, &sel).expect("union bbox");
        assert_eq!(bbox.min_x, 60.0);
        assert_eq!(bbox.max_x, 220.0);

        scale_selection_from_anchor(&mut page, &sel, 60.0, 60.0, 1.5, 1.5);
        assert!((page.text_blocks[0].width - 210.0).abs() < 0.01);
        assert!((page.text_blocks[0].font_size - 24.0).abs() < 0.01);

        let dup = duplicate_selection(&mut page, &sel, 10.0, 10.0);
        assert_eq!(dup.total_count(), 2);
        assert_eq!(page.text_blocks.len(), 2);

        delete_selection(&mut page, &sel);
        assert_eq!(page.text_blocks.len(), 1);
        assert_eq!(page.images.len(), 1);
    }

    #[test]
    fn select_element_at_point_hits_topmost_visible_unlocked() {
        use crate::model::StickerKind;

        let mut page = Page::new("Tap Select", PaperPattern::Blank, PaperTheme::White);
        page.images.push(ImageElement {
            id: "im-visible".into(),
            layer_id: "layer-2".into(),
            x: 100.0,
            y: 100.0,
            width: 200.0,
            height: 150.0,
            base64_data: String::new(),
            name: "img.png".into(),
        });
        page.images.push(ImageElement {
            id: "im-hidden".into(),
            layer_id: "layer-1".into(),
            x: 400.0,
            y: 100.0,
            width: 120.0,
            height: 120.0,
            base64_data: String::new(),
            name: "hidden.png".into(),
        });
        page.layers[0].visible = false;

        let hit_img = select_element_at_point(&page, 150.0, 150.0);
        assert_eq!(hit_img.image_ids, vec!["im-visible"]);

        assert!(select_element_at_point(&page, 450.0, 150.0).is_empty());

        page.layers[1].locked = true;
        assert!(select_element_at_point(&page, 150.0, 150.0).is_empty());
        page.layers[1].locked = false;

        page.stickers.push(StickerElement {
            id: "st-top".into(),
            layer_id: "layer-2".into(),
            x: 120.0,
            y: 120.0,
            width: 80.0,
            height: 80.0,
            kind: StickerKind::StickyNoteYellow,
            text: "top".into(),
            checked: false,
        });
        let hit_sticker = select_element_at_point(&page, 150.0, 150.0);
        assert_eq!(hit_sticker.sticker_ids, vec!["st-top"]);
        assert!(hit_sticker.image_ids.is_empty());
    }

    #[test]
    fn select_image_at_point_ignores_locked_and_hidden_layers() {
        let mut page = Page::new("Image Hit", PaperPattern::Blank, PaperTheme::White);
        page.images.push(ImageElement {
            id: "im-back".into(),
            layer_id: "layer-1".into(),
            x: 50.0,
            y: 50.0,
            width: 200.0,
            height: 200.0,
            base64_data: String::new(),
            name: "back.png".into(),
        });
        page.images.push(ImageElement {
            id: "im-front".into(),
            layer_id: "layer-2".into(),
            x: 100.0,
            y: 100.0,
            width: 120.0,
            height: 120.0,
            base64_data: String::new(),
            name: "front.png".into(),
        });
        assert_eq!(select_image_at_point(&page, 120.0, 120.0).as_deref(), Some("im-front"));
        page.layers[1].locked = true;
        assert_eq!(select_image_at_point(&page, 120.0, 120.0).as_deref(), Some("im-back"));
        page.layers[0].visible = false;
        assert_eq!(select_image_at_point(&page, 120.0, 120.0), None);
    }

    #[test]
    fn canvas_clipboard_roundtrip_across_pages() {
        let mut src = Page::new("Src", PaperPattern::Blank, PaperTheme::White);
        src.strokes.push(Stroke::new(
            "layer-1",
            vec![Point::new(50.0, 60.0, 0.5, 0), Point::new(80.0, 90.0, 0.5, 1)],
            StrokeStyle::default(),
        ));
        src.images.push(ImageElement {
            id: "im-src".into(),
            layer_id: "layer-1".into(),
            x: 700.0,
            y: 1000.0,
            width: 120.0,
            height: 160.0,
            base64_data: "abc".into(),
            name: "clip.png".into(),
        });

        let sel = LassoSelection {
            stroke_ids: vec![src.strokes[0].id.clone()],
            image_ids: vec!["im-src".into()],
            ..Default::default()
        };
        let clip = snapshot_selection(&src, &sel);
        assert_eq!(clip.total_count(), 2);

        // Same-page paste offsets and clamps image within page bounds
        let same_sel = paste_canvas_clipboard(&mut src, &clip, 24.0);
        assert_eq!(same_sel.total_count(), 2);
        assert_ne!(same_sel.image_ids[0], "im-src");
        assert_eq!(src.images[1].layer_id, src.active_layer_id);
        assert!((src.strokes[1].points[0].x - 74.0).abs() < 0.01);
        assert!(src.images[1].x <= src.width - src.images[1].width - 8.0 + 0.01);
        assert!(src.images[1].y <= src.height - src.images[1].height - 8.0 + 0.01);

        // Cross-page paste keeps original coords (clamped to smaller target page) and remaps layer
        let mut dst = Page::new("Dst", PaperPattern::Blank, PaperTheme::White);
        dst.width = 600.0;
        dst.height = 800.0;
        dst.active_layer_id = "layer-1".into();
        let dst_sel = paste_canvas_clipboard(&mut dst, &clip, 24.0);
        assert_eq!(dst_sel.total_count(), 2);
        assert_eq!(dst.strokes[0].layer_id, "layer-1");
        assert!((dst.strokes[0].points[0].x - 50.0).abs() < 0.01);
        assert!((dst.images[0].x - (600.0 - 120.0 - 8.0)).abs() < 0.01);
        assert!((dst.images[0].y - (800.0 - 160.0 - 8.0)).abs() < 0.01);
    }

    #[test]
    fn select_all_on_page_skips_hidden_and_locked_layers() {
        let mut page = Page::new("All", PaperPattern::Blank, PaperTheme::White);
        page.layers[0].locked = true;
        page.strokes.push(Stroke::new(
            "layer-1",
            vec![Point::new(0.0, 0.0, 0.5, 0)],
            StrokeStyle::default(),
        ));
        page.strokes.push(Stroke::new(
            "layer-2",
            vec![Point::new(10.0, 10.0, 0.5, 0)],
            StrokeStyle::default(),
        ));
        let sel = select_all_on_page(&page);
        assert_eq!(sel.stroke_ids.len(), 1);
        assert_eq!(sel.stroke_ids[0], page.strokes[1].id);
    }
}
