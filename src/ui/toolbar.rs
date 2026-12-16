use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::model::{
    CustomElement, Notebook, Page, PaperPattern, PaperTheme, PenType, ShapeKind, StickerKind,
    StrokeStyle, ViewMode,
};
use crate::ui::theme::{to_color32, ACCENT, INK_PALETTE, WARN};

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
    ToggleAutoSnap,
    ToggleScribbleErase,
    ToggleReadOnly,
    ToggleRuler,
    ToggleZoomWindow,
    ToggleViewMode,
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

fn toggle_pill(ui: &mut egui::Ui, active: bool, label: &str, tooltip: &str) -> egui::Response {
    let text_col = if active {
        Color32::WHITE
    } else {
        ui.visuals().text_color()
    };
    let fill = if active {
        Color32::from_rgb(79, 70, 229)
    } else {
        ui.visuals().widgets.inactive.bg_fill
    };
    let btn = egui::Button::new(RichText::new(label).size(11.5).color(text_col)).fill(fill);
    ui.add(btn).on_hover_text(tooltip)
}

#[allow(clippy::too_many_arguments)]
pub fn show_studio_toolbar(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    open_tabs: &[String],
    active_nb_id: &str,
    page: &mut Page,
    style: &mut StrokeStyle,
    shape_kind: ShapeKind,
    laser_trail_mode: bool,
    quick_colors: &mut [[u8; 4]; 3],
    quick_sizes: &[f32; 3],
    custom_elements: &[CustomElement],
    can_undo: bool,
    can_redo: bool,
    auto_snap_shapes: bool,
    scribble_to_erase: bool,
    read_only_mode: bool,
    ruler_enabled: bool,
    zoom_window_open: bool,
    view_mode: ViewMode,
    show_sidebar: bool,
    show_pages: bool,
    show_layers: bool,
    show_ai: bool,
) -> ToolbarAction {
    let mut action = ToolbarAction::None;

    egui::TopBottomPanel::top("studio_toolbar")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(10, 6)),
        )
        .show(ctx, |ui| {
            // Row 0: Open Notebook Tabs (left) + Canvas & Smart Gesture Toggles (right)
            ui.horizontal(|ui| {
                ui.label(RichText::new("Tabs:").size(11.0).weak());
                for tab_id in open_tabs {
                    if let Some(nb) = notebooks.iter().find(|n| &n.id == tab_id) {
                        let is_active = tab_id == active_nb_id;
                        let fill = if is_active {
                            Color32::from_rgb(79, 70, 229)
                        } else {
                            ui.visuals().widgets.inactive.bg_fill
                        };
                        let text_col = if is_active {
                            Color32::WHITE
                        } else {
                            ui.visuals().text_color()
                        };
                        egui::Frame::new()
                            .fill(fill)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot, _) = ui.allocate_exact_size(
                                        Vec2::splat(8.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        dot.center(),
                                        3.5,
                                        to_color32(nb.color),
                                    );
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(&nb.title).size(11.5).color(text_col),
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
                        .button(match view_mode {
                            ViewMode::Classic => "Classic A4",
                            ViewMode::Infinite => "Infinite",
                        })
                        .on_hover_text("Switch between Paginated A4 and Infinite Pan/Zoom")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleViewMode;
                    }
                    if toggle_pill(
                        ui,
                        zoom_window_open,
                        "Zoom Box",
                        "Precision Zoom Writing Window (Ctrl+Shift+M)",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ToggleZoomWindow;
                    }
                    if toggle_pill(
                        ui,
                        ruler_enabled,
                        "Ruler",
                        "Concepts-style rotatable straightedge ruler",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ToggleRuler;
                    }
                    if toggle_pill(
                        ui,
                        scribble_to_erase,
                        "Scribble",
                        "Scratch back-and-forth over ink to erase strokes (GoodNotes 6)",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ToggleScribbleErase;
                    }
                    if toggle_pill(
                        ui,
                        auto_snap_shapes,
                        "Auto-Shape",
                        "Automatically snap drawn lines, circles, boxes & triangles",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ToggleAutoSnap;
                    }

                    let ro_btn = egui::Button::new(
                        RichText::new(if read_only_mode { "Read-Only" } else { "Edit" })
                            .size(11.5)
                            .color(if read_only_mode {
                                Color32::BLACK
                            } else {
                                ui.visuals().text_color()
                            }),
                    )
                    .fill(if read_only_mode {
                        WARN
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    });
                    if ui
                        .add(ro_btn)
                        .on_hover_text(
                            "Read-Only mode: scroll, pan, and flip Tape strips without accidental ink",
                        )
                        .clicked()
                    {
                        action = ToolbarAction::ToggleReadOnly;
                    }
                });
            });

            ui.add_space(4.0);

            // Row 1: Navigation, Page Title, Undo/Redo, Paper (left) + Studio Panels & Export (right)
            ui.horizontal(|ui| {
                if ui
                    .button("Library")
                    .on_hover_text("Back to Notebook Shelf")
                    .clicked()
                {
                    action = ToolbarAction::GoLibrary;
                }
                if toggle_pill(
                    ui,
                    show_sidebar,
                    "Notebooks",
                    "Toggle Notebooks & Sections (Ctrl+B)",
                )
                .clicked()
                {
                    action = ToolbarAction::ToggleSidebar;
                }
                if toggle_pill(
                    ui,
                    show_pages,
                    "Pages",
                    "Toggle Pages Thumbnail & Outline Drawer (Ctrl+P)",
                )
                .clicked()
                {
                    action = ToolbarAction::TogglePagesPanel;
                }

                ui.separator();

                let title_resp = ui.add(
                    egui::TextEdit::singleline(&mut page.title)
                        .desired_width(135.0)
                        .hint_text("Page title"),
                );
                if title_resp.changed() {
                    page.touch();
                }

                if ui
                    .button("+ Page")
                    .on_hover_text("New Page with Stationery (Ctrl+Shift+N)")
                    .clicked()
                {
                    action = ToolbarAction::OpenAddPageModal;
                }

                ui.separator();

                if ui
                    .add_enabled(can_undo, egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    action = ToolbarAction::Undo;
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Y")
                    .clicked()
                {
                    action = ToolbarAction::Redo;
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

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Focus")
                        .on_hover_text("Distraction-Free Mode (F11)")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleFocusMode;
                    }
                    if ui
                        .button("Ctrl+K")
                        .on_hover_text("Command Palette")
                        .clicked()
                    {
                        action = ToolbarAction::OpenCommandPalette;
                    }
                    if toggle_pill(
                        ui,
                        show_ai,
                        "AI Brain",
                        "Ollama Vision OCR & Second Brain",
                    )
                    .clicked()
                    {
                        action = ToolbarAction::ToggleAiSplit;
                    }
                    if ui
                        .button("MCP")
                        .on_hover_text("Model Context Protocol Hub")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleMcp;
                    }
                    ui.menu_button("Export", |ui| {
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
                        ui.separator();
                        if ui.button("Import PDF Pages...").clicked() {
                            action = ToolbarAction::ImportPdf;
                            ui.close_menu();
                        }
                    });
                    if ui
                        .button("Cards")
                        .on_hover_text("Spaced-Repetition Study Flashcards")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleFlashcards;
                    }
                    if ui
                        .button("History")
                        .on_hover_text("Page Version Snapshots")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleHistory;
                    }
                    if ui
                        .button("Replay")
                        .on_hover_text("Stroke Time-Lapse Replay")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleTimeLapse;
                    }
                    if toggle_pill(ui, show_layers, "Layers", "Toggle Canvas Layers").clicked() {
                        action = ToolbarAction::ToggleLayers;
                    }
                });
            });

            ui.add_space(4.0);

            // Row 2: Stylus Pens, Tape, Laser, Elements, Quick Sizes & Favorite Ink Slots
            ui.horizontal(|ui| {
                let tools = [
                    (PenType::Ballpoint, "Pen", "1"),
                    (PenType::Fountain, "Fountain", "2"),
                    (PenType::Calligraphy, "Callig.", "3"),
                    (PenType::Brush, "Brush", "4"),
                    (PenType::Highlighter, "Highlight", "5"),
                    (PenType::Eraser, "Eraser", "6"),
                    (PenType::Lasso, "Lasso", "7"),
                    (PenType::Shape, "Shape", "8"),
                    (PenType::Tape, "Tape", "T"),
                    (PenType::Laser, "Laser", "L"),
                    (PenType::Text, "Text", "9"),
                    (PenType::Code, "Code", "0"),
                    (PenType::Pan, "Pan", "Space"),
                ];
                for (pen, label, key) in tools {
                    let active = style.pen_type == pen;
                    if toggle_pill(ui, active, label, &format!("{} ({key})", pen.label())).clicked()
                    {
                        action = ToolbarAction::SelectTool(pen);
                    }
                }

                if style.pen_type == PenType::Shape {
                    egui::ComboBox::from_id_salt("toolbar_shape_kind")
                        .selected_text(shape_kind.label())
                        .width(82.0)
                        .show_ui(ui, |ui| {
                            for kind in ShapeKind::ALL {
                                if ui
                                    .selectable_label(shape_kind == kind, kind.label())
                                    .clicked()
                                {
                                    action = ToolbarAction::SelectShapeKind(kind);
                                }
                            }
                        });
                }

                if style.pen_type == PenType::Laser
                    && ui
                        .button(if laser_trail_mode { "Trail" } else { "Dot" })
                        .on_hover_text("Switch Laser Trail vs Dot mode")
                        .clicked()
                {
                    action = ToolbarAction::ToggleLaserTrail;
                }

                if style.pen_type == PenType::Tape || !page.tape_strips.is_empty() {
                    if ui
                        .small_button("Hide")
                        .on_hover_text("Cover all study tape strips")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleTapeAll(false);
                    }
                    if ui
                        .small_button("Reveal")
                        .on_hover_text("Reveal all study tape strips")
                        .clicked()
                    {
                        action = ToolbarAction::ToggleTapeAll(true);
                    }
                }

                ui.menu_button("Elements", |ui| {
                    ui.label(RichText::new("Stickers & Sticky Notes").strong().size(12.0));
                    for kind in StickerKind::ALL {
                        if ui.button(kind.label()).clicked() {
                            action = ToolbarAction::AddSticker(kind);
                            ui.close_menu();
                        }
                    }
                    if !custom_elements.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new("Saved Elements (Lasso -> Save)")
                                .strong()
                                .size(12.0),
                        );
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
                    }
                });

                if ui
                    .button("+ Img")
                    .on_hover_text("Insert PNG/JPEG/WebP image onto page")
                    .clicked()
                {
                    action = ToolbarAction::InsertImage;
                }

                ui.separator();

                for &sz in quick_sizes {
                    let selected = (style.size - sz).abs() < 0.3;
                    if ui
                        .selectable_label(selected, RichText::new(format!("{sz:.1}")).size(11.0))
                        .on_hover_text("Quick stroke size")
                        .clicked()
                    {
                        style.size = sz;
                    }
                }
                ui.spacing_mut().slider_width = 58.0;
                ui.add(egui::Slider::new(&mut style.size, 1.0..=28.0).show_value(false));

                ui.separator();

                for (slot_i, fav) in quick_colors.iter_mut().enumerate() {
                    let col = to_color32(*fav);
                    let selected = style.color == *fav;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::click());
                    ui.painter()
                        .rect_filled(rect.shrink(2.0), CornerRadius::same(4), col);
                    if selected {
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(5),
                            Stroke::new(2.0_f32, ACCENT),
                            egui::StrokeKind::Outside,
                        );
                    }
                    let resp = resp.on_hover_text(format!(
                        "Favorite Slot {} (Click: select, Right-click: save current color)",
                        slot_i + 1
                    ));
                    if resp.clicked() {
                        style.color = *fav;
                    }
                    if resp.secondary_clicked() {
                        *fav = style.color;
                    }
                }

                ui.menu_button("Colors", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for &c in &INK_PALETTE {
                            let col = to_color32(c);
                            let selected = style.color == c;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::splat(22.0), egui::Sense::click());
                            ui.painter().circle_filled(rect.center(), 9.0, col);
                            if selected {
                                ui.painter().circle_stroke(
                                    rect.center(),
                                    10.5,
                                    Stroke::new(2.0_f32, ACCENT),
                                );
                            }
                            if resp.clicked() {
                                style.color = c;
                                ui.close_menu();
                            }
                        }
                    });
                });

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
        });

    action
}
