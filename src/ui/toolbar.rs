use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::model::{
    CustomElement, Notebook, Page, PaperPattern, PaperTheme, PenType, ShapeKind, StickerKind,
    StrokeStyle, UiTheme, ViewMode,
};
use crate::ui::icons::{draw_tool_icon, ToolIcon};
use crate::ui::motion::Spring;
use crate::ui::theme::{
    accent_for, accent_soft_for, capsule_colors, to_color32, ACCENT, DANGER, INK_PALETTE,
};

pub struct ToolbarUiState {
    pub show_sub_toolbar: bool,
    pub show_color_wheel: bool,
    pub show_pen_settings: bool,
    pub pill_x_spring: Spring,
    pub last_tool_slot: usize,
    pub last_sub_width: f32,
}

impl Default for ToolbarUiState {
    fn default() -> Self {
        Self {
            show_sub_toolbar: true,
            show_color_wheel: false,
            show_pen_settings: false,
            pill_x_spring: Spring::snappy(1.0),
            last_tool_slot: 1,
            last_sub_width: 632.0,
        }
    }
}

impl ToolbarUiState {
    pub fn close_popover(&mut self) {
        self.show_color_wheel = false;
        self.show_pen_settings = false;
    }
}

pub enum ToolbarAction {
    None,
    GoLibrary,
    SwitchTab(String),
    CloseTab(String),
    ToggleSidebar,
    TogglePagesPanel,
    OpenAddPageModal,
    Undo,
    Redo,
    SelectTool(PenType),
    SelectShapeKind(ShapeKind),
    ToggleLaserTrail,
    ToggleTapeAll(bool),
    AddSticker(StickerKind),
    StampCustomElement(String),
    DeleteCustomElement(String),
    InsertImage,
    ImportPdf,
    ClearPage,
    ToggleAutoSnap,
    ToggleScribbleErase,
    ToggleStrokeEraser,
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
    ExportSvg,
    ExportPng,
    ExportMarkdown,
    ToggleMcp,
    ToggleAiSplit,
    OpenCommandPalette,
    ToggleFocusMode,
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
    let fg = if active {
        accent_for(ui_theme)
    } else {
        ui.visuals().text_color()
    };
    if active {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(7), accent_soft_for(ui_theme));
    } else if resp.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(7),
            Color32::from_rgba_unmultiplied(150, 145, 135, 34),
        );
    }
    draw_tool_icon(ui.painter(), rect.center(), icon, fg);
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
            ui.painter().circle_stroke(
                dot_r.center(),
                9.5,
                Stroke::new(2.0_f32, ACCENT),
            );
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

/// Clutter-free Goodnotes-style editor header + horizontal contextual sub-toolbars + Color Wheel.
/// Returns `(ToolbarAction, overlay_rects)` where `overlay_rects` covers every floating pill/popover
/// so canvas pointer events never steal drags inside HSV color wheels or sliders.
#[allow(clippy::too_many_arguments)]
pub fn show_editor_header(
    ctx: &egui::Context,
    ui_theme: UiTheme,
    notebooks: &[Notebook],
    open_tabs: &[String],
    active_nb_id: &str,
    page: &mut Page,
    style: &mut StrokeStyle,
    shape_kind: ShapeKind,
    laser_trail_mode: bool,
    auto_snap_shapes: bool,
    scribble_to_erase: bool,
    stroke_eraser_mode: bool,
    read_only_mode: bool,
    ruler_enabled: bool,
    zoom_window_open: bool,
    view_mode: ViewMode,
    show_pages: bool,
    show_ai: bool,
    quick_colors: &mut [[u8; 4]; 3],
    quick_sizes: &[f32; 3],
    custom_elements: &[CustomElement],
    state: &mut ToolbarUiState,
) -> (ToolbarAction, Vec<Rect>) {
    let mut action = ToolbarAction::None;
    let mut overlay_rects: Vec<Rect> = Vec::new();

    // Map active PenType cleanly to the 9-button primary center strip
    let active_slot = match style.pen_type {
        PenType::Lasso => 0,
        PenType::Ballpoint
        | PenType::Fountain
        | PenType::Calligraphy
        | PenType::Brush
        | PenType::Highlighter => 1,
        PenType::Eraser => 2,
        PenType::Text | PenType::Code => 3,
        PenType::Shape => 5,
        PenType::Tape => 6,
        PenType::Laser => 7,
        PenType::Pan => 8,
    };
    if active_slot != state.last_tool_slot {
        state.last_tool_slot = active_slot;
        state.pill_x_spring.set_target(active_slot as f32);
        state.close_popover();
        if matches!(active_slot, 1 | 2 | 5) {
            state.show_sub_toolbar = true;
        }
    }

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    if state.pill_x_spring.step(dt) {
        ctx.request_repaint();
    }

    let mut strip_center_x = ctx.screen_rect().center().x;

    let panel_resp = egui::TopBottomPanel::top("calm_top_header")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(12, 4)),
        )
        .show(ctx, |ui| {
            // Row 1: Compact browser-style Home + Notebook Tabs + New Page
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

                for tab_id in open_tabs.iter().take(5) {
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
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(tab_label).size(12.0).color(text_col),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        action = ToolbarAction::SwitchTab(nb.id.clone());
                                    }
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
                    if ui
                        .add(egui::Button::new(RichText::new("+").size(14.5)).frame(false))
                        .on_hover_text("Add New Page (Ctrl+Shift+N)")
                        .clicked()
                    {
                        action = ToolbarAction::OpenAddPageModal;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut page.title)
                            .frame(false)
                            .desired_width(140.0)
                            .hint_text("Untitled Page"),
                    );
                });
            });

            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);

            // Row 2: Clutter-free icon strip matching Goodnotes 6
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
                    "Local AI Assistant (Ollama / OpenAI)",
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

                // Center primary tool icons
                let slot_w = 34.0_f32;
                let slot_gap = 3.0_f32;
                let tool_count = 9usize;
                let tools_w = tool_count as f32 * slot_w + (tool_count - 1) as f32 * slot_gap;
                let right_reserve = 112.0_f32;
                let pad_left = ((ui.available_width() - tools_w - right_reserve) * 0.5).max(8.0);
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

                let pen_icon = if style.pen_type == PenType::Highlighter {
                    ToolIcon::Highlighter
                } else {
                    ToolIcon::Pen
                };
                let center_tools: [(usize, ToolIcon, &str, Option<PenType>); 9] = [
                    (0, ToolIcon::Lasso, "Lasso Select (7) — circle handwriting, text & images to move, resize or delete", Some(PenType::Lasso)),
                    (1, pen_icon, "Pen & Highlighter (1-5) — click again to show/hide pen bar", Some(PenType::Fountain)),
                    (2, ToolIcon::Eraser, "Eraser (6)", Some(PenType::Eraser)),
                    (3, ToolIcon::Text, "Text Box — click anywhere on page to type", Some(PenType::Text)),
                    (4, ToolIcon::Image, "Insert Image from File", None),
                    (5, ToolIcon::Shapes, "Shapes (8) — Line, Arrow, Rectangle, Circle, Triangle", Some(PenType::Shape)),
                    (6, ToolIcon::Tape, "Study Tape (T) — hide & reveal notes", Some(PenType::Tape)),
                    (7, ToolIcon::Laser, "Laser Pointer (L)", Some(PenType::Laser)),
                    (8, ToolIcon::Hand, "Hand Pan Tool", Some(PenType::Pan)),
                ];

                for (slot_idx, icon, tip, maybe_pen) in center_tools {
                    let r = Rect::from_min_size(
                        Pos2::new(
                            strip_rect.left() + slot_idx as f32 * (slot_w + slot_gap),
                            strip_rect.top(),
                        ),
                        Vec2::new(slot_w, 30.0),
                    );
                    let resp = ui.interact(r, egui::Id::new(("gn_tool", slot_idx)), Sense::click());
                    let is_active = active_slot == slot_idx;
                    if resp.hovered() && !is_active {
                        ui.painter().rect_filled(
                            r,
                            CornerRadius::same(7),
                            Color32::from_rgba_unmultiplied(150, 145, 135, 32),
                        );
                    }
                    let fg = if is_active {
                        accent
                    } else {
                        ui.visuals().text_color()
                    };
                    draw_tool_icon(ui.painter(), r.center(), icon, fg);

                    if resp.on_hover_text(tip).clicked() {
                        match maybe_pen {
                            None => {
                                // Direct 1-click Image insertion
                                action = ToolbarAction::InsertImage;
                            }
                            Some(pen) => {
                                if is_active {
                                    state.show_sub_toolbar = !state.show_sub_toolbar;
                                    if !state.show_sub_toolbar {
                                        state.close_popover();
                                    }
                                } else {
                                    let chosen = if slot_idx == 1
                                        && (style.pen_type.is_ink_tool())
                                    {
                                        style.pen_type
                                    } else {
                                        pen
                                    };
                                    action = ToolbarAction::SelectTool(chosen);
                                    state.show_sub_toolbar = true;
                                }
                            }
                        }
                    }
                }

                // More canvas tools dropdown menu (Code Block, Stickers, Elements, Ruler, Zoom Box, Flashcards, Layers)
                ui.menu_button("Tools", |ui| {
                    if ui.button("Code Block (click canvas to place)").clicked() {
                        action = ToolbarAction::SelectTool(PenType::Code);
                        ui.close_menu();
                    }
                    ui.menu_button("Stickers & Callouts", |ui| {
                        for kind in StickerKind::ALL {
                            if ui.button(kind.label()).clicked() {
                                action = ToolbarAction::AddSticker(kind);
                                ui.close_menu();
                            }
                        }
                    });
                    if !custom_elements.is_empty() {
                        ui.menu_button("Saved Elements", |ui| {
                            for el in custom_elements {
                                ui.horizontal(|ui| {
                                    if ui.button(&el.name).clicked() {
                                        action = ToolbarAction::StampCustomElement(el.id.clone());
                                        ui.close_menu();
                                    }
                                    if ui.small_button("x").clicked() {
                                        action = ToolbarAction::DeleteCustomElement(el.id.clone());
                                    }
                                });
                            }
                        });
                    }
                    ui.separator();
                    if ui
                        .selectable_label(ruler_enabled, "Straightedge Ruler")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleRuler;
                        ui.close_menu();
                    }
                    if ui
                        .selectable_label(zoom_window_open, "Precision Zoom Box (Ctrl+Shift+M)")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleZoomWindow;
                        ui.close_menu();
                    }
                    if ui.button("Study Flashcards").clicked() {
                        action = ToolbarAction::ToggleFlashcards;
                        ui.close_menu();
                    }
                    if ui.button("Canvas Layers").clicked() {
                        action = ToolbarAction::ToggleLayers;
                        ui.close_menu();
                    }
                });

                // Right utilities: + Page, Export/Paper, Overflow (...)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("...", |ui| {
                        if ui
                            .button(match ui_theme {
                                UiTheme::Dark => "Paper Theme (Light)",
                                UiTheme::Light => "Ink Theme (Dark)",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleUiTheme;
                            ui.close_menu();
                        }
                        if ui
                            .button(match view_mode {
                                ViewMode::Classic => "Infinite Canvas Mode",
                                ViewMode::Infinite => "Classic Page Mode",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleViewMode;
                            ui.close_menu();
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
                            ui.close_menu();
                        }
                        if ui.button("Focus Mode (F11)").clicked() {
                            action = ToolbarAction::ToggleFocusMode;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Notebooks & Sections (Ctrl+B)").clicked() {
                            action = ToolbarAction::ToggleSidebar;
                            ui.close_menu();
                        }
                        if ui.button("Page Snapshots").clicked() {
                            action = ToolbarAction::ToggleHistory;
                            ui.close_menu();
                        }
                        if ui.button("Stroke Time-Lapse").clicked() {
                            action = ToolbarAction::ToggleTimeLapse;
                            ui.close_menu();
                        }
                        if ui.button("MCP Tools Hub").clicked() {
                            action = ToolbarAction::ToggleMcp;
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Export", |ui| {
                        if ui.button("Export Notebook as PDF (.pdf)").clicked() {
                            action = ToolbarAction::ExportPdf;
                            ui.close_menu();
                        }
                        if ui.button("Export Page as PNG (.png)").clicked() {
                            action = ToolbarAction::ExportPng;
                            ui.close_menu();
                        }
                        if ui.button("Export Page as SVG (.svg)").clicked() {
                            action = ToolbarAction::ExportSvg;
                            ui.close_menu();
                        }
                        if ui.button("Export Page as Markdown (.md)").clicked() {
                            action = ToolbarAction::ExportMarkdown;
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.menu_button("Paper Template & Theme", |ui| {
                            for pat in PaperPattern::ALL {
                                if ui.selectable_label(page.pattern == pat, pat.label()).clicked() {
                                    action = ToolbarAction::SetPattern(pat);
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            for th in PaperTheme::ALL {
                                if ui.selectable_label(page.theme == th, th.label()).clicked() {
                                    action = ToolbarAction::SetTheme(th);
                                    ui.close_menu();
                                }
                            }
                        });
                    });

                    if icon_btn(
                        ui,
                        ToolIcon::AddPage,
                        false,
                        ui_theme,
                        Vec2::new(28.0, 28.0),
                        "Add Page (Ctrl+Shift+N)",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::OpenAddPageModal;
                    }
                });
            });
        });

    // Contextual Floating Horizontal Sub-Toolbar Pill (Goodnotes 6 pattern, zero canvas clutter)
    let header_bottom = panel_resp.response.rect.bottom();
    let (cap_bg, cap_border) = capsule_colors(ui_theme);
    let screen = ctx.screen_rect();
    let show_bar = state.show_sub_toolbar && matches!(active_slot, 1 | 2 | 5 | 6 | 7);

    let mut wheel_anchor_x = strip_center_x;
    let mut sub_bar_bottom = header_bottom + 42.0;

    if show_bar {
        let min_left = if show_pages { 248.0 + 96.0 } else { 96.0 };
        let half_est = (state.last_sub_width * 0.5).clamp(120.0, 340.0);
        let clamped_center = strip_center_x
            .clamp(screen.left() + min_left + half_est, (screen.right() - half_est - 12.0).max(screen.left() + min_left + half_est));
        let sub_area = egui::Area::new(egui::Id::new("goodnotes_sub_toolbar_pill"))
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(Pos2::new(clamped_center, header_bottom + 6.0))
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
                                    // Pen styles + Highlighter
                                    for (pen, lbl) in [
                                        (PenType::Ballpoint, "Ball"),
                                        (PenType::Fountain, "Fountain"),
                                        (PenType::Calligraphy, "Callig"),
                                        (PenType::Brush, "Brush"),
                                        (PenType::Highlighter, "Mark"),
                                    ] {
                                        if ui
                                            .selectable_label(style.pen_type == pen, lbl)
                                            .clicked()
                                        {
                                            let saved_col = style.color;
                                            action = ToolbarAction::SelectTool(pen);
                                            style.color = saved_col;
                                        }
                                    }

                                    ui.separator();

                                    // 3 stroke thickness preview buttons
                                    for &sz in quick_sizes {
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
                                        if resp.on_hover_text(format!("Width {sz:.1}px")).clicked() {
                                            style.size = sz;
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
                                        state.show_color_wheel = !state.show_color_wheel;
                                        state.show_pen_settings = false;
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
                                        state.show_pen_settings = !state.show_pen_settings;
                                        state.show_color_wheel = false;
                                    }
                                }
                                2 => {
                                    // Eraser sub-toolbar: Standard (segment) vs Whole Stroke + 3 sizes + Clear Page
                                    if ui
                                        .selectable_label(!stroke_eraser_mode, "Standard")
                                        .on_hover_text("Erase only touched parts of strokes")
                                        .clicked()
                                        && stroke_eraser_mode
                                    {
                                        action = ToolbarAction::ToggleStrokeEraser;
                                    }
                                    if ui
                                        .selectable_label(stroke_eraser_mode, "Stroke")
                                        .on_hover_text("Erase entire stroke on touch")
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
                                5 => {
                                    // Shapes sub-toolbar
                                    for kind in ShapeKind::ALL {
                                        if ui
                                            .selectable_label(shape_kind == kind, kind.label())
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
                                        state.show_color_wheel = !state.show_color_wheel;
                                        state.show_pen_settings = false;
                                    }
                                }
                                6 => {
                                    ui.label(RichText::new("Study Tape:").size(11.5).weak());
                                    if ui.small_button("Hide All").clicked() {
                                        action = ToolbarAction::ToggleTapeAll(false);
                                    }
                                    if ui.small_button("Reveal All").clicked() {
                                        action = ToolbarAction::ToggleTapeAll(true);
                                    }
                                }
                                7 => {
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
        state.last_sub_width = sub_area.response.rect.width().max(120.0);
        overlay_rects.push(sub_area.response.rect);
        sub_bar_bottom = sub_area.response.rect.bottom();
    }

    // Anchored Color Wheel Popover (stays open while dragging HSV picker/sliders!)
    if state.show_color_wheel && matches!(active_slot, 1 | 5) {
        let pop_w = 248.0_f32;
        let pop_x =
            (wheel_anchor_x - pop_w * 0.5).clamp(screen.left() + 12.0, screen.right() - pop_w - 12.0);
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
        let pop_x =
            (wheel_anchor_x + 28.0 - pop_w * 0.5).clamp(screen.left() + 12.0, screen.right() - pop_w - 12.0);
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
    can_undo: bool,
    can_redo: bool,
) -> (Option<ToolbarAction>, Rect) {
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
                        let undo_col = if can_undo {
                            ui.visuals().text_color()
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        let (ur, uresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        draw_tool_icon(ui.painter(), ur.center(), ToolIcon::Undo, undo_col);
                        if uresp.on_hover_text("Undo (Ctrl+Z)").clicked() && can_undo {
                            act = Some(ToolbarAction::Undo);
                        }

                        let redo_col = if can_redo {
                            ui.visuals().text_color()
                        } else {
                            ui.visuals().weak_text_color()
                        };
                        let (rr, rresp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        draw_tool_icon(ui.painter(), rr.center(), ToolIcon::Redo, redo_col);
                        if rresp.on_hover_text("Redo (Ctrl+Y)").clicked() && can_redo {
                            act = Some(ToolbarAction::Redo);
                        }
                    });
                });
        });

    (act, area.response.rect)
}
