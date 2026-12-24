use std::collections::{HashMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use base64::Engine;
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, Pos2, Rect, Sense, Shape,
    Stroke as EguiStroke, TextureHandle, TextureOptions, Vec2,
};
use uuid::Uuid;

use crate::engine::ink::{
    build_stroke_ribbon, erase_stroke_segments, is_point_near_stroke, polylines_intersect_or_near,
    ribbon_to_egui_mesh, stroke_color_with_opacity, StrokeRibbon,
};
use crate::engine::lasso::{
    delete_selection, duplicate_selection, normalize_strokes_for_element, recolor_selection,
    scale_selection_from_anchor, select_all_in_lasso, select_element_at_point,
    select_image_at_point, selection_bounding_box, translate_selection, LassoSelection,
};
use crate::engine::pdf_render::{PdfRenderWorker, RenderedPdfPage};
use crate::engine::shapes::{
    constrain_shape_end, generate_shape_points, is_scribble_erase, recognize_shape_for_hold,
    scale_points_about_center, snap_line_axis,
};
use crate::history::{PageContentState, PageHistory};
use crate::model::{
    now_ms, CodeBlock, Page, PenType, Point, ShapeKind, StickerKind, Stroke, StrokeStyle,
    TapeStrip, TextBlock, ViewMode,
};
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{to_color32, ACCENT, DANGER, SUCCESS, WARN};

pub const ZOOM_BOX_MAG: f32 = 2.4;

fn clamp_safe(val: f32, lo: f32, hi: f32) -> f32 {
    val.clamp(lo, hi.max(lo))
}

pub fn zoom_box_region_size(mag_w: f32, mag_h: f32) -> Vec2 {
    Vec2::new((mag_w / ZOOM_BOX_MAG).max(80.0), (mag_h / ZOOM_BOX_MAG).max(40.0))
}

pub fn should_allow_ink_press(
    pen_only_ink: bool,
    has_touch_start: bool,
    is_win32_pen: bool,
) -> bool {
    !pen_only_ink || has_touch_start || is_win32_pen
}

#[cfg(windows)]
fn is_win32_pen_message() -> bool {
    unsafe {
        let extra = windows::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo().0 as u32;
        (extra & 0xFFFF_FF00) == 0xFF51_5700
    }
}

#[cfg(not(windows))]
fn is_win32_pen_message() -> bool {
    false
}

pub struct CanvasUiState {
    pub zoom: f32,
    pub pan: Vec2,
    pub space_panning: bool,
    pub active_points: Vec<Point>,
    pub is_drawing: bool,
    pub draw_hold_anchor: Point,
    pub draw_hold_since: Instant,
    pub draw_hold_snapped: Option<ShapeKind>,
    pub draw_hold_origin: Option<Point>,
    pub draw_hold_snap_pos: Point,
    pub draw_hold_center: Point,
    pub draw_hold_base_points: Vec<Point>,
    pub is_erasing: bool,
    pub eraser_before: Option<PageContentState>,
    pub eraser_changed: bool,
    pub last_eraser_pos: Option<(f32, f32)>,
    pub shape_start: Option<Point>,
    pub shape_end: Option<Point>,
    pub tape_start: Option<Point>,
    pub tape_end: Option<Point>,
    pub lasso_polygon: Vec<Point>,
    pub selection: LassoSelection,
    pub dragging_lasso_selection: bool,
    pub lasso_drag_before: Option<PageContentState>,
    pub lasso_drag_delta: Vec2,
    pub lasso_resize_corner: Option<u8>,
    pub lasso_resize_anchor: Pos2,
    pub lasso_resize_start_size: Vec2,
    pub lasso_resize_snapshot: Option<PageContentState>,
    pub tb_measured_heights: HashMap<String, f32>,
    pub block_drag_before: Option<PageContentState>,
    pub editing_block_snapshot: Option<(String, PageContentState, bool)>,
    pub pending_focus_text_id: Option<String>,
    pub pending_focus_code_id: Option<String>,
    pub show_pdf_text: bool,

    // GoodNotes 6 Laser Pointer
    pub laser_trail_mode: bool,
    pub laser_points: Vec<(Point, Instant)>,

    // Concepts Precision Ruler
    pub ruler_enabled: bool,
    pub ruler_center: Point,
    pub ruler_angle_deg: f32,
    pub active_ruler_edge: Option<i8>,
    pub ruler_dragging: bool,

    // GoodNotes / Notability Precision Zoom Window
    pub zoom_window_open: bool,
    pub zoom_box_origin: Point,
    pub zoom_box_size: Vec2,
    pub zoom_box_drawing: bool,
    pub zoom_box_points: Vec<Point>,
    pub zoom_box_advance_at: Option<Instant>,

    pub stroke_cache: HashMap<String, (usize, StrokeRibbon)>,
    pub image_textures: HashMap<String, TextureHandle>,
    pub pdf_textures: HashMap<(String, usize), (TextureHandle, u32)>,
    pub pdf_texture_order: VecDeque<(String, usize)>,
    pub pdf_thumbs: HashMap<(String, usize), TextureHandle>,
    pub pdf_thumb_order: VecDeque<(String, usize)>,
    pub last_page_id: String,
    pub last_pointer_info: String,
    pub last_viewport_size: Vec2,
    pub last_canvas_rect: Rect,
    pub horiz_swipe_accum: f32,
    pub last_horiz_swipe: Instant,
    pub last_page_flip: Instant,
}

impl Default for CanvasUiState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            zoom: 0.72,
            pan: Vec2::ZERO,
            space_panning: false,
            active_points: Vec::new(),
            is_drawing: false,
            draw_hold_anchor: Point::new(0.0, 0.0, 0.5, 0),
            draw_hold_since: now,
            draw_hold_snapped: None,
            draw_hold_origin: None,
            draw_hold_snap_pos: Point::new(0.0, 0.0, 0.5, 0),
            draw_hold_center: Point::new(0.0, 0.0, 0.5, 0),
            draw_hold_base_points: Vec::new(),
            is_erasing: false,
            eraser_before: None,
            eraser_changed: false,
            last_eraser_pos: None,
            shape_start: None,
            shape_end: None,
            tape_start: None,
            tape_end: None,
            lasso_polygon: Vec::new(),
            selection: LassoSelection::default(),
            dragging_lasso_selection: false,
            lasso_drag_before: None,
            lasso_drag_delta: Vec2::ZERO,
            lasso_resize_corner: None,
            lasso_resize_anchor: Pos2::ZERO,
            lasso_resize_start_size: Vec2::ZERO,
            lasso_resize_snapshot: None,
            tb_measured_heights: HashMap::new(),
            block_drag_before: None,
            editing_block_snapshot: None,
            pending_focus_text_id: None,
            pending_focus_code_id: None,
            show_pdf_text: false,
            laser_trail_mode: true,
            laser_points: Vec::new(),
            ruler_enabled: false,
            ruler_center: Point::new(410.0, 420.0, 0.5, 0),
            ruler_angle_deg: 0.0,
            active_ruler_edge: None,
            ruler_dragging: false,
            zoom_window_open: false,
            zoom_box_origin: Point::new(90.0, 128.0, 0.5, 0),
            zoom_box_size: Vec2::new(280.0, 96.0),
            zoom_box_drawing: false,
            zoom_box_points: Vec::new(),
            zoom_box_advance_at: None,
            stroke_cache: HashMap::new(),
            image_textures: HashMap::new(),
            pdf_textures: HashMap::new(),
            pdf_texture_order: VecDeque::new(),
            pdf_thumbs: HashMap::new(),
            pdf_thumb_order: VecDeque::new(),
            last_page_id: String::new(),
            last_pointer_info: "Ready".to_string(),
            last_viewport_size: Vec2::new(900.0, 640.0),
            last_canvas_rect: Rect::NOTHING,
            horiz_swipe_accum: 0.0,
            last_horiz_swipe: now,
            last_page_flip: now - Duration::from_secs(1),
        }
    }
}

impl CanvasUiState {
    pub fn reset_view(&mut self) {
        self.zoom = 0.72;
        self.pan = Vec2::ZERO;
    }

    pub fn fit_width(&mut self, viewport: Vec2, page_size: Vec2) {
        if page_size.x > 1.0 && viewport.x > 64.0 {
            self.zoom = ((viewport.x - 48.0) / page_size.x).clamp(0.25, 3.5);
        }
        self.pan = Vec2::ZERO;
    }

    pub fn fit_page(&mut self, viewport: Vec2, page_size: Vec2) {
        if page_size.x > 1.0 && page_size.y > 1.0 && viewport.x > 64.0 && viewport.y > 64.0 {
            let zx = (viewport.x - 48.0) / page_size.x;
            let zy = (viewport.y - 48.0) / page_size.y;
            self.zoom = zx.min(zy).clamp(0.25, 3.5);
        }
        self.pan = Vec2::ZERO;
    }

    pub fn set_zoom_preset(&mut self, z: f32, viewport: Vec2, page_size: Vec2, view_mode: ViewMode) {
        self.zoom = z.clamp(0.25, 3.5);
        self.clamp_pan(viewport, page_size, view_mode);
    }

    pub fn page_base_origin(
        canvas_rect: Rect,
        page_size: Vec2,
        zoom: f32,
        view_mode: ViewMode,
    ) -> Pos2 {
        match view_mode {
            ViewMode::Classic => Pos2::new(
                canvas_rect.left() + (canvas_rect.width() - page_size.x * zoom) * 0.5,
                canvas_rect.top() + 28.0,
            ),
            ViewMode::Infinite => Pos2::new(
                canvas_rect.left() + (canvas_rect.width() - page_size.x * zoom) * 0.5,
                canvas_rect.top() + (canvas_rect.height() - page_size.y * zoom) * 0.5,
            ),
        }
    }

    pub fn viewport_center_on_page(&self, page_size: Vec2, view_mode: ViewMode) -> Option<Pos2> {
        if self.last_canvas_rect.width() <= 10.0 || self.last_canvas_rect.height() <= 10.0 {
            return None;
        }
        let page_origin =
            Self::page_base_origin(self.last_canvas_rect, page_size, self.zoom, view_mode)
                + self.pan;
        Some(((self.last_canvas_rect.center() - page_origin) / self.zoom.max(0.01)).to_pos2())
    }

    pub fn clamp_pan(&mut self, viewport: Vec2, page_size: Vec2, view_mode: ViewMode) {
        if view_mode != ViewMode::Classic {
            return;
        }
        let scaled_w = page_size.x * self.zoom;
        let scaled_h = page_size.y * self.zoom;
        let max_x = ((scaled_w - viewport.x) * 0.5 + 48.0).max(0.0);
        self.pan.x = if scaled_w <= viewport.x + 8.0 {
            0.0
        } else {
            self.pan.x.clamp(-max_x, max_x)
        };
        let min_y = (viewport.y - scaled_h - 64.0).min(0.0);
        self.pan.y = self.pan.y.clamp(min_y, 0.0);
    }

    pub fn zoom_around_screen_pos(
        &mut self,
        new_zoom: f32,
        anchor_scr: Pos2,
        canvas_rect: Rect,
        page_size: Vec2,
        view_mode: ViewMode,
    ) {
        let old_origin =
            Self::page_base_origin(canvas_rect, page_size, self.zoom, view_mode) + self.pan;
        let page_pt = (anchor_scr - old_origin) / self.zoom.max(0.01);
        self.zoom = new_zoom.clamp(0.25, 3.5);
        let new_base = Self::page_base_origin(canvas_rect, page_size, self.zoom, view_mode);
        self.pan = (anchor_scr - new_base) - page_pt * self.zoom;
        self.clamp_pan(canvas_rect.size(), page_size, view_mode);
    }

    pub fn invalidate_stroke_cache(&mut self) {
        self.stroke_cache.clear();
    }

    pub fn clear_image_textures(&mut self) {
        self.image_textures.clear();
    }

    pub fn is_actively_inking(&self) -> bool {
        self.is_drawing || self.is_erasing || self.zoom_box_drawing
    }

    pub fn has_active_gesture(&self) -> bool {
        self.is_drawing
            || self.is_erasing
            || self.shape_start.is_some()
            || self.tape_start.is_some()
            || self.dragging_lasso_selection
            || self.lasso_resize_corner.is_some()
            || !self.lasso_polygon.is_empty()
    }

    pub fn insert_rendered_pdf_page(&mut self, ctx: &egui::Context, rendered: RenderedPdfPage) {
        if rendered.width == 0 || rendered.height == 0 || rendered.rgba.is_empty() {
            return;
        }
        let width_px = rendered.key.width_px;
        let img = ColorImage::from_rgba_unmultiplied([rendered.width, rendered.height], &rendered.rgba);
        let tex_name = format!(
            "pdf_{}_{}_{}",
            rendered.key.pdf_file, rendered.key.page_index, width_px
        );
        let handle = ctx.load_texture(tex_name, img, TextureOptions::LINEAR);
        let cache_key = (rendered.key.pdf_file, rendered.key.page_index);

        if width_px <= 260 {
            if !self.pdf_thumbs.contains_key(&cache_key) && self.pdf_thumb_order.len() >= 48 {
                if let Some(evicted) = self.pdf_thumb_order.pop_front() {
                    self.pdf_thumbs.remove(&evicted);
                }
            }
            self.pdf_thumb_order.retain(|k| k != &cache_key);
            self.pdf_thumb_order.push_back(cache_key.clone());
            self.pdf_thumbs.insert(cache_key, handle);
        } else {
            let keep_existing_hi_res = self
                .pdf_textures
                .get(&cache_key)
                .is_some_and(|(_, existing_w)| *existing_w > width_px);
            if keep_existing_hi_res {
                return;
            }
            if !self.pdf_textures.contains_key(&cache_key) && self.pdf_texture_order.len() >= 16 {
                if let Some(evicted) = self.pdf_texture_order.pop_front() {
                    self.pdf_textures.remove(&evicted);
                }
            }
            self.pdf_texture_order.retain(|k| k != &cache_key);
            self.pdf_texture_order.push_back(cache_key.clone());
            self.pdf_textures.insert(cache_key, (handle, width_px));
        }
    }
}

pub enum CanvasEvent {
    None,
    Mutated,
    Toast(String),
    CopySelection,
    CutSelection,
    PasteClipboard,
    SaveCustomElement(Vec<Stroke>),
    RelinkPdf(String),
    RetryPdfRender(String),
    NextPage,
    PrevPage,
}

fn get_or_build_ribbon<'a>(
    cache: &'a mut HashMap<String, (usize, StrokeRibbon)>,
    stroke: &Stroke,
) -> &'a StrokeRibbon {
    let key_len = stroke.points.len();
    let needs_rebuild = match cache.get(&stroke.id) {
        Some((len, _)) => *len != key_len,
        None => true,
    };
    if needs_rebuild {
        let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
        cache.insert(stroke.id.clone(), (key_len, ribbon));
    }
    &cache.get(&stroke.id).unwrap().1
}

fn ensure_image_texture(
    ctx: &egui::Context,
    textures: &mut HashMap<String, TextureHandle>,
    id: &str,
    base64_data: &str,
) -> Option<TextureHandle> {
    if let Some(tex) = textures.get(id) {
        return Some(tex.clone());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(base64_data)
        .ok()?;
    let dyn_img = image::load_from_memory(&bytes).ok()?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    let tex = ctx.load_texture(format!("img_{id}"), color_img, egui::TextureOptions::LINEAR);
    textures.insert(id.to_string(), tex.clone());
    Some(tex)
}

fn compute_velocity_pressure(prev: Option<Point>, x: f32, y: f32, time_ms: u64) -> f32 {
    if let Some(p) = prev {
        let dist = ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt();
        let dt = (time_ms.saturating_sub(p.time_ms)).max(8) as f32;
        let speed = dist / dt;
        let raw = (0.80 - speed * 0.12).clamp(0.32, 0.90);
        (p.pressure * 0.72 + raw * 0.28).clamp(0.28, 0.92)
    } else {
        0.55
    }
}

fn ruler_edge_for_point(x: f32, y: f32, state: &CanvasUiState) -> Option<i8> {
    if !state.ruler_enabled {
        return None;
    }
    let rad = state.ruler_angle_deg.to_radians();
    let ux = rad.cos();
    let uy = rad.sin();
    let vx = x - state.ruler_center.x;
    let vy = y - state.ruler_center.y;
    let along = vx * ux + vy * uy;
    let perp = (-vx * uy) + (vy * ux);
    if along.abs() <= 270.0 && perp.abs() <= 26.0 {
        Some(if perp >= 0.0 { 1 } else { -1 })
    } else {
        None
    }
}

fn snap_point_to_ruler(x: f32, y: f32, state: &CanvasUiState) -> (f32, f32) {
    if !state.ruler_enabled {
        return (x, y);
    }
    let edge = state
        .active_ruler_edge
        .or_else(|| ruler_edge_for_point(x, y, state));
    let Some(edge_sign) = edge else {
        return (x, y);
    };
    let rad = state.ruler_angle_deg.to_radians();
    let ux = rad.cos();
    let uy = rad.sin();
    let vx = x - state.ruler_center.x;
    let vy = y - state.ruler_center.y;
    let along = vx * ux + vy * uy;
    let edge_offset = if edge_sign >= 0 { 18.0 } else { -18.0 };
    let sx = state.ruler_center.x + along * ux - edge_offset * uy;
    let sy = state.ruler_center.y + along * uy + edge_offset * ux;
    (sx, sy)
}

fn erase_at_segment(
    page: &mut Page,
    a: (f32, f32),
    b: (f32, f32),
    radius: f32,
    stroke_eraser_mode: bool,
) -> bool {
    let active_layer = page.active_layer_id.clone();
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let dist = (dx * dx + dy * dy).sqrt();
    let step = (radius * 0.5).max(3.0);
    let steps = ((dist / step).ceil() as usize).clamp(1, 32);
    let mut any_changed = false;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let px = a.0 + dx * t;
        let py = a.1 + dy * t;
        if stroke_eraser_mode {
            let before_len = page.strokes.len();
            page.strokes.retain(|s| {
                if s.layer_id != active_layer {
                    return true;
                }
                !is_point_near_stroke(px, py, s, radius)
            });
            if page.strokes.len() != before_len {
                any_changed = true;
            }
        } else {
            let mut next_strokes = Vec::with_capacity(page.strokes.len());
            for s in page.strokes.drain(..) {
                if s.layer_id != active_layer {
                    next_strokes.push(s);
                    continue;
                }
                if let Some(frags) = erase_stroke_segments(&s, px, py, radius) {
                    any_changed = true;
                    next_strokes.extend(frags);
                } else {
                    next_strokes.push(s);
                }
            }
            page.strokes = next_strokes;
        }
    }
    any_changed
}

fn sticker_colors(kind: StickerKind) -> (Color32, Color32) {
    match kind {
        StickerKind::StickyNoteYellow => (Color32::from_rgb(254, 240, 138), Color32::from_rgb(30, 41, 59)),
        StickerKind::StickyNoteBlue => (Color32::from_rgb(191, 219, 254), Color32::from_rgb(15, 23, 42)),
        StickerKind::StickyNotePink => (Color32::from_rgb(251, 207, 232), Color32::from_rgb(30, 27, 46)),
        StickerKind::StickyNoteMint => (Color32::from_rgb(167, 243, 208), Color32::from_rgb(15, 41, 30)),
        StickerKind::BadgeImportant => (DANGER, Color32::WHITE),
        StickerKind::BadgeTodo => (ACCENT, Color32::WHITE),
        StickerKind::BadgeExam => (WARN, Color32::BLACK),
        StickerKind::BadgeIdea => (SUCCESS, Color32::WHITE),
        StickerKind::CheckBox => (Color32::from_rgb(241, 245, 249), Color32::from_rgb(15, 23, 42)),
        StickerKind::Star => (Color32::from_rgb(250, 204, 21), Color32::from_rgb(120, 53, 15)),
        StickerKind::CalloutArrow => (Color32::from_rgb(99, 102, 241), Color32::WHITE),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_stylus_canvas(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    page: &mut Page,
    style: &StrokeStyle,
    zoom_ink_style: &StrokeStyle,
    shape_kind: ShapeKind,
    view_mode: ViewMode,
    auto_snap_shapes: bool,
    scribble_to_erase: bool,
    stroke_eraser_mode: bool,
    pen_only_ink: bool,
    read_only_mode: bool,
    modal_open: bool,
    time_lapse_progress: Option<f32>,
    history: &mut PageHistory,
    state: &mut CanvasUiState,
    pdf_renderer: &mut PdfRenderWorker,
) -> CanvasEvent {
    let mut event = CanvasEvent::None;

    if state.last_page_id != page.id {
        state.last_page_id = page.id.clone();
        state.stroke_cache.clear();
        state.selection.clear();
        state.lasso_polygon.clear();
        state.active_points.clear();
        state.draw_hold_snapped = None;
        state.lasso_resize_corner = None;
        state.lasso_resize_snapshot = None;
        state.pending_focus_text_id = None;
        state.pending_focus_code_id = None;
        state.block_drag_before = None;
    }

    // Expire laser trail points after 1.6s
    state
        .laser_points
        .retain(|(_, born)| born.elapsed() < Duration::from_millis(1600));
    if !state.laser_points.is_empty() {
        ctx.request_repaint();
    }

    let canvas_rect = ui.available_rect_before_wrap();
    state.last_viewport_size = canvas_rect.size();
    state.last_canvas_rect = canvas_rect;
    let page_size = Vec2::new(page.width, page.height);
    if state.last_horiz_swipe.elapsed() > Duration::from_millis(260) {
        state.horiz_swipe_accum = 0.0;
    }
    let response = ui.allocate_rect(canvas_rect, Sense::click_and_drag());
    if !modal_open {
        response.context_menu(|ui| {
            if ui.button("Paste from Clipboard (Ctrl+V)").clicked() {
                event = CanvasEvent::PasteClipboard;
                ui.close_menu();
            }
            if !state.selection.is_empty() {
                ui.separator();
                if ui.button("Copy Selection (Ctrl+C)").clicked() {
                    event = CanvasEvent::CopySelection;
                    ui.close_menu();
                }
                if ui.button("Cut Selection (Ctrl+X)").clicked() {
                    event = CanvasEvent::CutSelection;
                    ui.close_menu();
                }
            }
        });
    }

    // Touchpad 2D pan, horizontal swipe page flip, pinch-to-zoom & mouse wheel navigation
    if response.hovered() && !modal_open {
        let (raw_scroll, smooth_scroll, zoom_delta, multi_touch, hover_pos, ctrl, shift) =
            ctx.input(|i| {
                (
                    i.raw_scroll_delta,
                    i.smooth_scroll_delta,
                    i.zoom_delta(),
                    i.multi_touch(),
                    i.pointer.hover_pos(),
                    i.modifiers.ctrl || i.modifiers.command,
                    i.modifiers.shift,
                )
            });

        if let Some(mt) = multi_touch {
            if (mt.zoom_delta - 1.0).abs() > 0.001 {
                state.zoom_around_screen_pos(
                    state.zoom * mt.zoom_delta,
                    mt.start_pos,
                    canvas_rect,
                    page_size,
                    view_mode,
                );
            }
            if mt.translation_delta.length_sq() > 0.01 {
                state.pan += mt.translation_delta;
                state.clamp_pan(canvas_rect.size(), page_size, view_mode);
            }
        } else if (zoom_delta - 1.0).abs() > 0.001 {
            let anchor = hover_pos.unwrap_or_else(|| canvas_rect.center());
            state.zoom_around_screen_pos(
                state.zoom * zoom_delta,
                anchor,
                canvas_rect,
                page_size,
                view_mode,
            );
        } else if ctrl && raw_scroll.y.abs() > 0.1 {
            let anchor = hover_pos.unwrap_or_else(|| canvas_rect.center());
            let factor = (1.0 + raw_scroll.y * 0.0018).clamp(0.82, 1.22);
            state.zoom_around_screen_pos(
                state.zoom * factor,
                anchor,
                canvas_rect,
                page_size,
                view_mode,
            );
        } else {
            let delta = if smooth_scroll.length_sq() > 0.001 {
                smooth_scroll
            } else {
                raw_scroll
            };
            if delta.length_sq() > 0.001 {
                let (dx, dy) = if shift && delta.x.abs() < 0.1 {
                    (delta.y, 0.0)
                } else {
                    (delta.x, delta.y)
                };

                let fits_width = page_size.x * state.zoom <= canvas_rect.width() + 8.0;
                if view_mode == ViewMode::Classic
                    && fits_width
                    && dx.abs() > dy.abs() * 1.4
                    && dx.abs() > 0.5
                {
                    state.horiz_swipe_accum += dx;
                    state.last_horiz_swipe = Instant::now();
                    if state.last_page_flip.elapsed() >= Duration::from_millis(350) {
                        if state.horiz_swipe_accum <= -90.0 {
                            state.horiz_swipe_accum = 0.0;
                            state.last_page_flip = Instant::now();
                            event = CanvasEvent::NextPage;
                        } else if state.horiz_swipe_accum >= 90.0 {
                            state.horiz_swipe_accum = 0.0;
                            state.last_page_flip = Instant::now();
                            event = CanvasEvent::PrevPage;
                        }
                    }
                } else {
                    state.pan.x += dx;
                    state.pan.y += dy;
                    state.clamp_pan(canvas_rect.size(), page_size, view_mode);
                }
            }
        }
    }

    let scaled_w = page_size.x * state.zoom;
    let scaled_h = page_size.y * state.zoom;
    let page_origin = CanvasUiState::page_base_origin(canvas_rect, page_size, state.zoom, view_mode)
        + state.pan;
    let page_rect = Rect::from_min_size(page_origin, Vec2::new(scaled_w, scaled_h));

    let painter = ui.painter_at(canvas_rect);

    if view_mode == ViewMode::Infinite {
        let bg_dot = ui
            .visuals()
            .widgets
            .noninteractive
            .bg_stroke
            .color
            .linear_multiply(0.35);
        let step = (48.0 * state.zoom).max(16.0);
        let start_x = canvas_rect.left() + (state.pan.x.rem_euclid(step));
        let start_y = canvas_rect.top() + (state.pan.y.rem_euclid(step));
        let mut y = start_y;
        while y < canvas_rect.bottom() {
            let mut x = start_x;
            while x < canvas_rect.right() {
                painter.circle_filled(Pos2::new(x, y), 1.0, bg_dot);
                x += step;
            }
            y += step;
        }
    }

    // Page drop shadow
    let shadow_rect = page_rect.translate(Vec2::new(0.0, 6.0));
    painter.rect_filled(
        shadow_rect.expand(4.0),
        CornerRadius::same(8),
        Color32::from_black_alpha(65),
    );

    paint_paper_template(
        &painter,
        page_rect,
        state.zoom,
        page.pattern,
        page.theme,
        false,
    );

    let mut canvas_overlay_rects: Vec<Rect> = Vec::new();
    let mut pdf_tex_local: Option<(egui::TextureId, Rect)> = None;

    if let Some(ref pdf) = page.pdf_backing {
        if let Some(ref file) = pdf.pdf_file {
            let key = (file.clone(), pdf.page_index);
            let target_w: u32 = if state.zoom > 1.45 { 2400 } else { 1400 };
            if let Some((tex, cached_w)) = state.pdf_textures.get(&key) {
                if *cached_w < target_w {
                    pdf_renderer.request_page(file.clone(), pdf.page_index, target_w);
                }
                let [tw, th] = tex.size();
                let img_rect = if tw > 0 && th > 0 {
                    let tex_aspect = th as f32 / tw as f32;
                    let try_w = page_rect.width();
                    let try_h = try_w * tex_aspect;
                    let (final_w, final_h) = if try_h <= page_rect.height() + 0.5 {
                        (try_w, try_h.min(page_rect.height()))
                    } else {
                        let fh = page_rect.height();
                        ((fh / tex_aspect).min(page_rect.width()), fh)
                    };
                    Rect::from_center_size(page_rect.center(), Vec2::new(final_w, final_h))
                } else {
                    page_rect
                };
                pdf_tex_local = Some((
                    tex.id(),
                    Rect::from_min_max(
                        Pos2::new(
                            (img_rect.left() - page_origin.x) / state.zoom,
                            (img_rect.top() - page_origin.y) / state.zoom,
                        ),
                        Pos2::new(
                            (img_rect.right() - page_origin.x) / state.zoom,
                            (img_rect.bottom() - page_origin.y) / state.zoom,
                        ),
                    ),
                ));
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else if let Some(err_msg) = pdf_renderer.error_for(file, pdf.page_index, 1400) {
                let banner_pos = Pos2::new(
                    (page_rect.left() + 24.0 * state.zoom).max(canvas_rect.left() + 12.0),
                    (page_rect.top() + 28.0 * state.zoom).max(canvas_rect.top() + 12.0),
                );
                egui::Area::new(egui::Id::new(("pdf_error_banner", &page.id)))
                    .fixed_pos(banner_pos)
                    .constrain_to(canvas_rect)
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(ui.visuals().window_fill)
                            .stroke(EguiStroke::new(1.5_f32, ACCENT))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_max_width((page_rect.width() - 48.0).clamp(240.0, 480.0));
                                ui.label(
                                    egui::RichText::new("Could not render PDF page")
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.label(egui::RichText::new(err_msg).size(11.5).weak());
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("Relink Source PDF...")
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(ACCENT),
                                        )
                                        .clicked()
                                    {
                                        event = CanvasEvent::RelinkPdf(pdf.pdf_name.clone());
                                    }
                                    if ui.button("Retry").clicked() {
                                        event = CanvasEvent::RetryPdfRender(file.clone());
                                    }
                                });
                            });
                    });
            } else {
                pdf_renderer.request_page(file.clone(), pdf.page_index, 1400);
                let chip_rect = Rect::from_center_size(
                    page_rect.center(),
                    Vec2::new(210.0, 34.0),
                );
                painter.rect_filled(
                    chip_rect,
                    CornerRadius::same(8),
                    Color32::from_rgba_unmultiplied(40, 39, 38, 190),
                );
                painter.text(
                    chip_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("Rendering PDF page {}...", pdf.page_index + 1),
                    FontId::proportional(12.5),
                    Color32::from_rgb(245, 240, 232),
                );
            }
        } else {
            // Legacy imported PDF without cached file backing: offer in-place Relink + text fallback
            let banner_pos = Pos2::new(
                (page_rect.left() + 18.0 * state.zoom).max(canvas_rect.left() + 12.0),
                (page_rect.top() + 14.0 * state.zoom).max(canvas_rect.top() + 12.0),
            );
            egui::Area::new(egui::Id::new(("pdf_relink_banner", &page.id)))
                .fixed_pos(banner_pos)
                .constrain_to(canvas_rect)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().window_fill)
                        .stroke(EguiStroke::new(1.5_f32, ACCENT))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_max_width((page_rect.width() - 36.0).clamp(280.0, 560.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} (Page {}): PDF source file is not linked (images & diagrams require the original PDF).",
                                        pdf.pdf_name,
                                        pdf.page_index + 1
                                    ))
                                    .size(11.5),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Relink Source PDF...")
                                                .size(11.5)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    event = CanvasEvent::RelinkPdf(pdf.pdf_name.clone());
                                }
                            });
                        });
                });
            if !pdf.extracted_text.is_empty() {
                let wrap_w = (page_rect.width() - 48.0 * state.zoom).max(120.0);
                let galley = painter.layout(
                    pdf.extracted_text.chars().take(1800).collect(),
                    FontId::proportional((12.0 * state.zoom).clamp(9.5, 16.0)),
                    Color32::from_rgb(40, 39, 38),
                    wrap_w,
                );
                painter.galley(
                    page_rect.min + Vec2::new(24.0 * state.zoom, 78.0 * state.zoom),
                    galley,
                    Color32::from_rgb(40, 39, 38),
                );
            }
        }
    }

    let visible_layers: HashMap<String, f32> = page
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| (l.id.clone(), l.opacity))
        .collect();

    if state.image_textures.len() > 48 {
        let keep_ids: HashSet<&str> = page.images.iter().map(|i| i.id.as_str()).collect();
        state.image_textures.retain(|k, _| keep_ids.contains(k.as_str()));
    }
    for img in &page.images {
        let Some(&layer_opacity) = visible_layers.get(img.layer_id.as_str()) else {
            continue;
        };
        if let Some(tex) = ensure_image_texture(ctx, &mut state.image_textures, &img.id, &img.base64_data) {
            let r = Rect::from_min_size(
                Pos2::new(
                    page_origin.x + img.x * state.zoom,
                    page_origin.y + img.y * state.zoom,
                ),
                Vec2::new(img.width * state.zoom, img.height * state.zoom),
            );
            let tint = Color32::from_white_alpha((layer_opacity.clamp(0.0, 1.0) * 255.0).round() as u8);
            painter.image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                tint,
            );
        }
    }

    // Strokes
    let total_strokes = page.strokes.len();
    let visible_stroke_limit = match time_lapse_progress {
        Some(p) if p < 0.999 => ((total_strokes as f32) * p).ceil() as usize,
        _ => total_strokes,
    };

    for layer in &page.layers {
        if !layer.visible {
            continue;
        }
        for stroke in page
            .strokes
            .iter()
            .take(visible_stroke_limit)
            .filter(|s| s.layer_id == layer.id)
        {
            let ribbon = get_or_build_ribbon(&mut state.stroke_cache, stroke);
            let mut color = stroke_color_with_opacity(&stroke.style, layer.opacity);
            if state.selection.stroke_ids.contains(&stroke.id) {
                color = ACCENT;
            }
            let mesh = ribbon_to_egui_mesh(ribbon, color, page_origin, state.zoom);
            if !mesh.indices.is_empty() {
                painter.add(Shape::mesh(mesh));
            }
        }
    }

    // Live stroke preview
    if state.is_drawing && !state.active_points.is_empty() && style.pen_type.is_ink_tool() {
        let ribbon = build_stroke_ribbon(&state.active_points, style);
        let color = stroke_color_with_opacity(style, 1.0);
        let mesh = ribbon_to_egui_mesh(&ribbon, color, page_origin, state.zoom);
        if !mesh.indices.is_empty() {
            painter.add(Shape::mesh(mesh));
        }
    }

    // Live shape preview
    let shift_held = ctx.input(|i| i.modifiers.shift);
    if let (Some(a), Some(b_raw)) = (state.shape_start, state.shape_end) {
        let b = if shift_held {
            constrain_shape_end(shape_kind, a, b_raw)
        } else {
            b_raw
        };
        let pts = generate_shape_points(shape_kind, a, b);
        let preview_style = StrokeStyle {
            pen_type: PenType::Ballpoint,
            color: style.color,
            size: style.size,
            opacity: 0.75,
        };
        let ribbon = build_stroke_ribbon(&pts, &preview_style);
        let mesh = ribbon_to_egui_mesh(
            &ribbon,
            stroke_color_with_opacity(&preview_style, 1.0),
            page_origin,
            state.zoom,
        );
        if !mesh.indices.is_empty() {
            painter.add(Shape::mesh(mesh));
        }
    }

    // Live tape placement preview
    if let (Some(a), Some(b)) = (state.tape_start, state.tape_end) {
        let preview_rect = Rect::from_two_pos(
            Pos2::new(page_origin.x + a.x * state.zoom, page_origin.y + a.y * state.zoom),
            Pos2::new(page_origin.x + b.x * state.zoom, page_origin.y + b.y * state.zoom),
        );
        painter.rect_filled(
            preview_rect,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(99, 102, 241, 180),
        );
    }

    // Notability-style Active-Recall Tape Strips
    let mut tape_delete: Option<String> = None;
    let mut tape_toggled = false;
    for tape in &mut page.tape_strips {
        if !visible_layers.contains_key(tape.layer_id.as_str()) {
            continue;
        }
        let r = Rect::from_min_size(
            Pos2::new(
                page_origin.x + tape.x * state.zoom,
                page_origin.y + tape.y * state.zoom,
            ),
            Vec2::new(tape.width * state.zoom, tape.height * state.zoom),
        );
        if tape.revealed {
            painter.rect_filled(
                r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(tape.color[0], tape.color[1], tape.color[2], 32),
            );
            painter.rect_stroke(
                r,
                CornerRadius::same(4),
                EguiStroke::new(1.5_f32, to_color32(tape.color)),
                egui::StrokeKind::Inside,
            );
        } else {
            painter.rect_filled(
                r,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(tape.color[0], tape.color[1], tape.color[2], 242),
            );
            // Subtle diagonal study stripe texture
            let step = (14.0 * state.zoom).max(6.0);
            let mut sx = r.left();
            while sx < r.right() {
                let x2 = (sx + r.height() * 0.6).min(r.right());
                painter.line_segment(
                    [Pos2::new(sx, r.bottom()), Pos2::new(x2, r.top())],
                    EguiStroke::new(1.5_f32, Color32::from_white_alpha(38)),
                );
                sx += step;
            }
            let badge_w = (r.width() - 16.0).clamp(40.0, 148.0);
            let badge_rect = Rect::from_center_size(r.center(), Vec2::new(badge_w, 18.0));
            painter.rect_filled(
                badge_rect,
                CornerRadius::same(4),
                Color32::from_rgba_unmultiplied(15, 23, 42, 165),
            );
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                "TAPE (Click to Reveal)",
                FontId::proportional((10.5 * state.zoom).clamp(8.5, 12.0)),
                Color32::WHITE,
            );
        }

        // Interactive click to flip + small delete chip when Tape tool active
        if (style.pen_type == PenType::Tape || style.pen_type == PenType::Pan || read_only_mode)
            && !modal_open
        {
            let id = egui::Id::new(("tape_btn", &tape.id));
            let tap_resp = ui.interact(r, id, Sense::click());
            if tap_resp.clicked() {
                tape.revealed = !tape.revealed;
                tape_toggled = true;
            }
            if tap_resp.secondary_clicked() {
                tape_delete = Some(tape.id.clone());
            }
        }
    }
    if tape_toggled {
        page.touch();
        event = CanvasEvent::Mutated;
    }
    if let Some(id) = tape_delete {
        let before = PageContentState::capture(page);
        page.tape_strips.retain(|t| t.id != id);
        page.touch();
        history.push(&page.id, before);
        event = CanvasEvent::Mutated;
    }

    // GoodNotes Stickers & Sticky Notes
    let mut sticker_delete: Option<String> = None;
    let mut sticker_drag_started: Option<(String, f32, f32)> = None;
    let mut sticker_drag_stopped = false;
    let mut sticker_edited = false;
    let mut pending_history_push: Option<PageContentState> = None;
    let mut sticker_focus_capture: Option<(String, String)> = None;
    let mut sticker_cb_toggled: Option<(String, bool)> = None;
    for st in &mut page.stickers {
        if !visible_layers.contains_key(st.layer_id.as_str()) {
            continue;
        }
        let pos = Pos2::new(
            page_origin.x + st.x * state.zoom,
            page_origin.y + st.y * state.zoom,
        );
        let (bg, fg) = sticker_colors(st.kind);
        let st_area = egui::Area::new(egui::Id::new(("sticker_area", &st.id)))
            .fixed_pos(pos)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let w = (st.width * state.zoom).max(48.0);
                egui::Frame::new()
                    .fill(bg)
                    .stroke(EguiStroke::new(1.0_f32, Color32::from_black_alpha(40)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(7))
                    .show(ui, |ui| {
                        ui.set_width(w);
                        if !read_only_mode {
                            ui.horizontal(|ui| {
                                let drag = ui
                                    .add(egui::Label::new(egui::RichText::new("::").color(fg)).sense(Sense::drag()))
                                    .on_hover_text("Drag sticker");
                                let start_xy = (st.x, st.y);
                                if drag.drag_started() {
                                    sticker_drag_started = Some((st.id.clone(), start_xy.0, start_xy.1));
                                }
                                if drag.dragged() {
                                    st.x += drag.drag_delta().x / state.zoom;
                                    st.y += drag.drag_delta().y / state.zoom;
                                    sticker_edited = true;
                                    event = CanvasEvent::Mutated;
                                }
                                if drag.drag_stopped() {
                                    sticker_drag_stopped = true;
                                }
                                if !st.kind.is_editable() {
                                    ui.label(
                                        egui::RichText::new(match st.kind {
                                            StickerKind::Star => "*",
                                            _ => st.kind.label(),
                                        })
                                        .color(fg)
                                        .strong()
                                        .size((12.5 * state.zoom).clamp(9.0, 16.0)),
                                    );
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button(egui::RichText::new("x").color(fg)).clicked() {
                                        sticker_delete = Some(st.id.clone());
                                    }
                                });
                            });
                        } else if !st.kind.is_editable() {
                            ui.label(
                                egui::RichText::new(match st.kind {
                                    StickerKind::Star => "*",
                                    _ => st.kind.label(),
                                })
                                .color(fg)
                                .strong()
                                .size((12.5 * state.zoom).clamp(9.0, 16.0)),
                            );
                        }
                        if st.kind == StickerKind::CheckBox {
                            ui.horizontal(|ui| {
                                if read_only_mode {
                                    let mark = if st.checked { "☑" } else { "☐" };
                                    ui.label(
                                        egui::RichText::new(format!("{mark} {}", st.text))
                                            .color(fg)
                                            .size((12.5 * state.zoom).clamp(9.0, 24.0)),
                                    );
                                } else {
                                    let pre_cb_checked = st.checked;
                                    if ui.checkbox(&mut st.checked, "").changed() {
                                        sticker_cb_toggled = Some((st.id.clone(), pre_cb_checked));
                                        sticker_edited = true;
                                        event = CanvasEvent::Mutated;
                                    }
                                    let pre_text = st.text.clone();
                                    let edit = ui.add(
                                        egui::TextEdit::singleline(&mut st.text)
                                            .text_color(fg)
                                            .font(FontId::proportional((12.5 * state.zoom).clamp(9.0, 24.0)))
                                            .desired_width((w - 36.0).max(40.0))
                                            .frame(false),
                                    );
                                    if edit.gained_focus() {
                                        sticker_focus_capture = Some((st.id.clone(), pre_text.clone()));
                                    }
                                    if edit.changed() {
                                        if let Some((ref id, ref s, ref mut pushed)) = state.editing_block_snapshot {
                                            if id == &st.id && !*pushed {
                                                *pushed = true;
                                                pending_history_push = Some(s.clone());
                                            }
                                        } else {
                                            sticker_focus_capture = Some((st.id.clone(), pre_text.clone()));
                                        }
                                        sticker_edited = true;
                                        event = CanvasEvent::Mutated;
                                    }
                                    if edit.lost_focus()
                                        && state.editing_block_snapshot.as_ref().is_some_and(|(id, _, _)| id == &st.id)
                                    {
                                        state.editing_block_snapshot = None;
                                    }
                                }
                            });
                        } else if st.kind.is_editable() {
                            if read_only_mode {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&st.text)
                                            .color(fg)
                                            .size((12.5 * state.zoom).clamp(9.0, 24.0)),
                                    )
                                    .wrap(),
                                );
                            } else {
                                let pre_text = st.text.clone();
                                let edit = ui.add(
                                    egui::TextEdit::multiline(&mut st.text)
                                        .desired_rows(3)
                                        .desired_width((w - 10.0).max(50.0))
                                        .font(FontId::proportional((12.5 * state.zoom).clamp(9.0, 24.0)))
                                        .text_color(fg)
                                        .frame(false),
                                );
                                if edit.gained_focus() {
                                    sticker_focus_capture = Some((st.id.clone(), pre_text.clone()));
                                }
                                if edit.changed() {
                                    if let Some((ref id, ref s, ref mut pushed)) = state.editing_block_snapshot {
                                        if id == &st.id && !*pushed {
                                            *pushed = true;
                                            pending_history_push = Some(s.clone());
                                        }
                                    } else {
                                        sticker_focus_capture = Some((st.id.clone(), pre_text.clone()));
                                    }
                                    sticker_edited = true;
                                    event = CanvasEvent::Mutated;
                                }
                                if edit.lost_focus()
                                    && state.editing_block_snapshot.as_ref().is_some_and(|(id, _, _)| id == &st.id)
                                {
                                    state.editing_block_snapshot = None;
                                }
                            }
                        }
                    });
            });
        canvas_overlay_rects.push(st_area.response.rect);
    }
    if let Some((sid, pre_checked)) = sticker_cb_toggled {
        let mut snap = PageContentState::capture(page);
        if let Some(s) = snap.stickers.iter_mut().find(|s| s.id == sid) {
            s.checked = pre_checked;
        }
        history.push(&page.id, snap);
    }
    if let Some((sid, pre_text)) = sticker_focus_capture {
        let mut snap = PageContentState::capture(page);
        if let Some(s) = snap.stickers.iter_mut().find(|s| s.id == sid) {
            s.text = pre_text;
        }
        if pending_history_push.is_none() {
            pending_history_push = Some(snap.clone());
        }
        state.editing_block_snapshot = Some((sid, snap, true));
    }
    if let Some(before) = pending_history_push.take() {
        history.push(&page.id, before);
    }
    if let Some((sid, orig_x, orig_y)) = sticker_drag_started {
        let mut before = PageContentState::capture(page);
        if let Some(s) = before.stickers.iter_mut().find(|s| s.id == sid) {
            s.x = orig_x;
            s.y = orig_y;
        }
        state.block_drag_before = Some(before);
    }
    if sticker_edited {
        page.touch();
    }
    if sticker_drag_stopped {
        if let Some(before) = state.block_drag_before.take() {
            history.push(&page.id, before);
            page.touch();
        }
    }
    if let Some(id) = sticker_delete {
        let before = PageContentState::capture(page);
        page.stickers.retain(|s| s.id != id);
        page.touch();
        history.push(&page.id, before);
        event = CanvasEvent::Mutated;
    }

    // Live lasso polygon preview (dashed polyline)
    if state.lasso_polygon.len() >= 2 {
        let screen_pts: Vec<Pos2> = state
            .lasso_polygon
            .iter()
            .map(|p| Pos2::new(page_origin.x + p.x * state.zoom, page_origin.y + p.y * state.zoom))
            .collect();
        for (i, w) in screen_pts.windows(2).enumerate() {
            if i % 2 == 0 {
                painter.line_segment([w[0], w[1]], EguiStroke::new(1.8_f32, ACCENT));
            }
        }
    }

    // Selected lasso dashed bounding box, 4 corner resize handles, & GoodNotes contextual action bar
    let mut handle_rects: [Rect; 4] = [Rect::NOTHING; 4];
    let mut selection_screen_rect: Option<Rect> = None;
    let mut selection_bbox_local: Option<crate::engine::ink::BBox> = None;
    if !state.selection.is_empty() {
        let selected_count = state.selection.total_count();
        if let Some(mut bbox) = selection_bounding_box(page, &state.selection) {
            for tid in &state.selection.text_ids {
                if let (Some(tb), Some(&mh)) = (
                    page.text_blocks.iter().find(|t| &t.id == tid),
                    state.tb_measured_heights.get(tid),
                ) {
                    bbox.max_y = bbox.max_y.max(tb.y + mh);
                }
            }
            selection_bbox_local = Some(bbox);
            let sel_rect = Rect::from_min_max(
                Pos2::new(
                    page_origin.x + (bbox.min_x - 8.0) * state.zoom,
                    page_origin.y + (bbox.min_y - 8.0) * state.zoom,
                ),
                Pos2::new(
                    page_origin.x + (bbox.max_x + 8.0) * state.zoom,
                    page_origin.y + (bbox.max_y + 8.0) * state.zoom,
                ),
            );
            selection_screen_rect = Some(sel_rect);
            painter.add(Shape::dashed_line(
                &[
                    sel_rect.left_top(),
                    sel_rect.right_top(),
                    sel_rect.right_bottom(),
                    sel_rect.left_bottom(),
                    sel_rect.left_top(),
                ],
                EguiStroke::new(1.6_f32, ACCENT),
                6.0,
                4.0,
            ));

            let corners = [
                sel_rect.left_top(),
                sel_rect.right_top(),
                sel_rect.left_bottom(),
                sel_rect.right_bottom(),
            ];
            let hover_pos_now = ctx.input(|i| i.pointer.hover_pos());
            for (ci, &cpos) in corners.iter().enumerate() {
                handle_rects[ci] = Rect::from_center_size(cpos, Vec2::splat(22.0));
                let is_hovered = hover_pos_now.is_some_and(|hp| handle_rects[ci].contains(hp));
                let fill = if is_hovered || state.lasso_resize_corner == Some(ci as u8) {
                    ACCENT
                } else {
                    Color32::WHITE
                };
                painter.circle_filled(cpos, 6.5, fill);
                painter.circle_stroke(cpos, 6.5, EguiStroke::new(1.8_f32, ACCENT));
            }

            let est_bar_w = 240.0_f32;
            let bar_pos = Pos2::new(
                clamp_safe(
                    sel_rect.left(),
                    canvas_rect.left() + 8.0,
                    canvas_rect.right() - est_bar_w,
                ),
                clamp_safe(
                    sel_rect.top() - 40.0,
                    canvas_rect.top() + 8.0,
                    canvas_rect.bottom() - 40.0,
                ),
            );
            let show_color_btn =
                !state.selection.stroke_ids.is_empty() || !state.selection.text_ids.is_empty();
            let lasso_bar = egui::Area::new(egui::Id::new("lasso_floating_actions"))
                .fixed_pos(bar_pos)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().window_fill)
                        .stroke(EguiStroke::new(1.2_f32, ACCENT))
                        .corner_radius(CornerRadius::same(10))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 12,
                            spread: 0,
                            color: Color32::from_black_alpha(70),
                        })
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{selected_count} sel"))
                                        .size(11.5)
                                        .strong(),
                                );
                                if ui
                                    .small_button("Copy")
                                    .on_hover_text("Copy selection (Ctrl+C)")
                                    .clicked()
                                {
                                    event = CanvasEvent::CopySelection;
                                }
                                if ui
                                    .small_button("Duplicate")
                                    .clicked()
                                {
                                    let before = PageContentState::capture(page);
                                    let new_sel =
                                        duplicate_selection(page, &state.selection, 24.0, 24.0);
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.selection = new_sel;
                                    state.invalidate_stroke_cache();
                                    event = CanvasEvent::Mutated;
                                }
                                if show_color_btn
                                    && ui
                                        .small_button("Color")
                                        .on_hover_text("Apply active ink color")
                                        .clicked()
                                {
                                    let before = PageContentState::capture(page);
                                    recolor_selection(page, &state.selection, style.color);
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.invalidate_stroke_cache();
                                    event = CanvasEvent::Mutated;
                                }
                                if !state.selection.stroke_ids.is_empty()
                                    && ui
                                        .small_button("Save El")
                                        .on_hover_text("Save strokes to Elements")
                                        .clicked()
                                {
                                    let norm = normalize_strokes_for_element(
                                        &page.strokes,
                                        &state.selection.stroke_ids,
                                    );
                                    if !norm.is_empty() {
                                        event = CanvasEvent::SaveCustomElement(norm);
                                    }
                                }
                                if ui
                                    .small_button(egui::RichText::new("Delete").color(DANGER))
                                    .clicked()
                                {
                                    let before = PageContentState::capture(page);
                                    delete_selection(page, &state.selection);
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.selection.clear();
                                    event = CanvasEvent::Mutated;
                                }
                                if ui.small_button("x").clicked() {
                                    state.selection.clear();
                                }
                            });
                        });
                });
            canvas_overlay_rects.push(lasso_bar.response.rect);
        }
    }

    // Interactive TextBlocks overlay
    let mut tb_delete: Option<String> = None;
    let mut tb_drag_started: Option<(String, f32, f32)> = None;
    let mut tb_drag_stopped = false;
    let mut tb_edited = false;
    let mut tb_history_push: Option<PageContentState> = None;
    let mut tb_focus_capture: Option<(String, String)> = None;
    for tb in &mut page.text_blocks {
        if !visible_layers.contains_key(tb.layer_id.as_str()) {
            continue;
        }
        let pos = Pos2::new(
            page_origin.x + tb.x * state.zoom,
            page_origin.y + tb.y * state.zoom,
        );
        let tb_id_key = tb.id.clone();
        let tb_font = FontId::proportional((tb.font_size * state.zoom).clamp(8.0, 120.0));
        let tb_area_resp = egui::Area::new(egui::Id::new(("tb_area", &tb.id)))
            .fixed_pos(pos)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let block_w = (tb.width * state.zoom).max(120.0);
                egui::Frame::new()
                    .fill(if read_only_mode {
                        Color32::TRANSPARENT
                    } else {
                        Color32::from_rgba_unmultiplied(15, 23, 42, 18)
                    })
                    .stroke(if read_only_mode {
                        EguiStroke::NONE
                    } else {
                        EguiStroke::new(1.0_f32, Color32::from_rgba_unmultiplied(99, 102, 241, 70))
                    })
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(block_w);
                        if !read_only_mode {
                            ui.horizontal(|ui| {
                                let drag_resp = ui
                                    .add(
                                        egui::Label::new(egui::RichText::new("::").weak())
                                            .sense(Sense::drag()),
                                    )
                                    .on_hover_text("Drag text block");
                                let start_xy = (tb.x, tb.y);
                                if drag_resp.drag_started() {
                                    tb_drag_started = Some((tb.id.clone(), start_xy.0, start_xy.1));
                                }
                                if drag_resp.dragged() {
                                    tb.x += drag_resp.drag_delta().x / state.zoom;
                                    tb.y += drag_resp.drag_delta().y / state.zoom;
                                    tb_edited = true;
                                    event = CanvasEvent::Mutated;
                                }
                                if drag_resp.drag_stopped() {
                                    tb_drag_stopped = true;
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("x").clicked() {
                                        tb_delete = Some(tb.id.clone());
                                    }
                                });
                            });
                        }
                        if read_only_mode {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&tb.text)
                                        .font(tb_font)
                                        .color(to_color32(tb.color)),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        } else {
                            let pre_text = tb.text.clone();
                            let edit = ui.add(
                                egui::TextEdit::multiline(&mut tb.text)
                                    .font(tb_font)
                                    .desired_width(block_w - 8.0)
                                    .desired_rows(2)
                                    .hint_text("Type note...")
                                    .text_color(to_color32(tb.color))
                                    .frame(false),
                            );
                            if state.pending_focus_text_id.as_deref() == Some(tb.id.as_str()) {
                                edit.request_focus();
                                state.pending_focus_text_id = None;
                            }
                            if edit.gained_focus() {
                                tb_focus_capture = Some((tb.id.clone(), pre_text.clone()));
                            }
                            if edit.changed() {
                                if let Some((ref id, ref s, ref mut pushed)) = state.editing_block_snapshot {
                                    if id == &tb.id && !*pushed {
                                        *pushed = true;
                                        tb_history_push = Some(s.clone());
                                    }
                                } else {
                                    tb_focus_capture = Some((tb.id.clone(), pre_text.clone()));
                                }
                                tb_edited = true;
                                event = CanvasEvent::Mutated;
                            }
                            if edit.lost_focus()
                                && state.editing_block_snapshot.as_ref().is_some_and(|(id, _, _)| id == &tb.id)
                            {
                                state.editing_block_snapshot = None;
                            }
                        }
                    });
            });
        canvas_overlay_rects.push(tb_area_resp.response.rect);
        let local_h = (tb_area_resp.response.rect.height() / state.zoom).clamp(40.0, 800.0);
        state.tb_measured_heights.insert(tb_id_key, local_h);
    }
    if let Some((tid, pre_text)) = tb_focus_capture {
        let mut snap = PageContentState::capture(page);
        if let Some(t) = snap.text_blocks.iter_mut().find(|t| t.id == tid) {
            t.text = pre_text;
        }
        if tb_history_push.is_none() {
            tb_history_push = Some(snap.clone());
        }
        state.editing_block_snapshot = Some((tid, snap, true));
    }
    if let Some(before) = tb_history_push.take() {
        history.push(&page.id, before);
    }
    if let Some((tid, orig_x, orig_y)) = tb_drag_started {
        let mut before = PageContentState::capture(page);
        if let Some(t) = before.text_blocks.iter_mut().find(|t| t.id == tid) {
            t.x = orig_x;
            t.y = orig_y;
        }
        state.block_drag_before = Some(before);
    }
    if tb_edited {
        page.touch();
    }
    if tb_drag_stopped {
        if let Some(before) = state.block_drag_before.take() {
            history.push(&page.id, before);
            page.touch();
        }
    }
    if let Some(id) = tb_delete {
        let before = PageContentState::capture(page);
        page.text_blocks.retain(|t| t.id != id);
        page.touch();
        history.push(&page.id, before);
        event = CanvasEvent::Mutated;
    }

    // Interactive CodeBlocks overlay
    let mut cb_delete: Option<String> = None;
    let mut cb_drag_started: Option<(String, f32, f32)> = None;
    let mut cb_drag_stopped = false;
    let mut cb_edited = false;
    let mut cb_history_push: Option<PageContentState> = None;
    let mut cb_focus_capture: Option<(String, String, bool)> = None;
    for cb in &mut page.code_blocks {
        if !visible_layers.contains_key(cb.layer_id.as_str()) {
            continue;
        }
        let pos = Pos2::new(
            page_origin.x + cb.x * state.zoom,
            page_origin.y + cb.y * state.zoom,
        );
        let cb_font = FontId::monospace((12.5 * state.zoom).clamp(8.0, 48.0));
        let cb_area_resp = egui::Area::new(egui::Id::new(("cb_area", &cb.id)))
            .fixed_pos(pos)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let block_w = (cb.width * state.zoom).max(180.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 23, 42))
                    .stroke(EguiStroke::new(1.0_f32, Color32::from_rgb(51, 65, 85)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        // Force dark editor background so light-colored code stays legible in Paper Light theme.
                        let code_bg = Color32::from_rgb(24, 33, 52);
                        let vis = ui.visuals_mut();
                        vis.extreme_bg_color = code_bg;
                        vis.widgets.inactive.bg_fill = code_bg;
                        vis.widgets.hovered.bg_fill = Color32::from_rgb(30, 41, 64);
                        vis.widgets.active.bg_fill = Color32::from_rgb(30, 41, 64);
                        vis.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(226, 232, 240);
                        ui.set_width(block_w);
                        ui.horizontal(|ui| {
                            if !read_only_mode {
                                let drag_resp = ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new("::").color(Color32::GRAY),
                                        )
                                        .sense(Sense::drag()),
                                    )
                                    .on_hover_text("Drag code block");
                                let start_xy = (cb.x, cb.y);
                                if drag_resp.drag_started() {
                                    cb_drag_started = Some((cb.id.clone(), start_xy.0, start_xy.1));
                                }
                                if drag_resp.dragged() {
                                    let max_x = (page.width - cb.width - 8.0).max(8.0);
                                    let max_y = (page.height - cb.height - 8.0).max(8.0);
                                    cb.x = (cb.x + drag_resp.drag_delta().x / state.zoom).clamp(8.0, max_x);
                                    cb.y = (cb.y + drag_resp.drag_delta().y / state.zoom).clamp(8.0, max_y);
                                    cb_edited = true;
                                    event = CanvasEvent::Mutated;
                                }
                                if drag_resp.drag_stopped() {
                                    cb_drag_stopped = true;
                                }
                                let pre_lang = cb.language.clone();
                                let lang_edit = ui.add(
                                    egui::TextEdit::singleline(&mut cb.language)
                                        .desired_width(64.0)
                                        .text_color(Color32::from_rgb(129, 140, 248)),
                                );
                                if lang_edit.gained_focus() {
                                    cb_focus_capture = Some((cb.id.clone(), pre_lang.clone(), true));
                                }
                                if lang_edit.changed() {
                                    let key = format!("{}:lang", cb.id);
                                    if let Some((ref id, ref s, ref mut pushed)) = state.editing_block_snapshot {
                                        if id == &key && !*pushed {
                                            *pushed = true;
                                            cb_history_push = Some(s.clone());
                                        }
                                    } else {
                                        cb_focus_capture = Some((cb.id.clone(), pre_lang.clone(), true));
                                    }
                                    cb_edited = true;
                                    event = CanvasEvent::Mutated;
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new(&cb.language)
                                        .color(Color32::from_rgb(129, 140, 248))
                                        .size(11.5),
                                );
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if !read_only_mode
                                    && ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new("x")
                                                    .size(11.0)
                                                    .color(Color32::from_rgb(226, 232, 240)),
                                            )
                                            .fill(Color32::from_rgb(44, 56, 82))
                                            .small(),
                                        )
                                        .clicked()
                                {
                                    cb_delete = Some(cb.id.clone());
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("Copy")
                                                .size(11.0)
                                                .color(Color32::from_rgb(226, 232, 240)),
                                        )
                                        .fill(Color32::from_rgb(44, 56, 82))
                                        .small(),
                                    )
                                    .on_hover_text("Copy code")
                                    .clicked()
                                {
                                    ui.ctx().copy_text(cb.code.clone());
                                }
                            });
                        });
                        if read_only_mode {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&cb.code)
                                        .font(cb_font)
                                        .color(Color32::from_rgb(226, 232, 240)),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        } else {
                            let pre_code = cb.code.clone();
                            let edit = ui.add(
                                egui::TextEdit::multiline(&mut cb.code)
                                    .code_editor()
                                    .font(cb_font)
                                    .hint_text("// write code...")
                                    .desired_width(block_w - 10.0)
                                    .desired_rows(4)
                                    .text_color(Color32::from_rgb(226, 232, 240)),
                            );
                            if state.pending_focus_code_id.as_deref() == Some(cb.id.as_str()) {
                                edit.request_focus();
                                state.pending_focus_code_id = None;
                            }
                            if edit.gained_focus() {
                                cb_focus_capture = Some((cb.id.clone(), pre_code.clone(), false));
                            }
                            if edit.changed() {
                                if let Some((ref id, ref s, ref mut pushed)) = state.editing_block_snapshot {
                                    if id == &cb.id && !*pushed {
                                        *pushed = true;
                                        cb_history_push = Some(s.clone());
                                    }
                                } else {
                                    cb_focus_capture = Some((cb.id.clone(), pre_code.clone(), false));
                                }
                                cb_edited = true;
                                event = CanvasEvent::Mutated;
                            }
                            if edit.lost_focus()
                                && state.editing_block_snapshot.as_ref().is_some_and(|(id, _, _)| id == &cb.id)
                            {
                                state.editing_block_snapshot = None;
                            }
                        }
                    });
            });
        canvas_overlay_rects.push(cb_area_resp.response.rect);
    }
    if let Some((cid, prev_val, is_lang)) = cb_focus_capture {
        let mut snap = PageContentState::capture(page);
        if let Some(c) = snap.code_blocks.iter_mut().find(|c| c.id == cid) {
            if is_lang {
                c.language = prev_val;
            } else {
                c.code = prev_val;
            }
        }
        if cb_history_push.is_none() {
            cb_history_push = Some(snap.clone());
        }
        let key = if is_lang { format!("{cid}:lang") } else { cid };
        state.editing_block_snapshot = Some((key, snap, true));
    }
    if let Some(before) = cb_history_push.take() {
        history.push(&page.id, before);
    }
    if let Some((cid, orig_x, orig_y)) = cb_drag_started {
        let mut before = PageContentState::capture(page);
        if let Some(c) = before.code_blocks.iter_mut().find(|c| c.id == cid) {
            c.x = orig_x;
            c.y = orig_y;
        }
        state.block_drag_before = Some(before);
    }
    if cb_edited {
        page.touch();
    }
    if cb_drag_stopped {
        if let Some(before) = state.block_drag_before.take() {
            history.push(&page.id, before);
            page.touch();
        }
    }
    if let Some(id) = cb_delete {
        let before = PageContentState::capture(page);
        page.code_blocks.retain(|c| c.id != id);
        page.touch();
        history.push(&page.id, before);
        event = CanvasEvent::Mutated;
    }

    // Concepts-style Precision Straightedge Ruler
    if state.ruler_enabled {
        let rad = state.ruler_angle_deg.to_radians();
        let ux = rad.cos();
        let uy = rad.sin();
        let nx = -uy;
        let ny = ux;
        let half_len = 260.0 * state.zoom;
        let half_thick = 18.0 * state.zoom;
        let center_scr = Pos2::new(
            page_origin.x + state.ruler_center.x * state.zoom,
            page_origin.y + state.ruler_center.y * state.zoom,
        );
        let p0 = Pos2::new(center_scr.x - ux * half_len + nx * half_thick, center_scr.y - uy * half_len + ny * half_thick);
        let p1 = Pos2::new(center_scr.x + ux * half_len + nx * half_thick, center_scr.y + uy * half_len + ny * half_thick);
        let p2 = Pos2::new(center_scr.x + ux * half_len - nx * half_thick, center_scr.y + uy * half_len - ny * half_thick);
        let p3 = Pos2::new(center_scr.x - ux * half_len - nx * half_thick, center_scr.y - uy * half_len - ny * half_thick);
        painter.add(Shape::convex_polygon(
            vec![p0, p1, p2, p3],
            Color32::from_rgba_unmultiplied(59, 130, 246, 42),
            EguiStroke::new(1.5_f32, Color32::from_rgb(37, 99, 235)),
        ));
        // Ruler tick marks along top and bottom edges (keeps center clear for reading PDF/notes)
        let tick_count = 24;
        for i in 1..tick_count {
            let offset = -half_len + (i as f32 / tick_count as f32) * (2.0 * half_len);
            let tick_len = if i % 4 == 0 { 8.5 * state.zoom } else { 4.5 * state.zoom };
            let tick_col = Color32::from_rgba_unmultiplied(30, 58, 138, 175);
            let tx_top = center_scr.x + ux * offset + nx * half_thick;
            let ty_top = center_scr.y + uy * offset + ny * half_thick;
            painter.line_segment(
                [Pos2::new(tx_top, ty_top), Pos2::new(tx_top - nx * tick_len, ty_top - ny * tick_len)],
                EguiStroke::new(1.0_f32, tick_col),
            );
            let tx_bot = center_scr.x + ux * offset - nx * half_thick;
            let ty_bot = center_scr.y + uy * offset - ny * half_thick;
            painter.line_segment(
                [Pos2::new(tx_bot, ty_bot), Pos2::new(tx_bot + nx * tick_len, ty_bot + ny * tick_len)],
                EguiStroke::new(1.0_f32, tick_col),
            );
        }

        let ruler_ctrl_pos = Pos2::new(
            clamp_safe(center_scr.x - 165.0, canvas_rect.left() + 8.0, canvas_rect.right() - 340.0),
            clamp_safe(center_scr.y + half_thick + 8.0, canvas_rect.top() + 8.0, canvas_rect.bottom() - 42.0),
        );
        let ruler_ctrl_area = egui::Area::new(egui::Id::new("concepts_ruler_controls"))
            .fixed_pos(ruler_ctrl_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().window_fill)
                    .stroke(EguiStroke::new(1.0_f32, ACCENT))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let drag = ui
                                .add(egui::Label::new(egui::RichText::new("Move").strong()).sense(Sense::drag()))
                                .on_hover_text("Drag to reposition ruler (or scroll over ruler to rotate)");
                            if drag.dragged() {
                                state.ruler_center.x = (state.ruler_center.x + drag.drag_delta().x / state.zoom).clamp(20.0, page.width - 20.0);
                                state.ruler_center.y = (state.ruler_center.y + drag.drag_delta().y / state.zoom).clamp(20.0, page.height - 20.0);
                            }
                            ui.label(
                                egui::RichText::new(format!("{:.0}°", state.ruler_angle_deg))
                                    .strong()
                                    .size(11.5)
                                    .color(ACCENT),
                            );
                            if ui.small_button("-15").clicked() {
                                state.ruler_angle_deg = (state.ruler_angle_deg - 15.0).rem_euclid(360.0);
                            }
                            if ui.small_button("0").clicked() {
                                state.ruler_angle_deg = 0.0;
                            }
                            if ui.small_button("45").clicked() {
                                state.ruler_angle_deg = 45.0;
                            }
                            if ui.small_button("90").clicked() {
                                state.ruler_angle_deg = 90.0;
                            }
                            if ui.small_button("+15").clicked() {
                                state.ruler_angle_deg = (state.ruler_angle_deg + 15.0).rem_euclid(360.0);
                            }
                            if ui.small_button("x").on_hover_text("Close Ruler").clicked() {
                                state.ruler_enabled = false;
                            }
                        });
                    });
            });
        canvas_overlay_rects.push(ruler_ctrl_area.response.rect);

        // Allow direct drag on the ruler body (outside ink strokes) and scroll-wheel rotate when hovering it.
        if !state.is_drawing && !state.is_erasing && !modal_open {
            if let Some(hp) = ctx.input(|i| i.pointer.hover_pos()) {
                let vx = (hp.x - center_scr.x) / state.zoom;
                let vy = (hp.y - center_scr.y) / state.zoom;
                let along = vx * ux + vy * uy;
                let perp = (-vx * uy) + (vy * ux);
                if along.abs() <= 260.0 && perp.abs() <= 18.0 {
                    let wheel_y = ctx.input(|i| i.raw_scroll_delta.y);
                    if wheel_y.abs() > 0.5 {
                        let step = if wheel_y > 0.0 { 5.0 } else { -5.0 };
                        state.ruler_angle_deg = (state.ruler_angle_deg + step).rem_euclid(360.0);
                    }
                    if style.pen_type == PenType::Pan && ctx.input(|i| i.pointer.primary_down()) {
                        state.ruler_dragging = true;
                    }
                }
            }
            if state.ruler_dragging {
                if ctx.input(|i| i.pointer.primary_down()) {
                    let delta = ctx.input(|i| i.pointer.delta()) / state.zoom;
                    state.ruler_center.x = (state.ruler_center.x + delta.x).clamp(20.0, page.width - 20.0);
                    state.ruler_center.y = (state.ruler_center.y + delta.y).clamp(20.0, page.height - 20.0);
                } else {
                    state.ruler_dragging = false;
                }
            }
        }
    }

    // Capture stylus/touch vs mouse events before Zoom Box and canvas handling.
    let (has_touch_start, touch_start_force, touch_move_samples, pointer_move_samples) =
        ctx.input(|i| {
            let mut has_start = false;
            let mut start_force: Option<f32> = None;
            let mut t_moves: Vec<(Pos2, Option<f32>)> = Vec::new();
            let mut p_moves: Vec<(Pos2, Option<f32>)> = Vec::new();
            for ev in &i.events {
                match ev {
                    egui::Event::Touch {
                        phase: egui::TouchPhase::Start,
                        force,
                        ..
                    } => {
                        has_start = true;
                        if let Some(f) = force {
                            start_force = Some(*f);
                        }
                    }
                    egui::Event::Touch {
                        phase: egui::TouchPhase::Move,
                        pos,
                        force,
                        ..
                    } => {
                        t_moves.push((*pos, *force));
                    }
                    egui::Event::PointerMoved(pos) => {
                        p_moves.push((*pos, None));
                    }
                    _ => {}
                }
            }
            (has_start, start_force, t_moves, p_moves)
        });
    let win32_pen = is_win32_pen_message();
    let is_stylus_press = has_touch_start || win32_pen;
    let ink_allowed = should_allow_ink_press(pen_only_ink, has_touch_start, win32_pen);

    // Precision Zoom Window Target Rect + Bottom Magnified Writing Box (1:1 aspect + zoomed PDF backing)
    if state.zoom_window_open {
        let panel_h = 202.0_f32;
        let panel_w = (canvas_rect.width() - 40.0).clamp(320.0, 740.0);
        let mag_w = panel_w - 24.0;
        let mag_h = 152.0_f32;
        state.zoom_box_size = zoom_box_region_size(mag_w, mag_h);
        state.zoom_box_origin.x = state
            .zoom_box_origin
            .x
            .clamp(0.0, (page.width - state.zoom_box_size.x).max(0.0));
        state.zoom_box_origin.y = state
            .zoom_box_origin
            .y
            .clamp(0.0, (page.height - state.zoom_box_size.y).max(0.0));

        let target_scr = Rect::from_min_size(
            Pos2::new(
                page_origin.x + state.zoom_box_origin.x * state.zoom,
                page_origin.y + state.zoom_box_origin.y * state.zoom,
            ),
            Vec2::new(
                state.zoom_box_size.x * state.zoom,
                state.zoom_box_size.y * state.zoom,
            ),
        );
        painter.rect_filled(
            target_scr,
            CornerRadius::same(4),
            Color32::from_rgba_unmultiplied(245, 158, 11, 18),
        );
        painter.rect_stroke(
            target_scr,
            CornerRadius::same(4),
            EguiStroke::new(2.0_f32, WARN),
            egui::StrokeKind::Outside,
        );

        let handle_pos = Pos2::new(
            clamp_safe(target_scr.left(), canvas_rect.left() + 6.0, canvas_rect.right() - 88.0),
            (target_scr.top() - 22.0).max(canvas_rect.top() + 6.0),
        );
        let target_handle_area = egui::Area::new(egui::Id::new("zoom_target_drag_handle"))
            .fixed_pos(handle_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(WARN)
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        let drag = ui
                            .add(
                                egui::Label::new(
                                    egui::RichText::new("Zoom Area")
                                        .size(10.0)
                                        .strong()
                                        .color(Color32::BLACK),
                                )
                                .sense(Sense::drag()),
                            )
                            .on_hover_text("Drag to reposition zoom target on page");
                        if drag.dragged() {
                            state.zoom_box_origin.x = (state.zoom_box_origin.x
                                + drag.drag_delta().x / state.zoom)
                                .clamp(0.0, (page.width - state.zoom_box_size.x).max(0.0));
                            state.zoom_box_origin.y = (state.zoom_box_origin.y
                                + drag.drag_delta().y / state.zoom)
                                .clamp(0.0, (page.height - state.zoom_box_size.y).max(0.0));
                        }
                    });
            });
        canvas_overlay_rects.push(target_handle_area.response.rect);

        let box_pos = Pos2::new(
            canvas_rect.center().x - panel_w * 0.5,
            (canvas_rect.bottom() - panel_h - 12.0).max(canvas_rect.top() + 20.0),
        );

        let zoom_area = egui::Area::new(egui::Id::new("precision_zoom_window"))
            .fixed_pos(box_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(ui.visuals().window_fill)
                    .stroke(EguiStroke::new(1.5_f32, WARN))
                    .corner_radius(CornerRadius::same(10))
                    .shadow(egui::Shadow {
                        offset: [0, 6],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(90),
                    })
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(panel_w - 20.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Precision Zoom Writing Box (2.4x)")
                                    .strong()
                                    .size(12.0),
                            );
                            if ui.small_button("< Left").clicked() {
                                state.zoom_box_origin.x =
                                    (state.zoom_box_origin.x - 160.0).max(0.0);
                            }
                            if ui.small_button("Advance ->").clicked() {
                                state.zoom_box_origin.x = (state.zoom_box_origin.x + 180.0)
                                    .min((page.width - state.zoom_box_size.x).max(0.0));
                            }
                            if ui.small_button("Next Line").clicked() {
                                state.zoom_box_origin.x = 40.0;
                                state.zoom_box_origin.y = (state.zoom_box_origin.y + 64.0)
                                    .min((page.height - state.zoom_box_size.y).max(0.0));
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Close").clicked() {
                                    state.zoom_window_open = false;
                                }
                            });
                        });

                        let (mag_rect, mag_resp) =
                            ui.allocate_exact_size(Vec2::new(mag_w, mag_h), Sense::click_and_drag());
                        let mag_painter = ui.painter_at(mag_rect);
                        let pal = page.theme.palette();
                        mag_painter.rect_filled(mag_rect, CornerRadius::same(6), to_color32(pal.bg));

                        let mag_scale = ZOOM_BOX_MAG;
                        let mag_origin = Pos2::new(
                            mag_rect.left() - state.zoom_box_origin.x * mag_scale,
                            mag_rect.top() - state.zoom_box_origin.y * mag_scale,
                        );
                        let page_scr_in_mag =
                            Rect::from_min_size(mag_origin, page_size * mag_scale);
                        paint_paper_template(
                            &mag_painter,
                            page_scr_in_mag,
                            mag_scale,
                            page.pattern,
                            page.theme,
                            false,
                        );

                        if let Some((tex_id, pdf_local)) = pdf_tex_local {
                            let pdf_scr_in_mag = Rect::from_min_max(
                                Pos2::new(
                                    mag_origin.x + pdf_local.left() * mag_scale,
                                    mag_origin.y + pdf_local.top() * mag_scale,
                                ),
                                Pos2::new(
                                    mag_origin.x + pdf_local.right() * mag_scale,
                                    mag_origin.y + pdf_local.bottom() * mag_scale,
                                ),
                            );
                            mag_painter.image(
                                tex_id,
                                pdf_scr_in_mag,
                                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }

                        // Subtle writing baseline guide + right-margin auto-advance strip inside zoom box
                        let guide_y = mag_rect.top() + mag_rect.height() * 0.72;
                        mag_painter.line_segment(
                            [Pos2::new(mag_rect.left(), guide_y), Pos2::new(mag_rect.right(), guide_y)],
                            EguiStroke::new(1.0_f32, Color32::from_rgba_unmultiplied(150, 145, 135, 90)),
                        );
                        let adv_w = mag_rect.width() * 0.18;
                        let adv_rect = Rect::from_min_max(
                            Pos2::new(mag_rect.right() - adv_w, mag_rect.top()),
                            mag_rect.max,
                        );
                        mag_painter.rect_filled(
                            adv_rect,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(245, 158, 11, 22),
                        );
                        mag_painter.text(
                            Pos2::new(adv_rect.center().x, adv_rect.top() + 14.0),
                            Align2::CENTER_CENTER,
                            "Auto ->",
                            FontId::proportional(9.5),
                            Color32::from_rgba_unmultiplied(180, 120, 20, 190),
                        );

                        // Fire pending auto-advance after pen lift settle timer
                        if let Some(due) = state.zoom_box_advance_at {
                            if Instant::now() >= due && !state.zoom_box_drawing {
                                state.zoom_box_advance_at = None;
                                let max_ox = (page.width - state.zoom_box_size.x).max(0.0);
                                let step_x = state.zoom_box_size.x * 0.76;
                                if state.zoom_box_origin.x + step_x <= max_ox + 8.0 {
                                    state.zoom_box_origin.x = (state.zoom_box_origin.x + step_x).min(max_ox);
                                } else {
                                    state.zoom_box_origin.x = 40.0_f32.min(max_ox);
                                    state.zoom_box_origin.y = (state.zoom_box_origin.y + state.zoom_box_size.y * 0.72)
                                        .min((page.height - state.zoom_box_size.y).max(0.0));
                                }
                            } else {
                                ctx.request_repaint_after(Duration::from_millis(60));
                            }
                        }

                        for layer in &page.layers {
                            if !layer.visible {
                                continue;
                            }
                            for stroke in page.strokes.iter().filter(|s| s.layer_id == layer.id) {
                                let ribbon = get_or_build_ribbon(&mut state.stroke_cache, stroke);
                                let col = stroke_color_with_opacity(&stroke.style, layer.opacity);
                                let mesh = ribbon_to_egui_mesh(ribbon, col, mag_origin, mag_scale);
                                if !mesh.indices.is_empty() {
                                    mag_painter.add(Shape::mesh(mesh));
                                }
                            }
                        }

                        if !state.zoom_box_points.is_empty() {
                            let ribbon = build_stroke_ribbon(&state.zoom_box_points, zoom_ink_style);
                            let col = stroke_color_with_opacity(zoom_ink_style, 1.0);
                            let mesh = ribbon_to_egui_mesh(&ribbon, col, mag_origin, mag_scale);
                            if !mesh.indices.is_empty() {
                                mag_painter.add(Shape::mesh(mesh));
                            }
                        }

                        if !read_only_mode {
                            let max_lx = state.zoom_box_origin.x + state.zoom_box_size.x;
                            let max_ly = state.zoom_box_origin.y + state.zoom_box_size.y;
                            let using_eraser = style.pen_type == PenType::Eraser;
                            if let Some(pos) = mag_resp.interact_pointer_pos() {
                                let lx = (state.zoom_box_origin.x
                                    + (pos.x - mag_rect.left()) / mag_scale)
                                    .clamp(state.zoom_box_origin.x, max_lx);
                                let ly = (state.zoom_box_origin.y
                                    + (pos.y - mag_rect.top()) / mag_scale)
                                    .clamp(state.zoom_box_origin.y, max_ly);
                                let t_ms = now_ms().max(0) as u64;
                                if using_eraser {
                                    let radius = (style.size * 0.8).max(8.0);
                                    if mag_resp.drag_started() || (mag_resp.clicked() && ink_allowed) {
                                        state.eraser_before = Some(PageContentState::capture(page));
                                        state.eraser_changed = false;
                                        if erase_at_segment(page, (lx, ly), (lx, ly), radius, stroke_eraser_mode) {
                                            state.eraser_changed = true;
                                            state.invalidate_stroke_cache();
                                            page.touch();
                                            event = CanvasEvent::Mutated;
                                        }
                                        state.last_eraser_pos = Some((lx, ly));
                                    } else if mag_resp.dragged() {
                                        let prev = state.last_eraser_pos.unwrap_or((lx, ly));
                                        if erase_at_segment(page, prev, (lx, ly), radius, stroke_eraser_mode) {
                                            state.eraser_changed = true;
                                            state.invalidate_stroke_cache();
                                            page.touch();
                                            event = CanvasEvent::Mutated;
                                        }
                                        state.last_eraser_pos = Some((lx, ly));
                                    }
                                    if mag_resp.drag_stopped() && state.eraser_changed {
                                        if let Some(before) = state.eraser_before.take() {
                                            history.push(&page.id, before);
                                        }
                                        state.eraser_changed = false;
                                        state.last_eraser_pos = None;
                                    }
                                } else if mag_resp.drag_started() && ink_allowed {
                                    state.zoom_box_advance_at = None;
                                    state.zoom_box_drawing = true;
                                    state.zoom_box_points.clear();
                                    state.zoom_box_points.push(Point::new(lx, ly, 0.6, t_ms));
                                } else if state.zoom_box_drawing && mag_resp.dragged() {
                                    let prev = state.zoom_box_points.last().copied();
                                    let should_push = prev
                                        .map(|p| ((lx - p.x).powi(2) + (ly - p.y).powi(2)).sqrt() >= 1.0)
                                        .unwrap_or(true);
                                    if should_push {
                                        let p = compute_velocity_pressure(prev, lx, ly, t_ms);
                                        state.zoom_box_points.push(Point::new(lx, ly, p, t_ms));
                                    }
                                }
                            }
                            if state.zoom_box_drawing
                                && ctx.input(|i| i.pointer.primary_released() || !i.pointer.primary_down())
                            {
                                state.zoom_box_drawing = false;
                                if !state.zoom_box_points.is_empty() {
                                    let right_threshold = state.zoom_box_origin.x + state.zoom_box_size.x * 0.82;
                                    let entered_advance = state
                                        .zoom_box_points
                                        .iter()
                                        .any(|p| p.x >= right_threshold);
                                    let before = PageContentState::capture(page);
                                    let pts = std::mem::take(&mut state.zoom_box_points);
                                    page.strokes.push(Stroke::new(
                                        page.active_layer_id.clone(),
                                        pts,
                                        zoom_ink_style.clone(),
                                    ));
                                    page.touch();
                                    history.push(&page.id, before);
                                    if entered_advance {
                                        state.zoom_box_advance_at =
                                            Some(Instant::now() + Duration::from_millis(450));
                                    }
                                    event = CanvasEvent::Mutated;
                                }
                            }
                        }
                    });
            });
        canvas_overlay_rects.push(zoom_area.response.rect);
    }

    // Laser pointer overlay rendering
    if !state.laser_points.is_empty() {
        if state.laser_trail_mode && state.laser_points.len() >= 2 {
            for win in state.laser_points.windows(2) {
                let age = win[1].1.elapsed().as_secs_f32();
                let alpha = ((1.0 - age / 1.6).clamp(0.0, 1.0) * 235.0) as u8;
                let a = Pos2::new(
                    page_origin.x + win[0].0.x * state.zoom,
                    page_origin.y + win[0].0.y * state.zoom,
                );
                let b = Pos2::new(
                    page_origin.x + win[1].0.x * state.zoom,
                    page_origin.y + win[1].0.y * state.zoom,
                );
                painter.line_segment(
                    [a, b],
                    EguiStroke::new(5.5_f32, Color32::from_rgba_unmultiplied(239, 68, 68, alpha)),
                );
            }
        }
        if let Some((last_pt, _)) = state.laser_points.last() {
            let p = Pos2::new(
                page_origin.x + last_pt.x * state.zoom,
                page_origin.y + last_pt.y * state.zoom,
            );
            painter.circle_filled(p, 12.0, Color32::from_rgba_unmultiplied(239, 68, 68, 70));
            painter.circle_filled(p, 5.5, Color32::from_rgb(248, 113, 113));
        }
    }

    // Optional PDF extracted text collapsible overlay
    if let Some(ref pdf) = page.pdf_backing {
        if !pdf.extracted_text.is_empty() && state.show_pdf_text {
            egui::Window::new(format!("PDF Text — {}", pdf.pdf_name))
                .default_width(360.0)
                .default_height(260.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let mut ro = pdf.extracted_text.clone();
                        ui.add(egui::TextEdit::multiline(&mut ro).desired_width(f32::INFINITY));
                    });
                });
        }
    }

    // Pointer / Stylus Input Handling (guarded against modals and floating overlays)
    let space_down = ctx.input(|i| i.key_down(Key::Space)) && !ctx.wants_keyboard_input();
    state.space_panning = space_down;
    let is_pan_active = style.pen_type == PenType::Pan
        || space_down
        || ctx.input(|i| i.pointer.button_down(egui::PointerButton::Middle));

    let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
    let primary_released = ctx.input(|i| i.pointer.primary_released());

    if !read_only_mode && !modal_open {
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            if canvas_rect.contains(pos) {
                if style.pen_type == PenType::Eraser {
                    // Match exact page-space erase radius `(size * 0.8).max(8.0)` scaled to screen pixels.
                    painter.circle_stroke(
                        pos,
                        (style.size * 0.8).max(8.0) * state.zoom,
                        EguiStroke::new(1.5_f32, DANGER),
                    );
                } else if style.pen_type.is_ink_tool() {
                    let nib_r = (style.size * 0.5 * state.zoom).max(2.0);
                    let col = to_color32(style.color);
                    let fill_alpha = if style.pen_type == PenType::Highlighter { 68 } else { 42 };
                    painter.circle_filled(
                        pos,
                        nib_r,
                        Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), fill_alpha),
                    );
                    painter.circle_stroke(
                        pos,
                        nib_r,
                        EguiStroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 180),
                        ),
                    );
                }
            }
        }
    }

    // Prevent clicks on Zoom Window / Ruler / Code Blocks / Text Blocks / Stickers from bleeding onto main canvas
    let over_floating_ui = state.zoom_box_drawing
        || pointer_pos.is_some_and(|p| canvas_overlay_rects.iter().any(|r| r.contains(p)));

    // Hover / drag cursor feedback for pan, image & selection handles.
    if !modal_open && !over_floating_ui {
        if is_pan_active {
            ctx.set_cursor_icon(if response.dragged() || primary_down {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        } else if state.dragging_lasso_selection {
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if let Some(corner) = state.lasso_resize_corner {
            ctx.set_cursor_icon(if corner == 0 || corner == 3 {
                egui::CursorIcon::ResizeNwSe
            } else {
                egui::CursorIcon::ResizeNeSw
            });
        } else if let Some(hp) = ctx.input(|i| i.pointer.hover_pos()) {
            if canvas_rect.contains(hp) {
                if let Some(ci) = handle_rects
                    .iter()
                    .position(|r| *r != Rect::NOTHING && r.contains(hp))
                {
                    ctx.set_cursor_icon(if ci == 0 || ci == 3 {
                        egui::CursorIcon::ResizeNwSe
                    } else {
                        egui::CursorIcon::ResizeNeSw
                    });
                } else if selection_screen_rect.is_some_and(|r| r.contains(hp))
                    && (style.pen_type == PenType::Lasso || !style.pen_type.is_ink_tool() || pen_only_ink)
                {
                    ctx.set_cursor_icon(egui::CursorIcon::Grab);
                } else if pen_only_ink && (style.pen_type.is_ink_tool() || style.pen_type == PenType::Eraser || style.pen_type == PenType::Shape) {
                    let hx = (hp.x - page_origin.x) / state.zoom;
                    let hy = (hp.y - page_origin.y) / state.zoom;
                    if select_image_at_point(page, hx, hy).is_some() {
                        ctx.set_cursor_icon(egui::CursorIcon::Grab);
                    }
                }
            }
        }
    }

    let multi_touch_active = ctx.input(|i| i.multi_touch().is_some());
    let has_active_gesture = state.has_active_gesture();
    let can_start = time_lapse_progress.is_none()
        && !modal_open
        && !over_floating_ui
        && !multi_touch_active
        && !read_only_mode;

    if time_lapse_progress.is_some() || read_only_mode {
        state.is_drawing = false;
        state.active_points.clear();
        state.draw_hold_snapped = None;
        state.draw_hold_origin = None;
        state.draw_hold_base_points.clear();
        state.is_erasing = false;
        state.eraser_before = None;
        state.shape_start = None;
        state.shape_end = None;
        state.tape_start = None;
        state.tape_end = None;
        state.lasso_polygon.clear();
        state.dragging_lasso_selection = false;
        state.lasso_drag_before = None;
        state.lasso_resize_corner = None;
        state.lasso_resize_snapshot = None;
    } else if is_pan_active && !modal_open && !has_active_gesture {
        if response.dragged() {
            state.pan += response.drag_delta();
            state.clamp_pan(canvas_rect.size(), page_size, view_mode);
        }
    } else if can_start || has_active_gesture || (style.pen_type == PenType::Laser && !modal_open && !over_floating_ui && !multi_touch_active) {
        let t_ms = now_ms().max(0) as u64;
        let to_local = |pos: Pos2| -> (f32, f32) {
            (
                (pos.x - page_origin.x) / state.zoom,
                (pos.y - page_origin.y) / state.zoom,
            )
        };

        if let Some(pos) = pointer_pos {
            let in_canvas = canvas_rect.contains(pos);
            let (raw_lx, raw_ly) = to_local(pos);
            let in_page =
                raw_lx >= 0.0 && raw_lx <= page.width && raw_ly >= 0.0 && raw_ly <= page.height;

            if canvas_rect.contains(pos) {
                state.last_pointer_info =
                    format!("({:.0}, {:.0}) • {:.0}%", raw_lx, raw_ly, state.zoom * 100.0);
            }

            // Laser pointer works even in Read-Only mode (presentation)
            if style.pen_type == PenType::Laser
                && primary_down
                && canvas_rect.contains(pos)
                && in_page
                && !modal_open
                && !over_floating_ui
                && !multi_touch_active
            {
                if !state.laser_trail_mode {
                    state.laser_points.clear();
                }
                state
                    .laser_points
                    .push((Point::new(raw_lx, raw_ly, 0.5, t_ms), Instant::now()));
            } else if !read_only_mode {
                let (lx, ly) = if style.pen_type.is_ink_tool() {
                    snap_point_to_ruler(raw_lx, raw_ly, state)
                } else {
                    (raw_lx, raw_ly)
                };

                if primary_pressed && can_start && in_canvas {
                    let hit_corner = handle_rects
                        .iter()
                        .position(|r| *r != Rect::NOTHING && r.contains(pos));
                    let hit_sel_rect = selection_screen_rect.is_some_and(|r| r.contains(pos));
                    let mut handled_direct = false;

                    // 1. Corner resize handles work in ANY tool mode (mouse or pen).
                    if let (Some(corner_idx), Some(bbox)) = (hit_corner, selection_bbox_local) {
                        let anchor = match corner_idx {
                            0 => Pos2::new(bbox.max_x, bbox.max_y),
                            1 => Pos2::new(bbox.min_x, bbox.max_y),
                            2 => Pos2::new(bbox.max_x, bbox.min_y),
                            _ => Pos2::new(bbox.min_x, bbox.min_y),
                        };
                        state.lasso_resize_corner = Some(corner_idx as u8);
                        state.lasso_resize_anchor = anchor;
                        state.lasso_resize_start_size = Vec2::new(
                            (bbox.max_x - bbox.min_x).max(20.0),
                            (bbox.max_y - bbox.min_y).max(20.0),
                        );
                        state.lasso_resize_snapshot = Some(PageContentState::capture(page));
                        handled_direct = true;
                    // 2. Dragging inside an active selection moves it (unless pen-tablet writes on top with an ink pen).
                    } else if hit_sel_rect {
                        if style.pen_type == PenType::Lasso
                            || !is_stylus_press
                            || !style.pen_type.is_ink_tool()
                        {
                            state.dragging_lasso_selection = true;
                            state.lasso_drag_before = Some(PageContentState::capture(page));
                            state.lasso_drag_delta = Vec2::ZERO;
                            handled_direct = true;
                        } else {
                            state.selection.clear();
                        }
                    // 3. In pen-only mode, mouse clicks select/drag images instead of leaving stray dots.
                    } else if !ink_allowed
                        && (style.pen_type.is_ink_tool()
                            || style.pen_type == PenType::Eraser
                            || style.pen_type == PenType::Shape)
                    {
                        if in_page {
                            if let Some(img_id) = select_image_at_point(page, raw_lx, raw_ly) {
                                state.selection.clear();
                                state.selection.image_ids.push(img_id);
                                state.dragging_lasso_selection = true;
                                state.lasso_drag_before = Some(PageContentState::capture(page));
                                state.lasso_drag_delta = Vec2::ZERO;
                            } else {
                                state.selection.clear();
                            }
                        } else {
                            state.selection.clear();
                        }
                        handled_direct = true;
                    }

                    if !handled_direct && in_page {
                        if page.active_layer_locked() && style.pen_type != PenType::Lasso {
                            event = CanvasEvent::Toast("Active layer is locked".to_string());
                        } else {
                            match style.pen_type {
                                pen if pen.is_ink_tool() => {
                                    state.selection.clear();
                                    state.active_ruler_edge =
                                        ruler_edge_for_point(raw_lx, raw_ly, state);
                                    let (slx, sly) = snap_point_to_ruler(raw_lx, raw_ly, state);
                                    state.is_drawing = true;
                                    state.active_points.clear();
                                    let p = touch_start_force
                                        .map(|f| f.clamp(0.1, 1.0))
                                        .unwrap_or_else(|| compute_velocity_pressure(None, slx, sly, t_ms));
                                    let pt = Point::new(slx, sly, p, t_ms);
                                    state.active_points.push(pt);
                                    state.draw_hold_anchor = pt;
                                    state.draw_hold_since = Instant::now();
                                    state.draw_hold_snapped = None;
                                    state.draw_hold_origin = Some(pt);
                                    state.draw_hold_snap_pos = pt;
                                    state.draw_hold_center = pt;
                                    state.draw_hold_base_points.clear();
                                }
                                PenType::Eraser => {
                                    state.is_erasing = true;
                                    state.eraser_before = Some(PageContentState::capture(page));
                                    state.eraser_changed = false;
                                    let radius = (style.size * 0.8).max(8.0);
                                    if erase_at_segment(
                                        page,
                                        (raw_lx, raw_ly),
                                        (raw_lx, raw_ly),
                                        radius,
                                        stroke_eraser_mode,
                                    ) {
                                        state.eraser_changed = true;
                                        state.invalidate_stroke_cache();
                                        page.touch();
                                    }
                                    state.last_eraser_pos = Some((raw_lx, raw_ly));
                                }
                                PenType::Shape => {
                                    let pt = Point::new(raw_lx, raw_ly, 0.6, t_ms);
                                    state.shape_start = Some(pt);
                                    state.shape_end = Some(pt);
                                }
                                PenType::Tape => {
                                    let pt = Point::new(raw_lx, raw_ly, 0.6, t_ms);
                                    state.tape_start = Some(pt);
                                    state.tape_end = Some(pt);
                                }
                                PenType::Lasso => {
                                    state.selection.clear();
                                    state.lasso_polygon =
                                        vec![Point::new(raw_lx, raw_ly, 0.5, t_ms)];
                                }
                                PenType::Text => {
                                    let before = PageContentState::capture(page);
                                    let pal = page.theme.palette();
                                    let tid = Uuid::new_v4().to_string();
                                    page.text_blocks.push(TextBlock {
                                        id: tid.clone(),
                                        layer_id: page.active_layer_id.clone(),
                                        x: raw_lx,
                                        y: raw_ly,
                                        width: 240.0,
                                        height: 80.0,
                                        text: String::new(),
                                        font_size: 16.0,
                                        color: pal.default_ink,
                                    });
                                    state.pending_focus_text_id = Some(tid);
                                    page.touch();
                                    history.push(&page.id, before);
                                    event = CanvasEvent::Mutated;
                                }
                                PenType::Code => {
                                    let before = PageContentState::capture(page);
                                    let cid = Uuid::new_v4().to_string();
                                    page.code_blocks.push(CodeBlock {
                                        id: cid.clone(),
                                        layer_id: page.active_layer_id.clone(),
                                        x: raw_lx,
                                        y: raw_ly,
                                        width: 320.0,
                                        height: 140.0,
                                        language: "rust".to_string(),
                                        code: String::new(),
                                    });
                                    state.pending_focus_code_id = Some(cid);
                                    page.touch();
                                    history.push(&page.id, before);
                                    event = CanvasEvent::Mutated;
                                }
                                _ => {}
                            }
                        }
                    }
                } else if primary_down && has_active_gesture {
                    if state.is_drawing {
                        let cur_pt = Point::new(lx, ly, 0.6, t_ms);
                        if let Some(kind) = state.draw_hold_snapped {
                            // GoodNotes Draw & Hold live adjustment: keep snapped shape rock-solid while stationary,
                            // scale closed shapes smoothly about their center (or extend lines when dragged).
                            let drag_from_snap = ((cur_pt.x - state.draw_hold_snap_pos.x).powi(2)
                                + (cur_pt.y - state.draw_hold_snap_pos.y).powi(2))
                            .sqrt();
                            if kind == ShapeKind::Line {
                                if drag_from_snap > 4.0 {
                                    let anchor = state
                                        .draw_hold_origin
                                        .unwrap_or_else(|| state.active_points.first().copied().unwrap_or(cur_pt));
                                    let target = snap_line_axis(anchor, cur_pt);
                                    state.active_points = generate_shape_points(ShapeKind::Line, anchor, target);
                                }
                            } else if drag_from_snap <= 6.0 {
                                state.active_points = state.draw_hold_base_points.clone();
                            } else {
                                let base_r = ((state.draw_hold_snap_pos.x - state.draw_hold_center.x).powi(2)
                                    + (state.draw_hold_snap_pos.y - state.draw_hold_center.y).powi(2))
                                .sqrt()
                                .max(16.0);
                                let cur_r = ((cur_pt.x - state.draw_hold_center.x).powi(2)
                                    + (cur_pt.y - state.draw_hold_center.y).powi(2))
                                .sqrt();
                                let ratio = (cur_r / base_r).clamp(0.3, 3.5);
                                state.active_points = scale_points_about_center(
                                    &state.draw_hold_base_points,
                                    state.draw_hold_center,
                                    ratio,
                                );
                            }
                            let tip_rect = Rect::from_center_size(
                                pos + Vec2::new(0.0, -24.0),
                                Vec2::new(152.0, 22.0),
                            );
                            painter.rect_filled(
                                tip_rect,
                                CornerRadius::same(6),
                                Color32::from_rgba_unmultiplied(40, 39, 38, 200),
                            );
                            painter.text(
                                tip_rect.center(),
                                Align2::CENTER_CENTER,
                                format!("Snapped: {} (drag to size)", kind.label()),
                                FontId::proportional(10.5),
                                Color32::WHITE,
                            );
                        } else {
                            let samples: Vec<(Pos2, Option<f32>)> = if !touch_move_samples.is_empty() {
                                touch_move_samples
                            } else if !pointer_move_samples.is_empty() {
                                pointer_move_samples
                            } else {
                                vec![(pos, None)]
                            };
                            for (sample_pos, sample_force) in samples {
                                let (srx, sry) = to_local(sample_pos);
                                let (slx, sly) = snap_point_to_ruler(srx, sry, state);
                                let s_pt = Point::new(slx, sly, 0.6, t_ms);
                                let moved = ((slx - state.draw_hold_anchor.x).powi(2)
                                    + (sly - state.draw_hold_anchor.y).powi(2))
                                .sqrt();
                                if moved > 8.0 {
                                    state.draw_hold_anchor = s_pt;
                                    state.draw_hold_since = Instant::now();
                                }
                                let prev = state.active_points.last().copied();
                                let should_push = prev
                                    .map(|p| ((slx - p.x).powi(2) + (sly - p.y).powi(2)).sqrt() >= 1.2)
                                    .unwrap_or(true);
                                if should_push {
                                    let p = if let Some(f) = sample_force {
                                        let fc = f.clamp(0.1, 1.0);
                                        if let Some(pr) = prev {
                                            (pr.pressure * 0.35 + fc * 0.65).clamp(0.1, 1.0)
                                        } else {
                                            fc
                                        }
                                    } else {
                                        compute_velocity_pressure(prev, slx, sly, t_ms)
                                    };
                                    state.active_points.push(Point::new(slx, sly, p, t_ms));
                                }
                            }
                            if auto_snap_shapes {
                                ctx.request_repaint_after(Duration::from_millis(45));
                                if state.draw_hold_since.elapsed() >= Duration::from_millis(480)
                                    && state.active_points.len() >= 8
                                {
                                    if let Some((kind, snapped)) =
                                        recognize_shape_for_hold(&state.active_points)
                                    {
                                        if style.pen_type != PenType::Highlighter
                                            || kind == ShapeKind::Line
                                        {
                                            let mut min_x = f32::INFINITY;
                                            let mut min_y = f32::INFINITY;
                                            let mut max_x = f32::NEG_INFINITY;
                                            let mut max_y = f32::NEG_INFINITY;
                                            for p in &snapped {
                                                min_x = min_x.min(p.x);
                                                min_y = min_y.min(p.y);
                                                max_x = max_x.max(p.x);
                                                max_y = max_y.max(p.y);
                                            }
                                            state.draw_hold_center = Point::new(
                                                (min_x + max_x) * 0.5,
                                                (min_y + max_y) * 0.5,
                                                0.6,
                                                t_ms,
                                            );
                                            state.draw_hold_snap_pos = cur_pt;
                                            state.draw_hold_base_points = snapped.clone();
                                            state.active_points = snapped;
                                            state.draw_hold_snapped = Some(kind);
                                        }
                                    }
                                }
                            }
                        }
                    } else if state.is_erasing {
                        let radius = (style.size * 0.8).max(8.0);
                        let prev = state.last_eraser_pos.unwrap_or((raw_lx, raw_ly));
                        if erase_at_segment(page, prev, (raw_lx, raw_ly), radius, stroke_eraser_mode) {
                            state.eraser_changed = true;
                            state.invalidate_stroke_cache();
                            page.touch();
                        }
                        state.last_eraser_pos = Some((raw_lx, raw_ly));
                    } else if state.shape_start.is_some() {
                        state.shape_end = Some(Point::new(raw_lx, raw_ly, 0.6, t_ms));
                    } else if state.tape_start.is_some() {
                        state.tape_end = Some(Point::new(raw_lx, raw_ly, 0.6, t_ms));
                    } else if state.lasso_resize_corner.is_some() {
                        if let Some(ref snap) = state.lasso_resize_snapshot {
                            snap.apply_to(page);
                            let dx = (raw_lx - state.lasso_resize_anchor.x).abs().max(24.0);
                            let dy = (raw_ly - state.lasso_resize_anchor.y).abs().max(24.0);
                            let sx = (dx / state.lasso_resize_start_size.x.max(20.0)).clamp(0.15, 5.0);
                            let sy = (dy / state.lasso_resize_start_size.y.max(20.0)).clamp(0.15, 5.0);
                            let (final_sx, final_sy) = if shift_held {
                                (sx, sy)
                            } else {
                                let uniform = ((sx + sy) * 0.5).clamp(0.15, 5.0);
                                (uniform, uniform)
                            };
                            scale_selection_from_anchor(
                                page,
                                &state.selection,
                                state.lasso_resize_anchor.x,
                                state.lasso_resize_anchor.y,
                                final_sx,
                                final_sy,
                            );
                            state.invalidate_stroke_cache();
                        }
                    } else if state.dragging_lasso_selection {
                        let delta = ctx.input(|i| i.pointer.delta()) / state.zoom;
                        if delta.length_sq() > 0.0 {
                            translate_selection(page, &state.selection, delta.x, delta.y);
                            state.invalidate_stroke_cache();
                            state.lasso_drag_delta += delta;
                        }
                    } else if !state.lasso_polygon.is_empty() {
                        state.lasso_polygon.push(Point::new(raw_lx, raw_ly, 0.5, t_ms));
                    }
                }
            }
        }

        if (primary_released || !primary_down) && has_active_gesture && !read_only_mode {
            if state.is_drawing {
                state.is_drawing = false;
                state.active_ruler_edge = None;
                let was_hold_snapped = state.draw_hold_snapped.take();
                state.draw_hold_origin = None;
                state.draw_hold_base_points.clear();
                if !state.active_points.is_empty() {
                    let before = PageContentState::capture(page);
                    let pts = std::mem::take(&mut state.active_points);

                    // Scribble-to-Erase fires if it passes the PCA hysteresis gesture check AND crosses existing ink
                    let mut erased_count = 0usize;
                    if scribble_to_erase
                        && was_hold_snapped.is_none()
                        && style.pen_type != PenType::Highlighter
                        && is_scribble_erase(&pts)
                    {
                        let active_layer = page.active_layer_id.clone();
                        let touches_any = page.strokes.iter().any(|s| {
                            s.layer_id == active_layer
                                && polylines_intersect_or_near(
                                    &pts,
                                    &s.points,
                                    10.0 + s.style.size * 0.45,
                                )
                        });
                        if touches_any {
                            let before_len = page.strokes.len();
                            page.strokes.retain(|s| {
                                if s.layer_id != active_layer {
                                    return true;
                                }
                                !polylines_intersect_or_near(
                                    &pts,
                                    &s.points,
                                    10.0 + s.style.size * 0.45,
                                )
                            });
                            erased_count = before_len.saturating_sub(page.strokes.len());
                        }
                    }

                    if erased_count > 0 {
                        state.invalidate_stroke_cache();
                        page.touch();
                        history.push(&page.id, before);
                        event = CanvasEvent::Toast(format!(
                            "Scribble erased {erased_count} stroke(s)"
                        ));
                    } else {
                        page.strokes
                            .push(Stroke::new(page.active_layer_id.clone(), pts, style.clone()));
                        page.touch();
                        history.push(&page.id, before);
                        event = match was_hold_snapped {
                            Some(kind) => CanvasEvent::Toast(format!("Snapped to {}", kind.label())),
                            None => CanvasEvent::Mutated,
                        };
                    }
                }
            }
            if state.is_erasing {
                state.is_erasing = false;
                state.last_eraser_pos = None;
                if state.eraser_changed {
                    if let Some(before) = state.eraser_before.take() {
                        history.push(&page.id, before);
                    }
                    event = CanvasEvent::Mutated;
                }
                state.eraser_before = None;
            }
            if let (Some(a), Some(b_raw)) = (state.shape_start.take(), state.shape_end.take()) {
                let b = if shift_held {
                    constrain_shape_end(shape_kind, a, b_raw)
                } else {
                    b_raw
                };
                let dist = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
                if dist > 8.0 {
                    let before = PageContentState::capture(page);
                    let pts = generate_shape_points(shape_kind, a, b);
                    let shape_style = StrokeStyle {
                        pen_type: PenType::Ballpoint,
                        color: style.color,
                        size: style.size,
                        opacity: style.opacity,
                    };
                    page.strokes
                        .push(Stroke::new(page.active_layer_id.clone(), pts, shape_style));
                    page.touch();
                    history.push(&page.id, before);
                    event = CanvasEvent::Mutated;
                }
            }
            if let (Some(a), Some(b)) = (state.tape_start.take(), state.tape_end.take()) {
                let x = a.x.min(b.x);
                let y = a.y.min(b.y);
                let w = (b.x - a.x).abs().max(90.0);
                let h = (b.y - a.y).abs().max(26.0);
                if (b.x - a.x).abs() > 10.0 || (b.y - a.y).abs() > 6.0 {
                    let before = PageContentState::capture(page);
                    page.tape_strips.push(TapeStrip {
                        id: Uuid::new_v4().to_string(),
                        layer_id: page.active_layer_id.clone(),
                        x,
                        y,
                        width: w,
                        height: h,
                        color: [99, 102, 241, 255],
                        revealed: false,
                        label: String::new(),
                    });
                    page.touch();
                    history.push(&page.id, before);
                    event = CanvasEvent::Toast("Placed active-recall Tape strip".to_string());
                }
            }
            if state.lasso_resize_corner.take().is_some() {
                if let Some(before) = state.lasso_resize_snapshot.take() {
                    history.push(&page.id, before);
                    page.touch();
                    event = CanvasEvent::Mutated;
                }
            } else if state.dragging_lasso_selection {
                state.dragging_lasso_selection = false;
                if state.lasso_drag_delta.length_sq() > 1.0 {
                    if let Some(before) = state.lasso_drag_before.take() {
                        history.push(&page.id, before);
                    }
                    page.touch();
                    event = CanvasEvent::Mutated;
                }
                state.lasso_drag_before = None;
            } else if !state.lasso_polygon.is_empty() {
                let poly = std::mem::take(&mut state.lasso_polygon);
                let (min_x, max_x, min_y, max_y) = poly.iter().fold(
                    (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY),
                    |(mnx, mxx, mny, mxy), p| (mnx.min(p.x), mxx.max(p.x), mny.min(p.y), mxy.max(p.y)),
                );
                let is_tap = poly.len() < 3 || ((max_x - min_x) < 10.0 && (max_y - min_y) < 10.0);
                state.selection = if is_tap {
                    select_element_at_point(page, poly[0].x, poly[0].y)
                } else {
                    select_all_in_lasso(page, &poly)
                };
            }
        }
    }

    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_around_keeps_anchor_point_fixed() {
        let mut st = CanvasUiState::default();
        let canvas_rect = Rect::from_min_size(Pos2::new(248.0, 90.0), Vec2::new(960.0, 650.0));
        let page_size = Vec2::new(820.0, 1160.0);
        let anchor = Pos2::new(720.0, 410.0);

        // First pan up so zoomed anchor doesn't hit clamp boundary
        st.zoom = 1.6;
        st.pan = Vec2::new(-80.0, -140.0);
        let before_origin =
            CanvasUiState::page_base_origin(canvas_rect, page_size, st.zoom, ViewMode::Classic)
                + st.pan;
        let before_page_pt = (anchor - before_origin) / st.zoom;

        st.zoom_around_screen_pos(2.1, anchor, canvas_rect, page_size, ViewMode::Classic);
        let after_origin =
            CanvasUiState::page_base_origin(canvas_rect, page_size, st.zoom, ViewMode::Classic)
                + st.pan;
        let after_page_pt = (anchor - after_origin) / st.zoom;

        assert!((after_page_pt.x - before_page_pt.x).abs() < 0.05);
        assert!((after_page_pt.y - before_page_pt.y).abs() < 0.05);
    }

    #[test]
    fn clamp_pan_keeps_classic_page_in_bounds() {
        let mut st = CanvasUiState {
            zoom: 0.72,
            pan: Vec2::new(500.0, 200.0),
            ..Default::default()
        };
        let viewport = Vec2::new(960.0, 650.0);
        let page_size = Vec2::new(820.0, 1160.0);
        st.clamp_pan(viewport, page_size, ViewMode::Classic);

        // Width 820 * 0.72 = 590.4 fits inside 960 -> horizontal pan centered at 0.0; vertical top clamped at 0.0
        assert_eq!(st.pan.x, 0.0);
        assert_eq!(st.pan.y, 0.0);

        // When zoomed in wider than viewport, horizontal & vertical panning stay within bounds
        st.zoom = 2.0;
        st.pan = Vec2::new(9999.0, -9999.0);
        st.clamp_pan(viewport, page_size, ViewMode::Classic);
        let expected_max_x = (820.0 * 2.0 - 960.0) * 0.5 + 48.0;
        let expected_min_y = 650.0 - 1160.0 * 2.0 - 64.0;
        assert!((st.pan.x - expected_max_x).abs() < 0.01);
        assert!((st.pan.y - expected_min_y).abs() < 0.01);
    }

    #[test]
    fn precision_zoom_box_maps_cleanly_within_target_bounds() {
        let mag_w = 716.0_f32;
        let mag_h = 152.0_f32;
        let region = zoom_box_region_size(mag_w, mag_h);
        let mapped_w = mag_w / ZOOM_BOX_MAG;
        let mapped_h = mag_h / ZOOM_BOX_MAG;
        assert!((mapped_w - region.x).abs() < 0.01);
        assert!((mapped_h - region.y).abs() < 0.01);
    }

    #[test]
    fn clamp_safe_handles_inverted_narrow_bounds() {
        assert_eq!(clamp_safe(50.0, 200.0, 120.0), 200.0);
        assert_eq!(clamp_safe(250.0, 200.0, 120.0), 200.0);
        assert_eq!(clamp_safe(150.0, 100.0, 300.0), 150.0);
    }

    #[test]
    fn has_active_gesture_tracks_all_in_flight_tools() {
        let mut st = CanvasUiState::default();
        assert!(!st.has_active_gesture());
        st.is_drawing = true;
        assert!(st.has_active_gesture());
        st.is_drawing = false;
        st.shape_start = Some(Point::new(0.0, 0.0, 0.5, 0));
        assert!(st.has_active_gesture());
        st.shape_start = None;
        st.lasso_polygon.push(Point::new(1.0, 2.0, 0.5, 0));
        assert!(st.has_active_gesture());
    }

    #[test]
    fn pen_only_ink_rejects_mouse_and_allows_stylus() {
        assert!(!should_allow_ink_press(true, false, false));
        assert!(should_allow_ink_press(true, true, false));
        assert!(should_allow_ink_press(true, false, true));
        assert!(should_allow_ink_press(false, false, false));
    }

    #[test]
    fn viewport_center_on_page_tracks_pan_and_zoom() {
        let mut st = CanvasUiState {
            zoom: 1.0,
            pan: Vec2::new(0.0, -400.0),
            last_canvas_rect: Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1000.0, 600.0)),
            ..Default::default()
        };
        let page_size = Vec2::new(820.0, 1160.0);
        let center = st
            .viewport_center_on_page(page_size, ViewMode::Classic)
            .expect("viewport center");
        // base_origin.y = 28.0, pan.y = -400.0 => origin.y = -372.0; screen center.y = 300.0 => page.y = 672.0
        assert!((center.x - 410.0).abs() < 0.01);
        assert!((center.y - 672.0).abs() < 0.01);

        st.last_canvas_rect = Rect::NOTHING;
        assert!(st.viewport_center_on_page(page_size, ViewMode::Classic).is_none());
    }

    #[test]
    fn fit_width_and_fit_page_compute_expected_zoom() {
        let mut st = CanvasUiState::default();
        let vp = Vec2::new(868.0, 648.0);
        let page = Vec2::new(820.0, 1200.0);
        st.fit_width(vp, page);
        assert!((st.zoom - 1.0).abs() < 0.01);
        assert_eq!(st.pan, Vec2::ZERO);

        st.fit_page(vp, page);
        assert!((st.zoom - 0.5).abs() < 0.01);
        assert_eq!(st.pan, Vec2::ZERO);
    }
}
