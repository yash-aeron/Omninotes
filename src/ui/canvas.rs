use std::collections::HashMap;

use base64::Engine;
use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Key, Pos2, Rect, Sense,
    Shape, Stroke as EguiStroke, TextureHandle, Vec2,
};
use uuid::Uuid;

use crate::engine::ink::{
    build_stroke_ribbon, is_point_near_stroke, ribbon_to_egui_mesh, stroke_color_with_opacity,
    StrokeRibbon,
};
use crate::engine::lasso::{
    duplicate_strokes, recolor_strokes, select_strokes_in_lasso, strokes_bounding_box,
    translate_strokes,
};
use crate::engine::shapes::{generate_shape_points, recognize_shape};
use crate::history::{PageContentState, PageHistory};
use crate::model::{
    CodeBlock, Page, PenType, Point, ShapeKind, Stroke, StrokeStyle, TextBlock, ViewMode,
};
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{to_color32, ACCENT, DANGER};

pub struct CanvasUiState {
    pub zoom: f32,
    pub pan: Vec2,
    pub space_panning: bool,
    pub active_points: Vec<Point>,
    pub is_drawing: bool,
    pub is_erasing: bool,
    pub eraser_before: Option<PageContentState>,
    pub eraser_changed: bool,
    pub shape_start: Option<Point>,
    pub shape_end: Option<Point>,
    pub lasso_polygon: Vec<Point>,
    pub selected_stroke_ids: Vec<String>,
    pub dragging_lasso_selection: bool,
    pub lasso_drag_before: Option<PageContentState>,
    pub lasso_drag_delta: Vec2,
    pub show_pdf_text: bool,
    pub stroke_cache: HashMap<String, (usize, StrokeRibbon)>,
    pub image_textures: HashMap<String, TextureHandle>,
    pub last_page_id: String,
    pub last_pointer_info: String,
}

impl Default for CanvasUiState {
    fn default() -> Self {
        Self {
            zoom: 0.88,
            pan: Vec2::ZERO,
            space_panning: false,
            active_points: Vec::new(),
            is_drawing: false,
            is_erasing: false,
            eraser_before: None,
            eraser_changed: false,
            shape_start: None,
            shape_end: None,
            lasso_polygon: Vec::new(),
            selected_stroke_ids: Vec::new(),
            dragging_lasso_selection: false,
            lasso_drag_before: None,
            lasso_drag_delta: Vec2::ZERO,
            show_pdf_text: false,
            stroke_cache: HashMap::new(),
            image_textures: HashMap::new(),
            last_page_id: String::new(),
            last_pointer_info: "Ready".to_string(),
        }
    }
}

impl CanvasUiState {
    pub fn reset_view(&mut self) {
        self.zoom = 0.88;
        self.pan = Vec2::ZERO;
    }

    pub fn invalidate_stroke_cache(&mut self) {
        self.stroke_cache.clear();
    }
}

pub enum CanvasEvent {
    None,
    Mutated,
    Toast(String),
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

fn compute_velocity_pressure(prev: Option<Point>, x: f32, y: f32, now_ms: u64, force: Option<f32>) -> f32 {
    if let Some(f) = force {
        if f > 0.01 {
            return f.clamp(0.08, 1.0);
        }
    }
    if let Some(p) = prev {
        let dist = ((x - p.x).powi(2) + (y - p.y).powi(2)).sqrt();
        let dt = (now_ms.saturating_sub(p.time_ms)).max(4) as f32;
        let speed = dist / dt; // px per ms
        // Gentle velocity-based thinning for mice without hardware pressure
        (0.82 - speed * 0.14).clamp(0.28, 0.92)
    } else {
        0.55
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_stylus_canvas(
    ctx: &egui::Context,
    ui: &mut egui::Ui,
    page: &mut Page,
    style: &StrokeStyle,
    shape_kind: ShapeKind,
    view_mode: ViewMode,
    auto_snap_shapes: bool,
    time_lapse_progress: Option<f32>,
    history: &mut PageHistory,
    state: &mut CanvasUiState,
) -> CanvasEvent {
    let mut event = CanvasEvent::None;

    if state.last_page_id != page.id {
        state.last_page_id = page.id.clone();
        state.stroke_cache.clear();
        state.selected_stroke_ids.clear();
        state.lasso_polygon.clear();
        state.active_points.clear();
    }

    let canvas_rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(canvas_rect, Sense::click_and_drag());

    // Zoom with Ctrl+Scroll or Mouse Wheel when hovering canvas
    if response.hovered() {
        let scroll_delta = ctx.input(|i| i.raw_scroll_delta);
        let zoom_delta = ctx.input(|i| i.zoom_delta());
        if (zoom_delta - 1.0).abs() > 0.001 {
            state.zoom = (state.zoom * zoom_delta).clamp(0.25, 3.5);
        } else if scroll_delta.y.abs() > 0.1 {
            let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
            if ctrl || view_mode == ViewMode::Infinite {
                let factor = (1.0 + scroll_delta.y * 0.0015).clamp(0.85, 1.15);
                state.zoom = (state.zoom * factor).clamp(0.25, 3.5);
            } else {
                state.pan.y += scroll_delta.y * 0.7;
            }
        }
    }

    // Center page in Classic mode + apply pan
    let scaled_w = page.width * state.zoom;
    let scaled_h = page.height * state.zoom;
    let page_origin = match view_mode {
        ViewMode::Classic => Pos2::new(
            canvas_rect.left() + ((canvas_rect.width() - scaled_w) * 0.5) + state.pan.x,
            canvas_rect.top() + 28.0 + state.pan.y,
        ),
        ViewMode::Infinite => Pos2::new(
            canvas_rect.left() + ((canvas_rect.width() - scaled_w) * 0.5) + state.pan.x,
            canvas_rect.top() + ((canvas_rect.height() - scaled_h) * 0.5) + state.pan.y,
        ),
    };
    let page_rect = Rect::from_min_size(page_origin, Vec2::new(scaled_w, scaled_h));

    let painter = ui.painter_at(canvas_rect);

    // Subtle infinite grid backdrop in Infinite mode
    if view_mode == ViewMode::Infinite {
        let bg_dot = ui.visuals().widgets.noninteractive.bg_stroke.color.linear_multiply(0.35);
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

    // Drop shadow behind page
    let shadow_rect = page_rect.translate(Vec2::new(0.0, 6.0));
    painter.rect_filled(
        shadow_rect.expand(4.0),
        CornerRadius::same(8),
        Color32::from_black_alpha(65),
    );

    // Paper theme + vector stationery template
    paint_paper_template(
        &painter,
        page_rect,
        state.zoom,
        page.pattern,
        page.theme,
        false,
    );

    // PDF backing header bar if imported from PDF
    if let Some(ref pdf) = page.pdf_backing {
        let banner_rect = Rect::from_min_size(
            page_rect.min + Vec2::new(12.0 * state.zoom, 10.0 * state.zoom),
            Vec2::new((page_rect.width() - 24.0 * state.zoom).max(80.0), 26.0 * state.zoom),
        );
        painter.rect_filled(
            banner_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(37, 99, 235, 32),
        );
        painter.text(
            banner_rect.left_center() + Vec2::new(10.0, 0.0),
            Align2::LEFT_CENTER,
            format!(
                "PDF: {} (Page {})  •  {:.0}x{:.0} pt",
                pdf.pdf_name,
                pdf.page_index + 1,
                pdf.original_width,
                pdf.original_height
            ),
            FontId::proportional((11.5 * state.zoom).clamp(8.5, 14.0)),
            Color32::from_rgb(59, 130, 246),
        );
    }

    // Images on page (drawn under ink or per layer visibility)
    let visible_layers: HashMap<String, f32> = page
        .layers
        .iter()
        .filter(|l| l.visible)
        .map(|l| (l.id.clone(), l.opacity))
        .collect();

    for img in &page.images {
        if !visible_layers.contains_key(img.layer_id.as_str()) {
            continue;
        }
        if let Some(tex) = ensure_image_texture(ctx, &mut state.image_textures, &img.id, &img.base64_data) {
            let r = Rect::from_min_size(
                Pos2::new(
                    page_origin.x + img.x * state.zoom,
                    page_origin.y + img.y * state.zoom,
                ),
                Vec2::new(img.width * state.zoom, img.height * state.zoom),
            );
            painter.image(
                tex.id(),
                r,
                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    // Render strokes (respecting layer order, layer visibility, and optional Time-Lapse slice)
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
            if state.selected_stroke_ids.contains(&stroke.id) {
                color = ACCENT;
            }
            let mesh = ribbon_to_egui_mesh(ribbon, color, page_origin, state.zoom);
            if !mesh.indices.is_empty() {
                painter.add(Shape::mesh(mesh));
            }
        }
    }

    // Live stroke preview while drawing
    if state.is_drawing && !state.active_points.is_empty() && style.pen_type.is_ink_tool() {
        let ribbon = build_stroke_ribbon(&state.active_points, style);
        let color = stroke_color_with_opacity(style, 1.0);
        let mesh = ribbon_to_egui_mesh(&ribbon, color, page_origin, state.zoom);
        if !mesh.indices.is_empty() {
            painter.add(Shape::mesh(mesh));
        }
    }

    // Live direct-shape preview
    if let (Some(a), Some(b)) = (state.shape_start, state.shape_end) {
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

    // Live lasso polygon preview
    if state.lasso_polygon.len() >= 2 {
        let screen_pts: Vec<Pos2> = state
            .lasso_polygon
            .iter()
            .map(|p| Pos2::new(page_origin.x + p.x * state.zoom, page_origin.y + p.y * state.zoom))
            .collect();
        painter.add(Shape::line(
            screen_pts,
            EguiStroke::new(1.5_f32, ACCENT),
        ));
    }

    // Selected lasso bounding box + floating action controls
    if !state.selected_stroke_ids.is_empty() {
        let (bbox_opt, selected_count) = {
            let selected_refs: Vec<&Stroke> = page
                .strokes
                .iter()
                .filter(|s| state.selected_stroke_ids.contains(&s.id))
                .collect();
            (strokes_bounding_box(&selected_refs), selected_refs.len())
        };
        if let Some(bbox) = bbox_opt {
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
            painter.rect_stroke(
                sel_rect,
                CornerRadius::same(4),
                EguiStroke::new(1.5_f32, ACCENT),
                egui::StrokeKind::Outside,
            );

            let bar_pos = Pos2::new(sel_rect.left(), (sel_rect.top() - 36.0).max(canvas_rect.top() + 6.0));
            egui::Area::new(egui::Id::new("lasso_floating_actions"))
                .fixed_pos(bar_pos)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(ui.visuals().window_fill)
                        .stroke(EguiStroke::new(1.0_f32, ACCENT))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("{selected_count} selected"))
                                        .size(11.5)
                                        .strong(),
                                );
                                if ui.small_button("Duplicate").clicked() {
                                    let before = PageContentState::capture(page);
                                    let dupes = duplicate_strokes(
                                        &page.strokes,
                                        &state.selected_stroke_ids,
                                        24.0,
                                        24.0,
                                    );
                                    let new_ids: Vec<String> = dupes.iter().map(|d| d.id.clone()).collect();
                                    page.strokes.extend(dupes);
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.selected_stroke_ids = new_ids;
                                    event = CanvasEvent::Mutated;
                                }
                                if ui.small_button("Recolor").clicked() {
                                    let before = PageContentState::capture(page);
                                    recolor_strokes(&mut page.strokes, &state.selected_stroke_ids, style.color);
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.invalidate_stroke_cache();
                                    event = CanvasEvent::Mutated;
                                }
                                if ui
                                    .small_button(egui::RichText::new("Delete").color(DANGER))
                                    .clicked()
                                {
                                    let before = PageContentState::capture(page);
                                    page.strokes
                                        .retain(|s| !state.selected_stroke_ids.contains(&s.id));
                                    page.touch();
                                    history.push(&page.id, before);
                                    state.selected_stroke_ids.clear();
                                    event = CanvasEvent::Mutated;
                                }
                                if ui.small_button("Done").clicked() {
                                    state.selected_stroke_ids.clear();
                                }
                            });
                        });
                });
        }
    }

    // Interactive TextBlocks overlay
    let mut tb_delete: Option<String> = None;
    for tb in &mut page.text_blocks {
        if !visible_layers.contains_key(tb.layer_id.as_str()) {
            continue;
        }
        let pos = Pos2::new(
            page_origin.x + tb.x * state.zoom,
            page_origin.y + tb.y * state.zoom,
        );
        egui::Area::new(egui::Id::new(("tb_area", &tb.id)))
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let block_w = (tb.width * state.zoom).max(120.0);
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(15, 23, 42, 18))
                    .stroke(EguiStroke::new(1.0_f32, Color32::from_rgba_unmultiplied(99, 102, 241, 70)))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_width(block_w);
                        ui.horizontal(|ui| {
                            let drag_resp = ui
                                .add(egui::Label::new(egui::RichText::new("::").weak()).sense(Sense::drag()))
                                .on_hover_text("Drag text block");
                            if drag_resp.dragged() {
                                tb.x += drag_resp.drag_delta().x / state.zoom;
                                tb.y += drag_resp.drag_delta().y / state.zoom;
                                event = CanvasEvent::Mutated;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    tb_delete = Some(tb.id.clone());
                                }
                            });
                        });
                        let edit = ui.add(
                            egui::TextEdit::multiline(&mut tb.text)
                                .desired_width(block_w - 8.0)
                                .desired_rows(2)
                                .text_color(to_color32(tb.color))
                                .frame(false),
                        );
                        if edit.changed() {
                            event = CanvasEvent::Mutated;
                        }
                    });
            });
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
    for cb in &mut page.code_blocks {
        if !visible_layers.contains_key(cb.layer_id.as_str()) {
            continue;
        }
        let pos = Pos2::new(
            page_origin.x + cb.x * state.zoom,
            page_origin.y + cb.y * state.zoom,
        );
        egui::Area::new(egui::Id::new(("cb_area", &cb.id)))
            .fixed_pos(pos)
            .show(ctx, |ui| {
                let block_w = (cb.width * state.zoom).max(180.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(15, 23, 42))
                    .stroke(EguiStroke::new(1.0_f32, Color32::from_rgb(51, 65, 85)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(block_w);
                        ui.horizontal(|ui| {
                            let drag_resp = ui
                                .add(egui::Label::new(egui::RichText::new("::").color(Color32::GRAY)).sense(Sense::drag()))
                                .on_hover_text("Drag code block");
                            if drag_resp.dragged() {
                                cb.x += drag_resp.drag_delta().x / state.zoom;
                                cb.y += drag_resp.drag_delta().y / state.zoom;
                                event = CanvasEvent::Mutated;
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut cb.language)
                                    .desired_width(64.0)
                                    .text_color(Color32::from_rgb(129, 140, 248)),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("×").clicked() {
                                    cb_delete = Some(cb.id.clone());
                                }
                            });
                        });
                        let edit = ui.add(
                            egui::TextEdit::multiline(&mut cb.code)
                                .code_editor()
                                .desired_width(block_w - 10.0)
                                .desired_rows(4)
                                .text_color(Color32::from_rgb(226, 232, 240)),
                        );
                        if edit.changed() {
                            event = CanvasEvent::Mutated;
                        }
                    });
            });
    }
    if let Some(id) = cb_delete {
        let before = PageContentState::capture(page);
        page.code_blocks.retain(|c| c.id != id);
        page.touch();
        history.push(&page.id, before);
        event = CanvasEvent::Mutated;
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

    // Pointer / Stylus Input Handling
    let space_down = ctx.input(|i| i.key_down(Key::Space)) && !ctx.wants_keyboard_input();
    state.space_panning = space_down;
    let is_pan_active = style.pen_type == PenType::Pan
        || space_down
        || ctx.input(|i| i.pointer.button_down(egui::PointerButton::Middle));

    let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    let primary_pressed = ctx.input(|i| i.pointer.primary_pressed());
    let primary_released = ctx.input(|i| i.pointer.primary_released());
    let pointer_force = ctx.input(|i| i.pointer.latest_pos().map(|_| 0.0_f32));
    let _ = pointer_force;

    // Visual eraser ring when hovering with Eraser
    if style.pen_type == PenType::Eraser {
        if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
            if canvas_rect.contains(pos) {
                painter.circle_stroke(
                    pos,
                    (style.size * 0.8 * state.zoom).max(8.0),
                    EguiStroke::new(1.5_f32, DANGER),
                );
            }
        }
    }

    if is_pan_active {
        if response.dragged() {
            state.pan += response.drag_delta();
        }
    } else if time_lapse_progress.is_none() {
        let now_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        let to_local = |pos: Pos2| -> (f32, f32) {
            (
                (pos.x - page_origin.x) / state.zoom,
                (pos.y - page_origin.y) / state.zoom,
            )
        };

        if let Some(pos) = pointer_pos {
            let in_canvas = canvas_rect.contains(pos);
            let (lx, ly) = to_local(pos);
            let in_page = lx >= 0.0 && lx <= page.width && ly >= 0.0 && ly <= page.height;

            if in_canvas {
                state.last_pointer_info = format!("({:.0}, {:.0}) • {:.0}%", lx, ly, state.zoom * 100.0);
            }

            if primary_pressed && in_canvas && in_page {
                if page.active_layer_locked() && style.pen_type != PenType::Lasso {
                    event = CanvasEvent::Toast("Active layer is locked".to_string());
                } else {
                    match style.pen_type {
                        pen if pen.is_ink_tool() => {
                            state.is_drawing = true;
                            state.active_points.clear();
                            let p = compute_velocity_pressure(None, lx, ly, now_ms, None);
                            state.active_points.push(Point::new(lx, ly, p, now_ms));
                        }
                        PenType::Eraser => {
                            state.is_erasing = true;
                            state.eraser_before = Some(PageContentState::capture(page));
                            state.eraser_changed = false;
                        }
                        PenType::Shape => {
                            let pt = Point::new(lx, ly, 0.6, now_ms);
                            state.shape_start = Some(pt);
                            state.shape_end = Some(pt);
                        }
                        PenType::Lasso => {
                            // If clicking inside existing selection bbox, drag selected strokes
                            let selected_refs: Vec<&Stroke> = page
                                .strokes
                                .iter()
                                .filter(|s| state.selected_stroke_ids.contains(&s.id))
                                .collect();
                            if let Some(bbox) = strokes_bounding_box(&selected_refs) {
                                if lx >= bbox.min_x - 10.0
                                    && lx <= bbox.max_x + 10.0
                                    && ly >= bbox.min_y - 10.0
                                    && ly <= bbox.max_y + 10.0
                                {
                                    state.dragging_lasso_selection = true;
                                    state.lasso_drag_before = Some(PageContentState::capture(page));
                                    state.lasso_drag_delta = Vec2::ZERO;
                                } else {
                                    state.selected_stroke_ids.clear();
                                    state.lasso_polygon = vec![Point::new(lx, ly, 0.5, now_ms)];
                                }
                            } else {
                                state.lasso_polygon = vec![Point::new(lx, ly, 0.5, now_ms)];
                            }
                        }
                        PenType::Text => {
                            let before = PageContentState::capture(page);
                            let pal = page.theme.palette();
                            page.text_blocks.push(TextBlock {
                                id: Uuid::new_v4().to_string(),
                                layer_id: page.active_layer_id.clone(),
                                x: lx,
                                y: ly,
                                width: 240.0,
                                height: 80.0,
                                text: "Double-click or type note...".to_string(),
                                font_size: 16.0,
                                color: pal.default_ink,
                            });
                            page.touch();
                            history.push(&page.id, before);
                            event = CanvasEvent::Mutated;
                        }
                        PenType::Code => {
                            let before = PageContentState::capture(page);
                            page.code_blocks.push(CodeBlock {
                                id: Uuid::new_v4().to_string(),
                                layer_id: page.active_layer_id.clone(),
                                x: lx,
                                y: ly,
                                width: 320.0,
                                height: 140.0,
                                language: "rust".to_string(),
                                code: "fn main() {\n    println!(\"Omninotes\");\n}".to_string(),
                            });
                            page.touch();
                            history.push(&page.id, before);
                            event = CanvasEvent::Mutated;
                        }
                        PenType::Pan => {}
                        _ => {}
                    }
                }
            } else if primary_down {
                if state.is_drawing {
                    let prev = state.active_points.last().copied();
                    let should_push = prev
                        .map(|p| ((lx - p.x).powi(2) + (ly - p.y).powi(2)).sqrt() >= 1.4)
                        .unwrap_or(true);
                    if should_push {
                        let p = compute_velocity_pressure(prev, lx, ly, now_ms, None);
                        state.active_points.push(Point::new(lx, ly, p, now_ms));
                    }
                } else if state.is_erasing {
                    let radius = (style.size * 0.8).max(8.0);
                    let active_layer = page.active_layer_id.clone();
                    let before_len = page.strokes.len();
                    page.strokes.retain(|s| {
                        if s.layer_id != active_layer {
                            return true;
                        }
                        !is_point_near_stroke(lx, ly, s, radius)
                    });
                    if page.strokes.len() != before_len {
                        state.eraser_changed = true;
                        page.touch();
                    }
                } else if state.shape_start.is_some() {
                    state.shape_end = Some(Point::new(lx, ly, 0.6, now_ms));
                } else if state.dragging_lasso_selection && response.dragged() {
                    let delta = response.drag_delta() / state.zoom;
                    translate_strokes(&mut page.strokes, &state.selected_stroke_ids, delta.x, delta.y);
                    state.invalidate_stroke_cache();
                    state.lasso_drag_delta += delta;
                } else if !state.lasso_polygon.is_empty() {
                    state.lasso_polygon.push(Point::new(lx, ly, 0.5, now_ms));
                }
            }
        }

        if primary_released {
            if state.is_drawing {
                state.is_drawing = false;
                if !state.active_points.is_empty() {
                    let before = PageContentState::capture(page);
                    let mut pts = std::mem::take(&mut state.active_points);
                    let mut snapped_msg: Option<String> = None;
                    if auto_snap_shapes && style.pen_type != PenType::Highlighter {
                        if let Some((kind, snapped)) = recognize_shape(&pts) {
                            pts = snapped;
                            snapped_msg = Some(format!("Snapped to {}", kind.label()));
                        }
                    }
                    page.strokes
                        .push(Stroke::new(page.active_layer_id.clone(), pts, style.clone()));
                    page.touch();
                    history.push(&page.id, before);
                    event = match snapped_msg {
                        Some(msg) => CanvasEvent::Toast(msg),
                        None => CanvasEvent::Mutated,
                    };
                }
            }
            if state.is_erasing {
                state.is_erasing = false;
                if state.eraser_changed {
                    if let Some(before) = state.eraser_before.take() {
                        history.push(&page.id, before);
                    }
                    event = CanvasEvent::Mutated;
                }
                state.eraser_before = None;
            }
            if let (Some(a), Some(b)) = (state.shape_start.take(), state.shape_end.take()) {
                let dist = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
                if dist > 8.0 {
                    let before = PageContentState::capture(page);
                    let pts = generate_shape_points(shape_kind, a, b);
                    page.strokes
                        .push(Stroke::new(page.active_layer_id.clone(), pts, style.clone()));
                    page.touch();
                    history.push(&page.id, before);
                    event = CanvasEvent::Mutated;
                }
            }
            if state.dragging_lasso_selection {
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
                state.selected_stroke_ids =
                    select_strokes_in_lasso(&page.strokes, &poly, Some(&page.active_layer_id));
            }
        }
    }

    event
}
