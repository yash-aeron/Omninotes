use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::model::{
    CustomElement, Notebook, Page, PaperPattern, PaperTheme, PenType, ShapeKind, StickerKind,
    StrokeStyle, UiTheme, ViewMode,
};
use crate::ui::icons::{draw_tool_icon, ToolIcon};
use crate::ui::motion::{ease_out_cubic, Spring};
use crate::ui::theme::{
    accent_for, accent_soft_for, capsule_colors, to_color32, ACCENT, DANGER, INK_PALETTE, WARN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsuleGroup {
    Pen,
    Highlight,
    Eraser,
    Lasso,
    Insert,
    Study,
    Hand,
}

impl CapsuleGroup {
    pub fn index(self) -> usize {
        match self {
            CapsuleGroup::Pen => 0,
            CapsuleGroup::Highlight => 1,
            CapsuleGroup::Eraser => 2,
            CapsuleGroup::Lasso => 3,
            CapsuleGroup::Insert => 4,
            CapsuleGroup::Study => 5,
            CapsuleGroup::Hand => 6,
        }
    }

    pub fn from_pen(pen: PenType) -> Self {
        match pen {
            PenType::Ballpoint | PenType::Fountain | PenType::Calligraphy | PenType::Brush => {
                CapsuleGroup::Pen
            }
            PenType::Highlighter => CapsuleGroup::Highlight,
            PenType::Eraser => CapsuleGroup::Eraser,
            PenType::Lasso => CapsuleGroup::Lasso,
            PenType::Shape | PenType::Text | PenType::Code => CapsuleGroup::Insert,
            PenType::Tape | PenType::Laser => CapsuleGroup::Study,
            PenType::Pan => CapsuleGroup::Hand,
        }
    }
}

pub struct ToolbarUiState {
    pub open_popover: Option<CapsuleGroup>,
    pub popover_spring: Spring,
    pub pill_x_spring: Spring,
    pub last_group: CapsuleGroup,
}

impl Default for ToolbarUiState {
    fn default() -> Self {
        Self {
            open_popover: None,
            popover_spring: Spring::snappy(0.0),
            pill_x_spring: Spring::snappy(0.0),
            last_group: CapsuleGroup::Pen,
        }
    }
}

impl ToolbarUiState {
    pub fn close_popover(&mut self) {
        self.open_popover = None;
        self.popover_spring.set_target(0.0);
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

fn header_pill(
    ui: &mut egui::Ui,
    active: bool,
    theme: UiTheme,
    label: &str,
    tooltip: &str,
) -> egui::Response {
    let text_col = if active {
        accent_for(theme)
    } else {
        ui.visuals().text_color()
    };
    let mut btn = egui::Button::new(RichText::new(label).size(12.5).color(text_col))
        .corner_radius(CornerRadius::same(6));
    if active {
        btn = btn.fill(accent_soft_for(theme));
    } else {
        btn = btn.frame(false);
    }
    ui.add(btn).on_hover_text(tooltip)
}

/// Calm, single-row 42px editorial studio header (Bear / Apple Notes restraint).
#[allow(clippy::too_many_arguments)]
pub fn show_top_header(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    open_tabs: &[String],
    active_nb_id: &str,
    page: &mut Page,
    can_undo: bool,
    can_redo: bool,
    read_only_mode: bool,
    view_mode: ViewMode,
    ui_theme: UiTheme,
    show_pages: bool,
    show_ai: bool,
) -> ToolbarAction {
    let mut action = ToolbarAction::None;

    egui::TopBottomPanel::top("calm_top_header")
        .exact_height(42.0)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(12, 6)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new("< Library").size(12.5)).frame(false))
                    .on_hover_text("Notebook Shelf")
                    .clicked()
                {
                    action = ToolbarAction::GoLibrary;
                }

                if header_pill(ui, show_pages, ui_theme, "Pages", "Toggle Pages Drawer (Ctrl+P)").clicked()
                {
                    action = ToolbarAction::TogglePagesPanel;
                }

                // Compact multi-tab notebook pills
                if open_tabs.len() > 1 {
                    ui.separator();
                    for tab_id in open_tabs.iter().take(4) {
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
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&nb.title).size(12.0).color(text_col),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SwitchTab(nb.id.clone());
                                        }
                                        if ui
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
                }

                ui.separator();

                let title_resp = ui.add(
                    egui::TextEdit::singleline(&mut page.title)
                        .frame(false)
                        .desired_width(160.0)
                        .hint_text("Untitled Note"),
                );
                if title_resp.changed() {
                    page.touch();
                }

                if ui
                    .add(egui::Button::new(RichText::new("+ Page").size(12.5)).frame(false))
                    .on_hover_text("Add Page with Template (Ctrl+Shift+N)")
                    .clicked()
                {
                    action = ToolbarAction::OpenAddPageModal;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Organized overflow Menu keeps secondary actions uncluttered
                    ui.menu_button("Menu", |ui| {
                        ui.label(RichText::new("Workspace & Panels").strong().size(11.5));
                        if ui.button("Notebooks & Sections (Ctrl+B)").clicked() {
                            action = ToolbarAction::ToggleSidebar;
                            ui.close_menu();
                        }
                        if ui.button("Study Flashcards Deck").clicked() {
                            action = ToolbarAction::ToggleFlashcards;
                            ui.close_menu();
                        }
                        if ui.button("Canvas Layers").clicked() {
                            action = ToolbarAction::ToggleLayers;
                            ui.close_menu();
                        }
                        if ui.button("Stroke Time-Lapse Replay").clicked() {
                            action = ToolbarAction::ToggleTimeLapse;
                            ui.close_menu();
                        }
                        if ui.button("Page Version Snapshots").clicked() {
                            action = ToolbarAction::ToggleHistory;
                            ui.close_menu();
                        }
                        if ui.button("MCP Hub (Tools & Servers)").clicked() {
                            action = ToolbarAction::ToggleMcp;
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.label(RichText::new("Canvas & View").strong().size(11.5));
                        if ui
                            .button(if read_only_mode {
                                "Switch to Edit Mode"
                            } else {
                                "Read-Only Annotation Lock"
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleReadOnly;
                            ui.close_menu();
                        }
                        if ui
                            .button(match view_mode {
                                ViewMode::Classic => "Switch to Infinite Canvas",
                                ViewMode::Infinite => "Switch to Classic A4",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleViewMode;
                            ui.close_menu();
                        }
                        if ui
                            .button(match ui_theme {
                                UiTheme::Dark => "Paper Theme (Warm Light)",
                                UiTheme::Light => "Ink Theme (Warm Dark)",
                            })
                            .clicked()
                        {
                            action = ToolbarAction::ToggleUiTheme;
                            ui.close_menu();
                        }
                        if ui.button("Focus Mode (F11)").clicked() {
                            action = ToolbarAction::ToggleFocusMode;
                            ui.close_menu();
                        }
                        if ui.button("Command Palette (Ctrl+K)").clicked() {
                            action = ToolbarAction::OpenCommandPalette;
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.label(RichText::new("PDF & Export").strong().size(11.5));
                        if ui.button("Import PDF Book...").clicked() {
                            action = ToolbarAction::ImportPdf;
                            ui.close_menu();
                        }
                        if ui.button("Export Notebook PDF (.pdf)").clicked() {
                            action = ToolbarAction::ExportPdf;
                            ui.close_menu();
                        }
                        if ui.button("Export Page SVG (.svg)").clicked() {
                            action = ToolbarAction::ExportSvg;
                            ui.close_menu();
                        }
                        if ui.button("Export Page PNG (.png)").clicked() {
                            action = ToolbarAction::ExportPng;
                            ui.close_menu();
                        }
                        if ui.button("Export Page Markdown (.md)").clicked() {
                            action = ToolbarAction::ExportMarkdown;
                            ui.close_menu();
                        }
                    });

                    // Quiet editorial Assistant toggle with subtle terracotta ink accent
                    let ai_fill = if show_ai {
                        accent_soft_for(ui_theme)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let ai_fg = if show_ai {
                        accent_for(ui_theme)
                    } else {
                        ui.visuals().text_color()
                    };
                    let (ai_rect, ai_resp) =
                        ui.allocate_exact_size(Vec2::new(88.0, 26.0), Sense::click());
                    if show_ai || ai_resp.hovered() {
                        ui.painter().rect_filled(
                            ai_rect,
                            CornerRadius::same(6),
                            if show_ai {
                                ai_fill
                            } else {
                                ui.visuals().widgets.hovered.bg_fill
                            },
                        );
                    }
                    draw_tool_icon(
                        ui.painter(),
                        Pos2::new(ai_rect.left() + 14.0, ai_rect.center().y),
                        ToolIcon::Sparkles,
                        if show_ai { accent_for(ui_theme) } else { ai_fg },
                    );
                    ui.painter().text(
                        Pos2::new(ai_rect.left() + 26.0, ai_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        "Assistant",
                        egui::FontId::proportional(12.5),
                        ai_fg,
                    );
                    if ai_resp
                        .on_hover_text("Local Ollama / OpenAI-Compatible Assistant")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleAiSplit;
                    }

                    ui.menu_button("Paper", |ui| {
                        ui.label(RichText::new("Stationery Template").strong().size(12.0));
                        for pat in PaperPattern::ALL {
                            if ui.selectable_label(page.pattern == pat, pat.label()).clicked() {
                                action = ToolbarAction::SetPattern(pat);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        ui.label(RichText::new("Paper Theme").strong().size(12.0));
                        for th in PaperTheme::ALL {
                            if ui.selectable_label(page.theme == th, th.label()).clicked() {
                                action = ToolbarAction::SetTheme(th);
                                ui.close_menu();
                            }
                        }
                    });

                    ui.separator();

                    if ui
                        .add_enabled(can_redo, egui::Button::new("Redo").frame(false))
                        .on_hover_text("Ctrl+Y")
                        .clicked()
                    {
                        action = ToolbarAction::Redo;
                    }
                    if ui
                        .add_enabled(can_undo, egui::Button::new("Undo").frame(false))
                        .on_hover_text("Ctrl+Z")
                        .clicked()
                    {
                        action = ToolbarAction::Undo;
                    }

                    if read_only_mode {
                        let badge = egui::Button::new(
                            RichText::new("Read-Only").size(11.5).color(Color32::BLACK),
                        )
                        .fill(WARN);
                        if ui.add(badge).clicked() {
                            action = ToolbarAction::ToggleReadOnly;
                        }
                    }
                });
            });
        });

    action
}

/// Floating Apple-Freeform / Figma-style bottom tool capsule with spring-animated pill & popovers.
#[allow(clippy::too_many_arguments)]
pub fn show_floating_tool_capsule(
    ctx: &egui::Context,
    ui_theme: UiTheme,
    canvas_rect: Rect,
    zoom_window_open: bool,
    page: &Page,
    style: &mut StrokeStyle,
    shape_kind: ShapeKind,
    laser_trail_mode: bool,
    auto_snap_shapes: bool,
    scribble_to_erase: bool,
    read_only_mode: bool,
    ruler_enabled: bool,
    quick_colors: &mut [[u8; 4]; 3],
    quick_sizes: &[f32; 3],
    custom_elements: &[CustomElement],
    state: &mut ToolbarUiState,
) -> (ToolbarAction, bool) {
    let mut action = ToolbarAction::None;

    let active_group = CapsuleGroup::from_pen(style.pen_type);
    if active_group != state.last_group {
        state.last_group = active_group;
        state.pill_x_spring.set_target(active_group.index() as f32);
    }

    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
    let mut animating = state.pill_x_spring.step(dt);
    animating |= state.popover_spring.step(dt);
    if animating {
        ctx.request_repaint();
    }

    let (cap_bg, cap_border) = capsule_colors(ui_theme);
    let bottom_lift = if zoom_window_open { 226.0 } else { 18.0 };

    let slot_w = 50.0_f32;
    let slot_gap = 4.0_f32;
    let tools = [
        (CapsuleGroup::Pen, ToolIcon::Pen, "Pen", PenType::Fountain),
        (CapsuleGroup::Highlight, ToolIcon::Highlighter, "Mark", PenType::Highlighter),
        (CapsuleGroup::Eraser, ToolIcon::Eraser, "Erase", PenType::Eraser),
        (CapsuleGroup::Lasso, ToolIcon::Lasso, "Lasso", PenType::Lasso),
        (CapsuleGroup::Insert, ToolIcon::Insert, "Insert", PenType::Shape),
        (CapsuleGroup::Study, ToolIcon::Study, "Study", PenType::Tape),
        (CapsuleGroup::Hand, ToolIcon::Hand, "Hand", PenType::Pan),
    ];

    let capsule_center_x = canvas_rect.center().x;
    let capsule_y = (canvas_rect.bottom() - bottom_lift - 54.0).max(canvas_rect.top() + 12.0);
    let capsule_w = 500.0_f32;
    let capsule_pos = Pos2::new(capsule_center_x - capsule_w * 0.5, capsule_y);

    let mut pointer_over_capsule = false;

    let cap_area = egui::Area::new(egui::Id::new("floating_tool_capsule"))
        .fixed_pos(capsule_pos)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(cap_bg)
                .stroke(Stroke::new(1.0_f32, cap_border))
                .corner_radius(CornerRadius::same(16))
                .shadow(egui::Shadow {
                    offset: [0, 4],
                    blur: 14,
                    spread: 0,
                    color: Color32::from_black_alpha(38),
                })
                .inner_margin(Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let tools_total_w = tools.len() as f32 * slot_w
                            + (tools.len() - 1) as f32 * slot_gap;
                        let (strip_rect, _) = ui.allocate_exact_size(
                            Vec2::new(tools_total_w, 40.0),
                            Sense::hover(),
                        );

                        // Tactile terracotta-tinted sliding pill + thin archival ink underline
                        let accent = accent_for(ui_theme);
                        let pill_x = strip_rect.left()
                            + state.pill_x_spring.value * (slot_w + slot_gap);
                        let pill_rect = Rect::from_min_size(
                            Pos2::new(pill_x, strip_rect.top()),
                            Vec2::new(slot_w, 40.0),
                        );
                        ui.painter().rect_filled(
                            pill_rect,
                            CornerRadius::same(10),
                            accent_soft_for(ui_theme),
                        );
                        ui.painter().line_segment(
                            [
                                Pos2::new(pill_rect.left() + 12.0, pill_rect.bottom() - 2.0),
                                Pos2::new(pill_rect.right() - 12.0, pill_rect.bottom() - 2.0),
                            ],
                            Stroke::new(2.0_f32, accent),
                        );

                        for (idx, (group, icon, label, default_pen)) in tools.iter().enumerate() {
                            let r = Rect::from_min_size(
                                Pos2::new(
                                    strip_rect.left() + idx as f32 * (slot_w + slot_gap),
                                    strip_rect.top(),
                                ),
                                Vec2::new(slot_w, 40.0),
                            );
                            let resp = ui.interact(
                                r,
                                egui::Id::new(("cap_tool", idx)),
                                Sense::click(),
                            );
                            let is_active = active_group == *group;
                            if resp.hovered() && !is_active {
                                ui.painter().rect_filled(
                                    r,
                                    CornerRadius::same(10),
                                    Color32::from_rgba_unmultiplied(150, 145, 135, 32),
                                );
                            }
                            let fg = if is_active {
                                accent
                            } else {
                                ui.visuals().text_color()
                            };
                            draw_tool_icon(
                                ui.painter(),
                                Pos2::new(r.center().x, r.top() + 14.0),
                                *icon,
                                fg,
                            );
                            ui.painter().text(
                                Pos2::new(r.center().x, r.bottom() - 8.0),
                                egui::Align2::CENTER_CENTER,
                                *label,
                                egui::FontId::proportional(9.5),
                                fg,
                            );

                            if resp.clicked() {
                                if is_active || matches!(group, CapsuleGroup::Insert | CapsuleGroup::Study) {
                                    if state.open_popover == Some(*group) {
                                        state.close_popover();
                                    } else {
                                        state.open_popover = Some(*group);
                                        state.popover_spring.set_target(1.0);
                                    }
                                } else {
                                    state.close_popover();
                                }
                                if !is_active {
                                    let target_pen = match group {
                                        CapsuleGroup::Pen => {
                                            if matches!(
                                                style.pen_type,
                                                PenType::Ballpoint
                                                    | PenType::Fountain
                                                    | PenType::Calligraphy
                                                    | PenType::Brush
                                            ) {
                                                style.pen_type
                                            } else {
                                                *default_pen
                                            }
                                        }
                                        _ => *default_pen,
                                    };
                                    action = ToolbarAction::SelectTool(target_pen);
                                }
                            }
                        }

                        ui.separator();

                        // 3 Favorite Quick Ink Dots + Current Size Preview
                        for (slot_i, fav) in quick_colors.iter_mut().enumerate() {
                            let col = to_color32(*fav);
                            let selected = style.color == *fav;
                            let (dot_r, resp) =
                                ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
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
                            let resp = resp.on_hover_text(format!(
                                "Ink Slot {} (Left-click: use, Right-click: save current color)",
                                slot_i + 1
                            ));
                            if resp.clicked() {
                                style.color = *fav;
                            }
                            if resp.secondary_clicked() {
                                *fav = style.color;
                            }
                        }

                        // Live width indicator dot (click to open Pen popover)
                        let (sz_r, sz_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        let preview_rad = (style.size * 0.45).clamp(2.5, 9.5);
                        ui.painter().circle_filled(
                            sz_r.center(),
                            preview_rad,
                            to_color32(style.color),
                        );
                        ui.painter().circle_stroke(
                            sz_r.center(),
                            preview_rad,
                            Stroke::new(0.8_f32, Color32::from_gray(145)),
                        );
                        if sz_resp
                            .on_hover_text("Click to adjust stroke width & color")
                            .clicked()
                        {
                            if state.open_popover == Some(CapsuleGroup::Pen) {
                                state.close_popover();
                            } else {
                                state.open_popover = Some(CapsuleGroup::Pen);
                                state.popover_spring.set_target(1.0);
                            }
                        }
                    });
                });
        });

    if cap_area.response.hovered() {
        pointer_over_capsule = true;
    }

    // Animated Contextual Popover right above the Floating Capsule
    if let Some(group) = state.open_popover {
        let t = ease_out_cubic(state.popover_spring.value.clamp(0.0, 1.0));
        if t > 0.02 {
            let slide_y = (1.0 - t) * 14.0;
            let pop_w = 376.0_f32;
            let pop_anchor = Pos2::new(
                (capsule_center_x - pop_w * 0.5).clamp(canvas_rect.left() + 12.0, canvas_rect.right() - pop_w - 12.0),
                capsule_y - 10.0 + slide_y,
            );
            let pop_area = egui::Area::new(egui::Id::new("capsule_contextual_popover"))
                .pivot(egui::Align2::LEFT_BOTTOM)
                .fixed_pos(pop_anchor)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(cap_bg)
                        .stroke(Stroke::new(1.0_f32, cap_border))
                        .corner_radius(CornerRadius::same(14))
                        .shadow(egui::Shadow {
                            offset: [0, 8],
                            blur: 22,
                            spread: 0,
                            color: Color32::from_black_alpha(85),
                        })
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            ui.set_width(pop_w - 24.0);
                            match group {
                                CapsuleGroup::Pen | CapsuleGroup::Highlight => {
                                    if group == CapsuleGroup::Pen {
                                        ui.label(RichText::new("Pen Style").strong().size(12.0));
                                        ui.horizontal_wrapped(|ui| {
                                            for (pen, lbl) in [
                                                (PenType::Ballpoint, "Ballpoint"),
                                                (PenType::Fountain, "Fountain"),
                                                (PenType::Calligraphy, "Calligraphy"),
                                                (PenType::Brush, "Brush"),
                                            ] {
                                                if ui
                                                    .selectable_label(style.pen_type == pen, lbl)
                                                    .clicked()
                                                {
                                                    action = ToolbarAction::SelectTool(pen);
                                                }
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            if ui
                                                .selectable_label(auto_snap_shapes, "Auto-Shape")
                                                .clicked()
                                            {
                                                action = ToolbarAction::ToggleAutoSnap;
                                            }
                                            if ui
                                                .selectable_label(scribble_to_erase, "Scribble-Erase")
                                                .clicked()
                                            {
                                                action = ToolbarAction::ToggleScribbleErase;
                                            }
                                        });
                                        ui.separator();
                                    } else {
                                        ui.label(
                                            RichText::new("Highlighter Settings").strong().size(12.0),
                                        );
                                    }

                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("Size").size(11.5).weak());
                                        for &sz in quick_sizes {
                                            if ui
                                                .selectable_label(
                                                    (style.size - sz).abs() < 0.3,
                                                    format!("{sz:.1}"),
                                                )
                                                .clicked()
                                            {
                                                style.size = sz;
                                            }
                                        }
                                        ui.spacing_mut().slider_width = 90.0;
                                        ui.add(egui::Slider::new(&mut style.size, 1.0..=28.0));
                                    });

                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for &c in &INK_PALETTE {
                                            let col = to_color32(c);
                                            let sel = style.color == c;
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::splat(22.0),
                                                Sense::click(),
                                            );
                                            ui.painter().circle_filled(rect.center(), 8.5, col);
                                            ui.painter().circle_stroke(
                                                rect.center(),
                                                8.5,
                                                Stroke::new(0.8_f32, Color32::from_gray(145)),
                                            );
                                            if sel {
                                                ui.painter().circle_stroke(
                                                    rect.center(),
                                                    10.0,
                                                    Stroke::new(2.0_f32, ACCENT),
                                                );
                                            }
                                            if resp.clicked() {
                                                style.color = c;
                                            }
                                        }
                                        let mut srgba = Color32::from_rgba_unmultiplied(
                                            style.color[0],
                                            style.color[1],
                                            style.color[2],
                                            255,
                                        );
                                        if ui.color_edit_button_srgba(&mut srgba).changed() {
                                            style.color = [srgba.r(), srgba.g(), srgba.b(), 255];
                                        }
                                    });
                                }
                                CapsuleGroup::Eraser => {
                                    ui.label(RichText::new("Precision Eraser").strong().size(12.0));
                                    ui.add(
                                        egui::Slider::new(&mut style.size, 6.0..=36.0)
                                            .text("Radius"),
                                    );
                                    ui.add_space(4.0);
                                    if ui
                                        .button(RichText::new("Clear Entire Page").color(DANGER))
                                        .clicked()
                                    {
                                        action = ToolbarAction::ClearPage;
                                        state.close_popover();
                                    }
                                }
                                CapsuleGroup::Insert => {
                                    ui.label(RichText::new("Insert on Canvas").strong().size(12.0));
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .selectable_label(
                                                style.pen_type == PenType::Shape,
                                                "Shape Tool",
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SelectTool(PenType::Shape);
                                        }
                                        if ui
                                            .selectable_label(
                                                style.pen_type == PenType::Text,
                                                "Text Box",
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SelectTool(PenType::Text);
                                            state.close_popover();
                                        }
                                        if ui
                                            .selectable_label(
                                                style.pen_type == PenType::Code,
                                                "Code Block",
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SelectTool(PenType::Code);
                                            state.close_popover();
                                        }
                                        if ui.button("+ Image").clicked() {
                                            action = ToolbarAction::InsertImage;
                                            state.close_popover();
                                        }
                                    });
                                    if style.pen_type == PenType::Shape {
                                        ui.horizontal_wrapped(|ui| {
                                            for kind in ShapeKind::ALL {
                                                if ui
                                                    .selectable_label(
                                                        shape_kind == kind,
                                                        kind.label(),
                                                    )
                                                    .clicked()
                                                {
                                                    action = ToolbarAction::SelectShapeKind(kind);
                                                }
                                            }
                                        });
                                    }
                                    ui.separator();
                                    ui.label(
                                        RichText::new("Stickers & Elements").strong().size(11.5),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        for kind in StickerKind::ALL {
                                            if ui.small_button(kind.label()).clicked() {
                                                action = ToolbarAction::AddSticker(kind);
                                                state.close_popover();
                                            }
                                        }
                                    });
                                    if !custom_elements.is_empty() {
                                        ui.separator();
                                        ui.horizontal_wrapped(|ui| {
                                            for el in custom_elements {
                                                if ui.small_button(&el.name).clicked() {
                                                    action = ToolbarAction::StampCustomElement(
                                                        el.id.clone(),
                                                    );
                                                    state.close_popover();
                                                }
                                                if ui.small_button("x").clicked() {
                                                    action = ToolbarAction::DeleteCustomElement(
                                                        el.id.clone(),
                                                    );
                                                }
                                            }
                                        });
                                    }
                                }
                                CapsuleGroup::Study => {
                                    ui.label(
                                        RichText::new("Study & Presentation Tools")
                                            .strong()
                                            .size(12.0),
                                    );
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .selectable_label(
                                                style.pen_type == PenType::Tape,
                                                "Study Tape (T)",
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SelectTool(PenType::Tape);
                                        }
                                        if ui
                                            .selectable_label(
                                                style.pen_type == PenType::Laser,
                                                "Laser Pointer (L)",
                                            )
                                            .clicked()
                                        {
                                            action = ToolbarAction::SelectTool(PenType::Laser);
                                        }
                                        if ui
                                            .selectable_label(ruler_enabled, "Ruler")
                                            .clicked()
                                        {
                                            action = ToolbarAction::ToggleRuler;
                                        }
                                        if ui
                                            .selectable_label(zoom_window_open, "Zoom Box")
                                            .clicked()
                                        {
                                            action = ToolbarAction::ToggleZoomWindow;
                                            state.close_popover();
                                        }
                                        if ui.button("Flashcards").clicked() {
                                            action = ToolbarAction::ToggleFlashcards;
                                            state.close_popover();
                                        }
                                    });
                                    if style.pen_type == PenType::Laser {
                                        ui.horizontal(|ui| {
                                            if ui
                                                .button(if laser_trail_mode {
                                                    "Laser Mode: Trail"
                                                } else {
                                                    "Laser Mode: Dot"
                                                })
                                                .clicked()
                                            {
                                                action = ToolbarAction::ToggleLaserTrail;
                                            }
                                        });
                                    }
                                    if !page.tape_strips.is_empty()
                                        || style.pen_type == PenType::Tape
                                    {
                                        ui.horizontal(|ui| {
                                            if ui.small_button("Hide All Tape").clicked() {
                                                action = ToolbarAction::ToggleTapeAll(false);
                                            }
                                            if ui.small_button("Reveal All Tape").clicked() {
                                                action = ToolbarAction::ToggleTapeAll(true);
                                            }
                                        });
                                    }
                                }
                                CapsuleGroup::Hand | CapsuleGroup::Lasso => {
                                    ui.label(RichText::new("Navigation").strong().size(12.0));
                                    if ui
                                        .selectable_label(read_only_mode, "Read-Only Mode")
                                        .clicked()
                                    {
                                        action = ToolbarAction::ToggleReadOnly;
                                    }
                                }
                            }
                        });
                });
            if pop_area.response.hovered() {
                pointer_over_capsule = true;
            }
        }
    }

    (action, pointer_over_capsule)
}
