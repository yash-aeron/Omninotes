use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2};

use crate::model::{
    CustomElement, Notebook, PaperPattern, PaperTheme, PenType, ShapeKind, StickerKind,
    StrokeStyle, UiTheme, ViewMode,
};
use crate::ui::icons::{paint_tool_icon, ToolIcon};
use crate::ui::motion::Spring;
use crate::ui::theme::{
    accent_for, accent_soft_for, capsule_colors, to_color32, ACCENT, DANGER, INK_PALETTE, SUCCESS,
    WARN,
};

pub struct ToolbarUiState {
    pub show_sub_toolbar: bool,
    pub show_color_wheel: bool,
    pub show_pen_settings: bool,
    pub show_stickers_popover: bool,
    pub show_tools_popover: bool,
    pub show_export_popover: bool,
    pub show_more_popover: bool,
    pub pill_x_spring: Spring,
    pub last_tool_slot: usize,
    pub last_ink_pen: PenType,
    pub last_sub_width: f32,
}

impl Default for ToolbarUiState {
    fn default() -> Self {
        Self {
            show_sub_toolbar: true,
            show_color_wheel: false,
            show_pen_settings: false,
            show_stickers_popover: false,
            show_tools_popover: false,
            show_export_popover: false,
            show_more_popover: false,
            pill_x_spring: Spring::snappy(1.0),
            last_tool_slot: 1,
            last_ink_pen: PenType::Fountain,
            last_sub_width: 560.0,
        }
    }
}

impl ToolbarUiState {
    pub fn close_popover(&mut self) {
        self.show_color_wheel = false;
        self.show_pen_settings = false;
        self.show_stickers_popover = false;
        self.show_tools_popover = false;
        self.show_export_popover = false;
        self.show_more_popover = false;
    }

    pub fn any_popover_open(&self) -> bool {
        self.show_color_wheel
            || self.show_pen_settings
            || self.show_stickers_popover
            || self.show_tools_popover
            || self.show_export_popover
            || self.show_more_popover
    }
}

pub enum ToolbarAction {
    None,
    GoLibrary,
    SwitchTab(String),
    CloseTab(String),
    CloseOtherTabs(String),
    ToggleSidebar,
    TogglePagesPanel,
    OpenAddPageModal,
    Undo,
    Redo,
    SaveNow,
    ToggleAutoSave,
    SelectTool(PenType),
    SelectShapeKind(ShapeKind),
    ToggleLaserTrail,
    ToggleTapeAll(bool),
    AddSticker(StickerKind),
    StampCustomElement(String),
    DeleteCustomElement(String),
    InsertImage,
    PasteClipboard,
    ImportPdf,
    ClearPage,
    ToggleAutoSnap,
    ToggleScribbleErase,
    ToggleStrokeEraser,
    TogglePalmRejection,
    ToggleReadOnly,
    ToggleRuler,
    ToggleZoomWindow,
    ToggleViewMode,
    ToggleUiTheme,
    SetPattern(PaperPattern),
    SetTheme(PaperTheme),
    ToggleFlashcards,
    ToggleLayers,
    ToggleTimeLapse,
    ToggleHistory,
    ExportPdf,
    ExportCurrentPagePdf,
    ExportSvg,
    ExportPng,
    ExportMarkdown,
    ToggleMcp,
    ToggleAiSplit,
    OpenCommandPalette,
    ShowShortcuts,
    ToggleFocusMode,
    AddCodeBlock,
}

fn icon_btn(
    ui: &mut egui::Ui,
    icon: ToolIcon,
    active: bool,
    ui_theme: UiTheme,
    size: Vec2,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), accent_soft_for(ui_theme));
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, accent_for(ui_theme).linear_multiply(0.55)),
            egui::StrokeKind::Inside,
        );
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(150, 145, 135, 34),
        );
    }
    let icon_side = (size.x.min(size.y) - 6.0).clamp(15.0, 22.0);
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(icon_side));
    paint_tool_icon(ui, icon_rect, icon, 1.0);
    resp.on_hover_text(tooltip)
}

fn draw_swatch_row(
    ui: &mut egui::Ui,
    colors: &mut [[u8; 4]],
    active_color: &mut [u8; 4],
    allow_save_on_right_click: bool,
) {
    for (slot_i, slot) in colors.iter_mut().enumerate() {
        let col = to_color32(*slot);
        let selected = *active_color == *slot;
        let (dot_r, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
        ui.painter().circle_filled(dot_r.center(), 7.5, col);
        ui.painter().circle_stroke(
            dot_r.center(),
            7.5,
            Stroke::new(0.8_f32, Color32::from_gray(145)),
        );
        if selected {
            ui.painter()
                .circle_stroke(dot_r.center(), 9.5, Stroke::new(2.0_f32, ACCENT));
        }
        let resp = if allow_save_on_right_click {
            resp.on_hover_text(format!(
                "Color slot {} (Left-click: use, Right-click: save current color)",
                slot_i + 1
            ))
        } else {
            resp
        };
        if resp.clicked() {
            *active_color = *slot;
        }
        if allow_save_on_right_click && resp.secondary_clicked() {
            *slot = *active_color;
        }
    }
}

fn pen_tip_icon(pen: PenType) -> ToolIcon {
    match pen {
        PenType::Ballpoint => ToolIcon::PenBallpoint,
        PenType::Fountain => ToolIcon::PenFountain,
        PenType::Calligraphy => ToolIcon::PenCalligraphy,
        PenType::Brush => ToolIcon::PenBrush,
        PenType::Highlighter => ToolIcon::PenHighlighter,
        _ => ToolIcon::Pen,
    }
}

fn shape_icon(kind: ShapeKind) -> ToolIcon {
    match kind {
        ShapeKind::Line => ToolIcon::ShapeLine,
        ShapeKind::Arrow => ToolIcon::ShapeArrow,
        ShapeKind::Rectangle => ToolIcon::ShapeRect,
        ShapeKind::Circle => ToolIcon::ShapeCircle,
        ShapeKind::Triangle => ToolIcon::ShapeTriangle,
    }
}

fn sticker_preview_card(
    ui: &mut egui::Ui,
    kind: StickerKind,
    ui_theme: UiTheme,
) -> egui::Response {
    let size = Vec2::new(78.0, 56.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg_card = if ui_theme == UiTheme::Dark {
        Color32::from_rgb(40, 38, 35)
    } else {
        Color32::from_rgb(248, 245, 236)
    };
    let border = if resp.hovered() {
        accent_for(ui_theme)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke.color
    };
    ui.painter().rect_filled(rect, CornerRadius::same(8), bg_card);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.1_f32, border), egui::StrokeKind::Inside);

    let p = ui.painter();
    let preview = rect.shrink2(Vec2::new(8.0, 7.0));
    match kind {
        StickerKind::StickyNoteYellow
        | StickerKind::StickyNoteBlue
        | StickerKind::StickyNotePink
        | StickerKind::StickyNoteMint => {
            let fill = match kind {
                StickerKind::StickyNoteYellow => Color32::from_rgb(254, 240, 138),
                StickerKind::StickyNoteBlue => Color32::from_rgb(191, 219, 254),
                StickerKind::StickyNotePink => Color32::from_rgb(251, 207, 232),
                _ => Color32::from_rgb(167, 243, 208),
            };
            let note_r = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.center().y - 5.0),
                Vec2::new(42.0, 26.0),
            );
            p.rect_filled(note_r, CornerRadius::same(4), fill);
            p.rect_stroke(
                note_r,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, Color32::from_black_alpha(45)),
                egui::StrokeKind::Inside,
            );
            // Curled bottom-right corner
            p.add(Shape::convex_polygon(
                vec![
                    Pos2::new(note_r.right() - 8.0, note_r.bottom()),
                    Pos2::new(note_r.right(), note_r.bottom() - 8.0),
                    Pos2::new(note_r.right() - 8.0, note_r.bottom() - 8.0),
                ],
                Color32::from_black_alpha(38),
                Stroke::NONE,
            ));
            p.line_segment(
                [
                    Pos2::new(note_r.left() + 6.0, note_r.top() + 8.0),
                    Pos2::new(note_r.right() - 8.0, note_r.top() + 8.0),
                ],
                Stroke::new(1.5_f32, Color32::from_black_alpha(75)),
            );
            p.line_segment(
                [
                    Pos2::new(note_r.left() + 6.0, note_r.top() + 14.0),
                    Pos2::new(note_r.right() - 14.0, note_r.top() + 14.0),
                ],
                Stroke::new(1.5_f32, Color32::from_black_alpha(65)),
            );
        }
        StickerKind::BadgeImportant
        | StickerKind::BadgeTodo
        | StickerKind::BadgeExam
        | StickerKind::BadgeIdea => {
            let (fill, fg, short) = match kind {
                StickerKind::BadgeImportant => (DANGER, Color32::WHITE, "IMPORTANT"),
                StickerKind::BadgeTodo => (ACCENT, Color32::WHITE, "TO-DO"),
                StickerKind::BadgeExam => (WARN, Color32::BLACK, "EXAM TIP"),
                _ => (SUCCESS, Color32::WHITE, "KEY IDEA"),
            };
            let pill = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.center().y - 5.0),
                Vec2::new(preview.width(), 20.0),
            );
            p.rect_filled(pill, CornerRadius::same(10), fill);
            p.text(
                pill.center(),
                egui::Align2::CENTER_CENTER,
                short,
                egui::FontId::proportional(9.5),
                fg,
            );
        }
        StickerKind::CheckBox => {
            let bx = Rect::from_center_size(
                Pos2::new(rect.center().x - 16.0, rect.center().y - 6.0),
                Vec2::splat(16.0),
            );
            p.rect_filled(bx, CornerRadius::same(4), SUCCESS);
            p.line_segment(
                [
                    Pos2::new(bx.left() + 3.5, bx.center().y + 0.5),
                    Pos2::new(bx.center().x - 1.0, bx.bottom() - 4.0),
                ],
                Stroke::new(2.0_f32, Color32::WHITE),
            );
            p.line_segment(
                [
                    Pos2::new(bx.center().x - 1.0, bx.bottom() - 4.0),
                    Pos2::new(bx.right() - 3.5, bx.top() + 4.0),
                ],
                Stroke::new(2.0_f32, Color32::WHITE),
            );
            p.line_segment(
                [
                    Pos2::new(bx.right() + 5.0, bx.center().y),
                    Pos2::new(rect.right() - 10.0, bx.center().y),
                ],
                Stroke::new(2.2_f32, ui.visuals().text_color()),
            );
        }
        StickerKind::Star => {
            let c = Pos2::new(rect.center().x, rect.center().y - 6.0);
            let mut pts = Vec::with_capacity(10);
            for i in 0..10 {
                let ang = (i as f32 * 36.0 - 90.0).to_radians();
                let r = if i % 2 == 0 { 13.5 } else { 5.8 };
                pts.push(Pos2::new(c.x + ang.cos() * r, c.y + ang.sin() * r));
            }
            p.add(Shape::closed_line(pts.clone(), Stroke::new(1.5_f32, Color32::from_rgb(180, 83, 9))));
            p.circle_filled(c, 5.5, Color32::from_rgb(250, 204, 21));
            for i in 0..5 {
                let tip = pts[i * 2];
                p.line_segment([c, tip], Stroke::new(4.0_f32, Color32::from_rgb(250, 204, 21)));
            }
        }
        StickerKind::CalloutArrow => {
            let pill = Rect::from_center_size(
                Pos2::new(rect.center().x, rect.center().y - 6.0),
                Vec2::new(56.0, 20.0),
            );
            p.rect_filled(pill, CornerRadius::same(6), Color32::from_rgb(99, 102, 241));
            p.line_segment(
                [
                    Pos2::new(pill.left() + 8.0, pill.center().y),
                    Pos2::new(pill.right() - 10.0, pill.center().y),
                ],
                Stroke::new(2.2_f32, Color32::WHITE),
            );
            p.line_segment(
                [
                    Pos2::new(pill.right() - 15.0, pill.center().y - 4.0),
                    Pos2::new(pill.right() - 9.0, pill.center().y),
                ],
                Stroke::new(2.2_f32, Color32::WHITE),
            );
            p.line_segment(
                [
                    Pos2::new(pill.right() - 15.0, pill.center().y + 4.0),
                    Pos2::new(pill.right() - 9.0, pill.center().y),
                ],
                Stroke::new(2.2_f32, Color32::WHITE),
            );
        }
    }

    let short_caption = match kind {
        StickerKind::StickyNoteYellow => "Yellow",
        StickerKind::StickyNoteBlue => "Blue Note",
        StickerKind::StickyNotePink => "Pink Note",
        StickerKind::StickyNoteMint => "Mint Note",
        StickerKind::BadgeImportant => "Important",
        StickerKind::BadgeTodo => "To-Do",
        StickerKind::BadgeExam => "Exam Tip",
        StickerKind::BadgeIdea => "Key Idea",
        StickerKind::CheckBox => "Checklist",
        StickerKind::Star => "Star",
        StickerKind::CalloutArrow => "Callout",
    };
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 8.5),
        egui::Align2::CENTER_CENTER,
        short_caption,
        egui::FontId::proportional(9.5),
        ui.visuals().weak_text_color(),
    );

    resp.on_hover_text(format!("Stamp {} onto canvas", kind.label()))
}

fn tool_menu_row(
    ui: &mut egui::Ui,
    icon: ToolIcon,
    label: &str,
    active: bool,
    ui_theme: UiTheme,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), accent_soft_for(ui_theme));
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(150, 145, 135, 34),
        );
    }
    let icon_r = Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(17.0));
    paint_tool_icon(ui, icon_r, icon, 1.0);
    ui.painter().text(
        Pos2::new(rect.left() + 31.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(12.5),
        if active {
            accent_for(ui_theme)
        } else {
            ui.visuals().text_color()
        },
    );
    resp
}

/// Resolve which pen the Pen slot selects when clicked.
///
/// Slot 1 keeps the active ink tool if one is already active, and otherwise
/// restores the last ink pen the user had selected instead of hardcoding Fountain.
fn pen_slot_choice(
    slot_idx: usize,
    clicked_pen: PenType,
    current_pen: PenType,
    last_ink_pen: PenType,
) -> PenType {
    if slot_idx == 1 {
        if current_pen.is_ink_tool() {
            current_pen
        } else {
            last_ink_pen
        }
    } else {
        clicked_pen
    }
}

fn clamp_safe(val: f32, min_v: f32, max_v: f32) -> f32 {
    val.clamp(min_v, max_v.max(min_v))
}

/// Clutter-free Goodnotes-style editor header + illustrated icons + contextual sub-toolbars + visual Stickers & Color Wheel popovers.
#[allow(clippy::too_many_arguments)]
pub fn show_editor_header(
    ctx: &egui::Context,
    ui_theme: UiTheme,
    notebooks: &[Notebook],
    open_tabs: &[String],
    active_nb_id: &str,
    page_title: &mut String,
    page_pattern: PaperPattern,
    page_theme: PaperTheme,
    style: &mut StrokeStyle,
    shape_kind: ShapeKind,
    laser_trail_mode: bool,
    auto_snap_shapes: bool,
    scribble_to_erase: bool,
    stroke_eraser_mode: bool,
    palm_rejection: bool,
    auto_save_enabled: bool,
    dirty: bool,
    has_save_error: bool,
    save_tooltip: &str,
    read_only_mode: bool,
    ruler_enabled: bool,
    zoom_window_open: bool,
    view_mode: ViewMode,
    show_pages: bool,
    show_ai: bool,
    quick_colors: &mut [[u8; 4]; 3],
    quick_sizes: &mut [f32; 3],
    custom_elements: &[CustomElement],
    state: &mut ToolbarUiState,
) -> (ToolbarAction, Vec<Rect>) {
    let mut action = ToolbarAction::None;
    let mut overlay_rects: Vec<Rect> = Vec::new();

    if style.pen_type.is_ink_tool() {
        state.last_ink_pen = style.pen_type;
    }

    // Map active PenType cleanly to the 10-button primary center strip
    let active_slot = match style.pen_type {
        PenType::Lasso => 0,
        PenType::Ballpoint
        | PenType::Fountain
        | PenType::Calligraphy
        | PenType::Brush
        | PenType::Highlighter => 1,
        PenType::Eraser => 2,
        PenType::Text | PenType::Code => 3,
        // slot 4 is Stickers popover trigger, slot 5 is 1-click Image
        PenType::Shape => 6,
        PenType::Tape => 7,
        PenType::Laser => 8,
        PenType::Pan => 9,
    };
    if active_slot != state.last_tool_slot {
        state.last_tool_slot = active_slot;
        state.pill_x_spring.set_target(active_slot as f32);
        state.close_popover();
        if matches!(active_slot, 1 | 2 | 6) {
            state.show_sub_toolbar = true;
        }
    }

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    if state.pill_x_spring.step(dt) {
        ctx.request_repaint();
    }

    let mut strip_center_x = ctx.screen_rect().center().x;
    let mut stickers_btn_x = strip_center_x;
    let mut tools_btn_x = strip_center_x + 180.0;
    let mut export_btn_x = ctx.screen_rect().right() - 78.0;
    let mut more_btn_x = ctx.screen_rect().right() - 26.0;

    let panel_resp = egui::TopBottomPanel::top("calm_top_header")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(12, 4)),
        )
        .show(ctx, |ui| {
            // Row 1: Compact browser-style Home + Notebook Tabs + Page Title + Autosave Pill + New Page
            ui.horizontal(|ui| {
                if icon_btn(
                    ui,
                    ToolIcon::Home,
                    false,
                    ui_theme,
                    Vec2::new(28.0, 24.0),
                    "Library Shelf",
                )
                .clicked()
                {
                    action = ToolbarAction::GoLibrary;
                }

                for tab_id in open_tabs.iter() {
                    if let Some(nb) = notebooks.iter().find(|n| &n.id == tab_id) {
                        let is_active = tab_id == active_nb_id;
                        let fill = if is_active {
                            accent_soft_for(ui_theme)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let text_col = if is_active {
                            accent_for(ui_theme)
                        } else {
                            ui.visuals().text_color()
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(8, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let tab_label = if nb.title.chars().count() > 18 {
                                        let short: String = nb.title.chars().take(17).collect();
                                        format!("{short}...")
                                    } else {
                                        nb.title.clone()
                                    };
                                    let tab_resp = ui.add(
                                        egui::Button::new(
                                            RichText::new(tab_label).size(12.0).color(text_col),
                                        )
                                        .frame(false),
                                    );
                                    if tab_resp.clicked() {
                                        action = ToolbarAction::SwitchTab(nb.id.clone());
                                    }
                                    if open_tabs.len() > 1 && tab_resp.middle_clicked() {
                                        action = ToolbarAction::CloseTab(nb.id.clone());
                                    }
                                    tab_resp.context_menu(|ui| {
                                        if open_tabs.len() > 1 {
                                            if ui.button("Close Tab (Ctrl+W)").clicked() {
                                                action = ToolbarAction::CloseTab(nb.id.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button("Close Other Tabs").clicked() {
                                                action =
                                                    ToolbarAction::CloseOtherTabs(nb.id.clone());
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                    if open_tabs.len() > 1
                                        && ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("x").size(10.5).color(text_col),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                    {
                                        action = ToolbarAction::CloseTab(nb.id.clone());
                                    }
                                });
                            });
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_btn(
                        ui,
                        ToolIcon::AddPage,
                        false,
                        ui_theme,
                        Vec2::new(26.0, 24.0),
                        "Add New Page (Ctrl+Shift+N)",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::OpenAddPageModal;
                    }

                    // Autosave / Save status pill
                    let (save_lbl, save_col) = if has_save_error {
                        ("Save Err", DANGER)
                    } else if dirty {
                        if auto_save_enabled {
                            ("Saving...", WARN)
                        } else {
                            ("Save*", WARN)
                        }
                    } else if auto_save_enabled {
                        ("Saved", SUCCESS)
                    } else {
                        ("Save", ui.visuals().weak_text_color())
                    };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(save_lbl).size(10.5).color(save_col))
                                .frame(true)
                                .corner_radius(CornerRadius::same(10)),
                        )
                        .on_hover_text(save_tooltip)
                        .clicked()
                    {
                        action = ToolbarAction::SaveNow;
                    }

                    ui.add(
                        egui::TextEdit::singleline(page_title)
                            .frame(false)
                            .desired_width(220.0)
                            .hint_text("Untitled Page"),
                    );
                });
            });

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            // Row 2: Clutter-free illustrated Goodnotes icon strip
            ui.horizontal(|ui| {
                if icon_btn(
                    ui,
                    ToolIcon::Sidebar,
                    show_pages,
                    ui_theme,
                    Vec2::new(30.0, 28.0),
                    "Toggle Pages Drawer (Ctrl+P)",
                )
                .clicked()
                {
                    action = ToolbarAction::TogglePagesPanel;
                }
                if icon_btn(
                    ui,
                    ToolIcon::Search,
                    false,
                    ui_theme,
                    Vec2::new(30.0, 28.0),
                    "Search & Command Palette (Ctrl+K)",
                )
                .clicked()
                {
                    action = ToolbarAction::OpenCommandPalette;
                }
                if icon_btn(
                    ui,
                    ToolIcon::Sparkles,
                    show_ai,
                    ui_theme,
                    Vec2::new(30.0, 28.0),
                    "Local AI Assistant (llama.cpp / Ollama / OpenAI)",
                )
                .clicked()
                {
                    action = ToolbarAction::ToggleAiSplit;
                }
                if icon_btn(
                    ui,
                    ToolIcon::PdfImport,
                    false,
                    ui_theme,
                    Vec2::new(30.0, 28.0),
                    "Import PDF Book (up to 512 MB / 5,000 pages)",
                )
                .clicked()
                {
                    action = ToolbarAction::ImportPdf;
                }

                // Center primary tool icons (10 crisp Goodnotes-style illustrated buttons)
                let avail = ui.available_width();
                let tool_count = 10usize;
                let right_reserve = 114.0_f32;
                let slot_gap = if avail < 520.0 { 2.0 } else { 3.0 };
                let slot_w = ((avail - right_reserve - 46.0 - (tool_count as f32 - 1.0) * slot_gap)
                    / tool_count as f32)
                    .clamp(24.0, 34.0);
                let tools_w = tool_count as f32 * slot_w + (tool_count - 1) as f32 * slot_gap;
                let pad_left = ((avail - tools_w - right_reserve) * 0.5).max(6.0);
                ui.add_space(pad_left);

                let (strip_rect, _) =
                    ui.allocate_exact_size(Vec2::new(tools_w, 30.0), Sense::hover());
                strip_center_x = strip_rect.center().x;

                let accent = accent_for(ui_theme);
                let pill_x = strip_rect.left() + state.pill_x_spring.value * (slot_w + slot_gap);
                let pill_rect =
                    Rect::from_min_size(Pos2::new(pill_x, strip_rect.top()), Vec2::new(slot_w, 30.0));
                ui.painter()
                    .rect_filled(pill_rect, CornerRadius::same(7), accent_soft_for(ui_theme));

                let effective_ink_pen = if style.pen_type.is_ink_tool() {
                    style.pen_type
                } else {
                    state.last_ink_pen
                };
                let pen_icon = if effective_ink_pen == PenType::Highlighter {
                    ToolIcon::Highlighter
                } else {
                    ToolIcon::Pen
                };

                #[derive(Clone, Copy)]
                enum SlotAction {
                    Pen(PenType),
                    Stickers,
                    Image,
                }

                let center_tools: [(usize, ToolIcon, &str, SlotAction); 10] = [
                    (0, ToolIcon::Lasso, "Lasso Select (7) — circle ink, text & images to move, resize or delete", SlotAction::Pen(PenType::Lasso)),
                    (1, pen_icon, "Pen & Highlighter (1-5) — click again to show/hide pen bar", SlotAction::Pen(PenType::Fountain)),
                    (2, ToolIcon::Eraser, "Eraser (6)", SlotAction::Pen(PenType::Eraser)),
                    (3, ToolIcon::Text, "Text Box — click page to type", SlotAction::Pen(PenType::Text)),
                    (4, ToolIcon::Stickers, "Stickers, Callouts & Saved Elements", SlotAction::Stickers),
                    (5, ToolIcon::Image, "Insert Image from File", SlotAction::Image),
                    (6, ToolIcon::Shapes, "Shapes (8) — Line, Arrow, Rectangle, Circle, Triangle", SlotAction::Pen(PenType::Shape)),
                    (7, ToolIcon::Tape, "Study Tape (T) — hide & reveal notes", SlotAction::Pen(PenType::Tape)),
                    (8, ToolIcon::Laser, "Laser Pointer (L)", SlotAction::Pen(PenType::Laser)),
                    (9, ToolIcon::Hand, "Hand Pan Tool", SlotAction::Pen(PenType::Pan)),
                ];

                for (slot_idx, icon, tip, slot_act) in center_tools {
                    let r = Rect::from_min_size(
                        Pos2::new(
                            strip_rect.left() + slot_idx as f32 * (slot_w + slot_gap),
                            strip_rect.top(),
                        ),
                        Vec2::new(slot_w, 30.0),
                    );
                    if slot_idx == 4 {
                        stickers_btn_x = r.center().x;
                    }
                    let resp = ui.interact(r, egui::Id::new(("gn_tool", slot_idx)), Sense::click());
                    let is_active = active_slot == slot_idx
                        || (slot_idx == 4 && state.show_stickers_popover);
                    if is_active {
                        ui.painter().rect_stroke(
                            r,
                            CornerRadius::same(7),
                            Stroke::new(1.0_f32, accent.linear_multiply(0.45)),
                            egui::StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::same(7),
                            Color32::from_rgba_unmultiplied(150, 145, 135, 32),
                        );
                    }
                    let icon_rect =
                        Rect::from_center_size(r.center(), Vec2::splat((slot_w - 10.0).clamp(14.0, 20.0)));
                    paint_tool_icon(ui, icon_rect, icon, 1.0);

                    if resp.on_hover_text(tip).clicked() {
                        match slot_act {
                            SlotAction::Image => {
                                state.close_popover();
                                action = ToolbarAction::InsertImage;
                            }
                            SlotAction::Stickers => {
                                let next = !state.show_stickers_popover;
                                state.close_popover();
                                state.show_stickers_popover = next;
                            }
                            SlotAction::Pen(pen) => {
                                state.show_stickers_popover = false;
                                state.show_tools_popover = false;
                                if active_slot == slot_idx {
                                    state.show_sub_toolbar = !state.show_sub_toolbar;
                                    if !state.show_sub_toolbar {
                                        state.close_popover();
                                    }
                                } else {
                                    let chosen = pen_slot_choice(
                                        slot_idx,
                                        pen,
                                        style.pen_type,
                                        state.last_ink_pen,
                                    );
                                    action = ToolbarAction::SelectTool(chosen);
                                    state.show_sub_toolbar = true;
                                }
                            }
                        }
                    }
                }

                // Visual Extra Canvas Tools toggle button (replaces old plain text submenu!)
                let tools_resp = icon_btn(
                    ui,
                    ToolIcon::Tools,
                    state.show_tools_popover,
                    ui_theme,
                    Vec2::new(30.0, 28.0),
                    "Canvas Tools — Code Block, Ruler, Zoom Box, Flashcards, Layers",
                );
                tools_btn_x = tools_resp.rect.center().x;
                if tools_resp.clicked() {
                    let next = !state.show_tools_popover;
                    state.close_popover();
                    state.show_tools_popover = next;
                }

                // Right utilities: Overflow (...) icon popover, Export icon popover, + Page
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let more_resp = icon_btn(
                        ui,
                        ToolIcon::More,
                        state.show_more_popover,
                        ui_theme,
                        Vec2::new(28.0, 28.0),
                        "Notebook View, Theme, History & Auto-Save",
                    );
                    more_btn_x = more_resp.rect.right();
                    if more_resp.clicked() {
                        let next = !state.show_more_popover;
                        state.close_popover();
                        state.show_more_popover = next;
                    }

                    let exp_resp = icon_btn(
                        ui,
                        ToolIcon::Export,
                        state.show_export_popover,
                        ui_theme,
                        Vec2::new(28.0, 28.0),
                        "Export & Paper Stationery",
                    );
                    export_btn_x = exp_resp.rect.right();
                    if exp_resp.clicked() {
                        let next = !state.show_export_popover;
                        state.close_popover();
                        state.show_export_popover = next;
                    }
                });
            });
        });

    let header_bottom = panel_resp.response.rect.bottom();
    let (cap_bg, cap_border) = capsule_colors(ui_theme);
    let screen = ctx.screen_rect();
    let top_popover_open = state.show_stickers_popover
        || state.show_tools_popover
        || state.show_export_popover
        || state.show_more_popover;
    let show_bar =
        state.show_sub_toolbar && !top_popover_open && matches!(active_slot, 1 | 2 | 6 | 7 | 8);

    let mut wheel_anchor_x = strip_center_x;
    let mut sub_bar_bottom = header_bottom + 42.0;

    if show_bar {
        let min_left = if show_pages { 248.0 + 96.0 } else { 96.0 };
        let half_est = (state.last_sub_width * 0.5).clamp(110.0, 340.0);
        let min_center = (screen.left() + min_left + half_est).min(screen.center().x);
        let max_center = (screen.right() - half_est - 12.0).max(min_center);
        let clamped_center = strip_center_x.clamp(min_center, max_center);
        let sub_area = egui::Area::new(egui::Id::new("goodnotes_sub_toolbar_pill"))
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(clamped_center, header_bottom + 6.0))
            .constrain_to(screen)
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(14))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: Color32::from_black_alpha(65),
                    })
                    .inner_margin(Margin::symmetric(10, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            match active_slot {
                                1 => {
                                    // Illustrated Pen nib buttons
                                    for (pen, pen_tip) in [
                                        (PenType::Ballpoint, "Ballpoint Pen (1)"),
                                        (PenType::Fountain, "Fountain Pen (2)"),
                                        (PenType::Calligraphy, "Calligraphy Pen (3)"),
                                        (PenType::Brush, "Brush Pen (4)"),
                                        (PenType::Highlighter, "Highlighter (5)"),
                                    ] {
                                        if icon_btn(
                                            ui,
                                            pen_tip_icon(pen),
                                            style.pen_type == pen,
                                            ui_theme,
                                            Vec2::new(26.0, 24.0),
                                            pen_tip,
                                        )
                                        .clicked()
                                        {
                                            let saved_col = style.color;
                                            state.last_ink_pen = pen;
                                            action = ToolbarAction::SelectTool(pen);
                                            style.color = saved_col;
                                        }
                                    }

                                    ui.separator();

                                    // 3 customizable stroke thickness preview buttons (right-click to save current size)
                                    for sz_slot in quick_sizes.iter_mut() {
                                        let sz = *sz_slot;
                                        let is_sz = (style.size - sz).abs() < 0.35;
                                        let (r, resp) =
                                            ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                                        if is_sz {
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(6),
                                                accent_soft_for(ui_theme),
                                            );
                                        }
                                        let stroke_w = (sz * 0.48).clamp(1.2, 4.6);
                                        ui.painter().line_segment(
                                            [
                                                Pos2::new(r.left() + 4.0, r.center().y),
                                                Pos2::new(r.right() - 4.0, r.center().y),
                                            ],
                                            Stroke::new(stroke_w, ui.visuals().text_color()),
                                        );
                                        let resp = resp.on_hover_text(format!(
                                            "Width {sz:.1}px (right-click to save {:.1}px)",
                                            style.size
                                        ));
                                        if resp.clicked() {
                                            style.size = sz;
                                        } else if resp.secondary_clicked() {
                                            *sz_slot = style.size.clamp(1.0, 28.0);
                                        }
                                    }

                                    ui.separator();

                                    // Quick ink slots + extra swatches + HSV Color Wheel button
                                    draw_swatch_row(ui, quick_colors, &mut style.color, true);
                                    let mut extra = [INK_PALETTE[3], INK_PALETTE[4], INK_PALETTE[5]];
                                    draw_swatch_row(ui, &mut extra, &mut style.color, false);

                                    let cw_resp = icon_btn(
                                        ui,
                                        ToolIcon::ColorWheel,
                                        state.show_color_wheel,
                                        ui_theme,
                                        Vec2::splat(24.0),
                                        "Color Wheel & Custom Colors",
                                    );
                                    wheel_anchor_x = cw_resp.rect.center().x;
                                    if cw_resp.clicked() {
                                        let next = !state.show_color_wheel;
                                        state.close_popover();
                                        state.show_color_wheel = next;
                                    }

                                    let set_resp = icon_btn(
                                        ui,
                                        ToolIcon::Settings,
                                        state.show_pen_settings,
                                        ui_theme,
                                        Vec2::splat(24.0),
                                        "Pen Gestures (Draw & Hold, Scribble-Erase, Size)",
                                    );
                                    if set_resp.clicked() {
                                        let next = !state.show_pen_settings;
                                        state.close_popover();
                                        state.show_pen_settings = next;
                                    }
                                }
                                2 => {
                                    // Eraser sub-toolbar with illustrated icons: Standard vs Stroke + 3 sizes + Clear Page
                                    if icon_btn(
                                        ui,
                                        ToolIcon::EraserStandard,
                                        !stroke_eraser_mode,
                                        ui_theme,
                                        Vec2::new(28.0, 24.0),
                                        "Standard Eraser — erase only touched parts of strokes",
                                    )
                                    .clicked()
                                        && stroke_eraser_mode
                                    {
                                        action = ToolbarAction::ToggleStrokeEraser;
                                    }
                                    if icon_btn(
                                        ui,
                                        ToolIcon::EraserStroke,
                                        stroke_eraser_mode,
                                        ui_theme,
                                        Vec2::new(28.0, 24.0),
                                        "Stroke Eraser — erase entire stroke on touch",
                                    )
                                    .clicked()
                                        && !stroke_eraser_mode
                                    {
                                        action = ToolbarAction::ToggleStrokeEraser;
                                    }
                                    ui.separator();
                                    for (sz, lbl, r_vis) in [
                                        (10.0_f32, "Small (10px)", 3.5_f32),
                                        (18.0, "Medium (18px)", 5.5),
                                        (30.0, "Large (30px)", 8.0),
                                    ] {
                                        let is_sz = (style.size - sz).abs() < 2.0;
                                        let (r, resp) =
                                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                                        if is_sz {
                                            ui.painter().rect_filled(
                                                r,
                                                CornerRadius::same(6),
                                                accent_soft_for(ui_theme),
                                            );
                                        }
                                        ui.painter().circle_stroke(
                                            r.center(),
                                            r_vis,
                                            Stroke::new(1.3_f32, ui.visuals().text_color()),
                                        );
                                        if resp.on_hover_text(lbl).clicked() {
                                            style.size = sz;
                                        }
                                    }
                                    ui.separator();
                                    if ui
                                        .button(RichText::new("Clear Page").color(DANGER))
                                        .clicked()
                                    {
                                        action = ToolbarAction::ClearPage;
                                    }
                                }
                                6 => {
                                    // Shapes sub-toolbar with illustrated shape buttons
                                    for kind in ShapeKind::ALL {
                                        if icon_btn(
                                            ui,
                                            shape_icon(kind),
                                            shape_kind == kind,
                                            ui_theme,
                                            Vec2::new(26.0, 24.0),
                                            kind.label(),
                                        )
                                        .clicked()
                                        {
                                            action = ToolbarAction::SelectShapeKind(kind);
                                        }
                                    }
                                    ui.separator();
                                    draw_swatch_row(ui, quick_colors, &mut style.color, true);
                                    let cw_resp = icon_btn(
                                        ui,
                                        ToolIcon::ColorWheel,
                                        state.show_color_wheel,
                                        ui_theme,
                                        Vec2::splat(24.0),
                                        "Shape Color Wheel",
                                    );
                                    wheel_anchor_x = cw_resp.rect.center().x;
                                    if cw_resp.clicked() {
                                        let next = !state.show_color_wheel;
                                        state.close_popover();
                                        state.show_color_wheel = next;
                                    }
                                }
                                7 => {
                                    ui.label(RichText::new("Study Tape:").size(11.5).weak());
                                    if ui.small_button("Hide All").clicked() {
                                        action = ToolbarAction::ToggleTapeAll(false);
                                    }
                                    if ui.small_button("Reveal All").clicked() {
                                        action = ToolbarAction::ToggleTapeAll(true);
                                    }
                                }
                                8 => {
                                    ui.label(RichText::new("Laser:").size(11.5).weak());
                                    if ui
                                        .selectable_label(laser_trail_mode, "Trail")
                                        .clicked()
                                        && !laser_trail_mode
                                    {
                                        action = ToolbarAction::ToggleLaserTrail;
                                    }
                                    if ui
                                        .selectable_label(!laser_trail_mode, "Dot")
                                        .clicked()
                                        && laser_trail_mode
                                    {
                                        action = ToolbarAction::ToggleLaserTrail;
                                    }
                                }
                                _ => {}
                            }
                        });
                    });
            });
        let new_sub_w = sub_area.response.rect.width().max(120.0);
        if (new_sub_w - state.last_sub_width).abs() > 2.0 {
            state.last_sub_width = new_sub_w;
        }
        overlay_rects.push(sub_area.response.rect);
        sub_bar_bottom = sub_area.response.rect.bottom();
    }

    // Visual Stickers & Elements Grid Popover (Goodnotes-style miniature card picker!)
    if state.show_stickers_popover {
        let pop_w = 278.0_f32;
        let pop_x = clamp_safe(
            stickers_btn_x - pop_w * 0.5,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let st_area = egui::Area::new(egui::Id::new("goodnotes_stickers_popover"))
            .fixed_pos(Pos2::new(pop_x, header_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 24.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Stickers & Elements").strong().size(12.5));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Done").clicked() {
                                    state.show_stickers_popover = false;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        for chunk in StickerKind::ALL.chunks(3) {
                            ui.horizontal(|ui| {
                                for &kind in chunk {
                                    if sticker_preview_card(ui, kind, ui_theme).clicked() {
                                        action = ToolbarAction::AddSticker(kind);
                                        state.show_stickers_popover = false;
                                    }
                                }
                            });
                            ui.add_space(4.0);
                        }
                        if !custom_elements.is_empty() {
                            ui.separator();
                            ui.label(RichText::new("Saved Elements").size(11.0).weak());
                            ui.horizontal_wrapped(|ui| {
                                for el in custom_elements {
                                    ui.horizontal(|ui| {
                                        if ui.small_button(&el.name).clicked() {
                                            action = ToolbarAction::StampCustomElement(el.id.clone());
                                            state.show_stickers_popover = false;
                                        }
                                        if ui.small_button("x").clicked() {
                                            action = ToolbarAction::DeleteCustomElement(el.id.clone());
                                        }
                                    });
                                }
                            });
                        }
                    });
            });
        overlay_rects.push(st_area.response.rect);
    }

    // Illustrated Tools Popover (Code Block, Ruler, Zoom Box, Flashcards, Layers)
    if state.show_tools_popover {
        let pop_w = 228.0_f32;
        let pop_x = clamp_safe(
            tools_btn_x - pop_w * 0.5,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let t_area = egui::Area::new(egui::Id::new("goodnotes_tools_popover"))
            .fixed_pos(Pos2::new(pop_x, header_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 20.0);
                        if tool_menu_row(
                            ui,
                            ToolIcon::Image,
                            "Paste from Clipboard (Ctrl+V)",
                            false,
                            ui_theme,
                        )
                        .clicked()
                        {
                            action = ToolbarAction::PasteClipboard;
                            state.show_tools_popover = false;
                        }
                        if tool_menu_row(
                            ui,
                            ToolIcon::Code,
                            "Insert Code Block",
                            false,
                            ui_theme,
                        )
                        .clicked()
                        {
                            action = ToolbarAction::AddCodeBlock;
                            state.show_tools_popover = false;
                        }
                        if tool_menu_row(
                            ui,
                            ToolIcon::Ruler,
                            "Straightedge Ruler (R)",
                            ruler_enabled,
                            ui_theme,
                        )
                        .clicked()
                        {
                            action = ToolbarAction::ToggleRuler;
                            state.show_tools_popover = false;
                        }
                        if tool_menu_row(
                            ui,
                            ToolIcon::ZoomBox,
                            "Precision Zoom Box (Ctrl+Shift+M)",
                            zoom_window_open,
                            ui_theme,
                        )
                        .clicked()
                        {
                            action = ToolbarAction::ToggleZoomWindow;
                            state.show_tools_popover = false;
                        }
                        if tool_menu_row(
                            ui,
                            ToolIcon::Flashcards,
                            "Study Flashcards",
                            false,
                            ui_theme,
                        )
                        .clicked()
                        {
                            action = ToolbarAction::ToggleFlashcards;
                            state.show_tools_popover = false;
                        }
                        if tool_menu_row(ui, ToolIcon::Layers, "Canvas Layers", false, ui_theme)
                            .clicked()
                        {
                            action = ToolbarAction::ToggleLayers;
                            state.show_tools_popover = false;
                        }
                    });
            });
        overlay_rects.push(t_area.response.rect);
    }

    // Export & Paper Stationery Popover
    if state.show_export_popover {
        let pop_w = 244.0_f32;
        let pop_x = clamp_safe(
            export_btn_x - pop_w,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let e_area = egui::Area::new(egui::Id::new("goodnotes_export_popover"))
            .fixed_pos(Pos2::new(pop_x, header_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 20.0);
                        ui.label(RichText::new("Export").strong().size(12.0));
                        for (lbl, act) in [
                            ("Export Current Page as PDF (.pdf)", ToolbarAction::ExportCurrentPagePdf),
                            ("Export Notebook as PDF (.pdf)", ToolbarAction::ExportPdf),
                            ("Export Page as PNG (.png)", ToolbarAction::ExportPng),
                            ("Export Page as SVG (.svg)", ToolbarAction::ExportSvg),
                            ("Export Page as Markdown (.md)", ToolbarAction::ExportMarkdown),
                        ] {
                            if ui.button(lbl).clicked() {
                                action = act;
                                state.show_export_popover = false;
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new("Paper Template").strong().size(11.5));
                        ui.horizontal_wrapped(|ui| {
                            for pat in PaperPattern::ALL {
                                if ui.selectable_label(page_pattern == pat, pat.label()).clicked() {
                                    action = ToolbarAction::SetPattern(pat);
                                    state.show_export_popover = false;
                                }
                            }
                        });
                        ui.separator();
                        ui.label(RichText::new("Paper Theme").strong().size(11.5));
                        ui.horizontal_wrapped(|ui| {
                            for th in PaperTheme::ALL {
                                if ui.selectable_label(page_theme == th, th.label()).clicked() {
                                    action = ToolbarAction::SetTheme(th);
                                    state.show_export_popover = false;
                                }
                            }
                        });
                    });
            });
        overlay_rects.push(e_area.response.rect);
    }

    // Overflow More Options Popover
    if state.show_more_popover {
        let pop_w = 242.0_f32;
        let pop_x = clamp_safe(
            more_btn_x - pop_w,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let m_area = egui::Area::new(egui::Id::new("goodnotes_more_popover"))
            .fixed_pos(Pos2::new(pop_x, header_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 20.0);
                        let mut auto_on = auto_save_enabled;
                        if ui
                            .checkbox(&mut auto_on, "Auto-Save Changes")
                            .on_hover_text("Automatically save workspace ~0.5s after edits")
                            .changed()
                        {
                            action = ToolbarAction::ToggleAutoSave;
                        }
                        if ui.button("Save Now (Ctrl+S)").clicked() {
                            action = ToolbarAction::SaveNow;
                            state.show_more_popover = false;
                        }
                        ui.separator();
                        if ui
                            .button(match ui_theme {
                                UiTheme::Dark => "Paper Theme (Light)",
                                UiTheme::Light => "Ink Theme (Dark)",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleUiTheme;
                            state.show_more_popover = false;
                        }
                        if ui
                            .button(match view_mode {
                                ViewMode::Classic => "Infinite Canvas Mode",
                                ViewMode::Infinite => "Classic Page Mode",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleViewMode;
                            state.show_more_popover = false;
                        }
                        if ui
                            .button(if read_only_mode {
                                "Switch to Edit Mode"
                            } else {
                                "Read-Only Lock"
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleReadOnly;
                            state.show_more_popover = false;
                        }
                        if ui.button("Focus Mode (F11)").clicked() {
                            action = ToolbarAction::ToggleFocusMode;
                            state.show_more_popover = false;
                        }
                        ui.separator();
                        if ui.button("Notebooks & Sections (Ctrl+B)").clicked() {
                            action = ToolbarAction::ToggleSidebar;
                            state.show_more_popover = false;
                        }
                        if ui.button("Page Snapshots").clicked() {
                            action = ToolbarAction::ToggleHistory;
                            state.show_more_popover = false;
                        }
                        if ui.button("Stroke Time-Lapse").clicked() {
                            action = ToolbarAction::ToggleTimeLapse;
                            state.show_more_popover = false;
                        }
                        if ui.button("MCP Tools Hub").clicked() {
                            action = ToolbarAction::ToggleMcp;
                            state.show_more_popover = false;
                        }
                        if ui.button("Keyboard Shortcuts (?)").clicked() {
                            action = ToolbarAction::ShowShortcuts;
                            state.show_more_popover = false;
                        }
                    });
            });
        overlay_rects.push(m_area.response.rect);
    }

    // Anchored Color Wheel Popover (stays open while dragging HSV picker/sliders!)
    if state.show_color_wheel && matches!(active_slot, 1 | 6) {
        let pop_w = 248.0_f32;
        let pop_x = clamp_safe(
            wheel_anchor_x - pop_w * 0.5,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let cw_area = egui::Area::new(egui::Id::new("goodnotes_color_wheel_popover"))
            .fixed_pos(Pos2::new(pop_x, sub_bar_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 24.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Color Wheel").strong().size(12.5));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("Done").clicked() {
                                    state.show_color_wheel = false;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        let mut srgba = Color32::from_rgba_unmultiplied(
                            style.color[0],
                            style.color[1],
                            style.color[2],
                            255,
                        );
                        if egui::color_picker::color_picker_color32(
                            ui,
                            &mut srgba,
                            egui::color_picker::Alpha::Opaque,
                        ) {
                            style.color = [srgba.r(), srgba.g(), srgba.b(), 255];
                        }
                        ui.add_space(4.0);
                        ui.label(RichText::new("Editorial Ink Presets").size(11.0).weak());
                        ui.horizontal_wrapped(|ui| {
                            let mut presets = INK_PALETTE;
                            draw_swatch_row(ui, &mut presets, &mut style.color, false);
                        });
                    });
            });
        overlay_rects.push(cw_area.response.rect);
    }

    // Anchored Pen Gestures & Width Popover
    if state.show_pen_settings && active_slot == 1 {
        let pop_w = 248.0_f32;
        let pop_x = clamp_safe(
            wheel_anchor_x + 28.0 - pop_w * 0.5,
            screen.left() + 12.0,
            screen.right() - pop_w - 12.0,
        );
        let ps_area = egui::Area::new(egui::Id::new("goodnotes_pen_settings_popover"))
            .fixed_pos(Pos2::new(pop_x, sub_bar_bottom + 6.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(cap_bg)
                    .stroke(Stroke::new(1.0_f32, cap_border))
                    .corner_radius(CornerRadius::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 22,
                        spread: 0,
                        color: Color32::from_black_alpha(95),
                    })
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 24.0);
                        ui.label(RichText::new("Pen Gestures & Size").strong().size(12.5));
                        ui.add_space(4.0);
                        ui.add(egui::Slider::new(&mut style.size, 1.0..=28.0).text("px"));
                        ui.separator();
                        let mut hold_snap = auto_snap_shapes;
                        if ui
                            .checkbox(&mut hold_snap, "Draw and Hold to Snap Shapes")
                            .on_hover_text("Pause briefly at the end of a stroke to snap into a straight line or shape")
                            .changed()
                        {
                            action = ToolbarAction::ToggleAutoSnap;
                        }
                        let mut scribble = scribble_to_erase;
                        if ui
                            .checkbox(&mut scribble, "Scribble to Erase")
                            .on_hover_text("Scratch back and forth over ink to erase it")
                            .changed()
                        {
                            action = ToolbarAction::ToggleScribbleErase;
                        }
                        let mut pen_only = palm_rejection;
                        if ui
                            .checkbox(&mut pen_only, "Tablet Mode (Stylus-Only Inking)")
                            .on_hover_text("Only your pen tablet writes ink; mouse clicks select & move images without leaving dots")
                            .changed()
                        {
                            action = ToolbarAction::TogglePalmRejection;
                        }
                    });
            });
        overlay_rects.push(ps_area.response.rect);
    }

    (action, overlay_rects)
}

/// Goodnotes-style floating Undo / Redo pill anchored neatly at the top-left of the canvas.
pub fn show_floating_undo_redo_pill(
    ctx: &egui::Context,
    canvas_rect: Rect,
    ui_theme: UiTheme,
    undo_count: usize,
    redo_count: usize,
) -> (Option<ToolbarAction>, Rect) {
    let can_undo = undo_count > 0;
    let can_redo = redo_count > 0;
    let undo_tip = if can_undo {
        format!("Undo (Ctrl+Z) — {undo_count} step{}", if undo_count == 1 { "" } else { "s" })
    } else {
        "Undo (Ctrl+Z)".to_string()
    };
    let redo_tip = if can_redo {
        format!("Redo (Ctrl+Y) — {redo_count} step{}", if redo_count == 1 { "" } else { "s" })
    } else {
        "Redo (Ctrl+Y)".to_string()
    };
    let mut act = None;
    let (cap_bg, cap_border) = capsule_colors(ui_theme);
    let area = egui::Area::new(egui::Id::new("goodnotes_undo_redo_pill"))
        .fixed_pos(Pos2::new(canvas_rect.left() + 14.0, canvas_rect.top() + 12.0))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(cap_bg)
                .stroke(Stroke::new(1.0_f32, cap_border))
                .corner_radius(CornerRadius::same(10))
                .shadow(egui::Shadow {
                    offset: [0, 3],
                    blur: 10,
                    spread: 0,
                    color: Color32::from_black_alpha(55),
                })
                .inner_margin(Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ur, uresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        paint_tool_icon(
                            ui,
                            Rect::from_center_size(ur.center(), Vec2::splat(17.0)),
                            ToolIcon::Undo,
                            if can_undo { 1.0 } else { 0.35 },
                        );
                        if uresp.on_hover_text(undo_tip).clicked() && can_undo {
                            act = Some(ToolbarAction::Undo);
                        }

                        let (rr, rresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        paint_tool_icon(
                            ui,
                            Rect::from_center_size(rr.center(), Vec2::splat(17.0)),
                            ToolIcon::Redo,
                            if can_redo { 1.0 } else { 0.35 },
                        );
                        if rresp.on_hover_text(redo_tip).clicked() && can_redo {
                            act = Some(ToolbarAction::Redo);
                        }
                    });
                });
        });

    (act, area.response.rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pen_slot_defaults_to_fountain() {
        let state = ToolbarUiState::default();
        assert_eq!(state.last_ink_pen, PenType::Fountain);
    }

    #[test]
    fn pen_slot_restores_last_ink_pen_after_eraser() {
        for pen in [
            PenType::Ballpoint,
            PenType::Fountain,
            PenType::Calligraphy,
            PenType::Brush,
            PenType::Highlighter,
        ] {
            let state = ToolbarUiState {
                last_ink_pen: pen,
                ..Default::default()
            };
            let chosen = pen_slot_choice(1, PenType::Fountain, PenType::Eraser, state.last_ink_pen);
            assert_eq!(chosen, pen);
        }
    }

    #[test]
    fn pen_slot_preserves_active_ink_pen() {
        let chosen = pen_slot_choice(
            1,
            PenType::Fountain,
            PenType::Highlighter,
            PenType::Ballpoint,
        );
        assert_eq!(chosen, PenType::Highlighter);
    }

    #[test]
    fn other_slots_use_their_clicked_pen() {
        assert_eq!(
            pen_slot_choice(2, PenType::Eraser, PenType::Highlighter, PenType::Brush),
            PenType::Eraser
        );
        assert_eq!(
            pen_slot_choice(6, PenType::Shape, PenType::Eraser, PenType::Brush),
            PenType::Shape
        );
    }
}
