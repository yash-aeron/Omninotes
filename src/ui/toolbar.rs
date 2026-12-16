use eframe::egui::{self, Color32, Margin, RichText, Stroke, Vec2};

use crate::model::{
    Page, PaperPattern, PaperTheme, PenType, ShapeKind, StrokeStyle, ViewMode,
};
use crate::ui::theme::{to_color32, ACCENT, INK_PALETTE};

pub enum ToolbarAction {
    None,
    GoLibrary,
    ToggleSidebar,
    TogglePagesPanel,
    OpenAddPageModal,
    Undo,
    Redo,
    SelectTool(PenType),
    SelectShapeKind(ShapeKind),
    InsertImage,
    ImportPdf,
    ToggleAutoSnap,
    ToggleViewMode,
    SetPattern(PaperPattern),
    SetTheme(PaperTheme),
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

#[allow(clippy::too_many_arguments)]
pub fn show_studio_toolbar(
    ctx: &egui::Context,
    page: &mut Page,
    style: &mut StrokeStyle,
    shape_kind: ShapeKind,
    can_undo: bool,
    can_redo: bool,
    auto_snap_shapes: bool,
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
                .inner_margin(Margin::symmetric(12, 8)),
        )
        .show(ctx, |ui| {
            // Row 1: Navigation, Page Title, Undo/Redo, View, Export, AI & Hub
            ui.horizontal_wrapped(|ui| {
                if ui.button("Library").on_hover_text("Back to Notebook Shelf").clicked() {
                    action = ToolbarAction::GoLibrary;
                }
                if ui
                    .selectable_label(show_sidebar, "Notebooks")
                    .on_hover_text("Toggle Notebooks & Sections (Ctrl+B)")
                    .clicked()
                {
                    action = ToolbarAction::ToggleSidebar;
                }
                if ui
                    .selectable_label(show_pages, "Pages")
                    .on_hover_text("Toggle Pages Thumbnail Drawer (Ctrl+P)")
                    .clicked()
                {
                    action = ToolbarAction::TogglePagesPanel;
                }

                ui.separator();

                let title_resp = ui.add(
                    egui::TextEdit::singleline(&mut page.title)
                        .desired_width(170.0)
                        .hint_text("Page title"),
                );
                if title_resp.changed() {
                    page.touch();
                }

                if ui.button("+ Page").on_hover_text("New Page with Stationery (Ctrl+Shift+N)").clicked() {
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

                ui.separator();

                if ui
                    .selectable_label(auto_snap_shapes, "Auto-Shape")
                    .on_hover_text("Automatically snap drawn lines, circles, boxes & triangles")
                    .clicked()
                {
                    action = ToolbarAction::ToggleAutoSnap;
                }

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
                    if ui.button("Focus").on_hover_text("Distraction-Free Mode (F11)").clicked() {
                        action = ToolbarAction::ToggleFocusMode;
                    }
                    if ui.button("Ctrl+K").on_hover_text("Command Palette").clicked() {
                        action = ToolbarAction::OpenCommandPalette;
                    }
                    let ai_btn = egui::Button::new(
                        RichText::new("AI Brain").color(if show_ai { Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if show_ai { ACCENT } else { ui.visuals().widgets.inactive.bg_fill });
                    if ui.add(ai_btn).on_hover_text("Ollama Vision OCR & Second Brain").clicked() {
                        action = ToolbarAction::ToggleAiSplit;
                    }
                    if ui.button("MCP").on_hover_text("Model Context Protocol Hub").clicked() {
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
                    if ui.button("History").on_hover_text("Page Version Snapshots").clicked() {
                        action = ToolbarAction::ToggleHistory;
                    }
                    if ui.button("Replay").on_hover_text("Stroke Time-Lapse Replay").clicked() {
                        action = ToolbarAction::ToggleTimeLapse;
                    }
                    if ui.selectable_label(show_layers, "Layers").clicked() {
                        action = ToolbarAction::ToggleLayers;
                    }
                });
            });

            ui.add_space(4.0);

            // Row 2: Stylus Pens, Tools, Sizes, Color Swatches
            ui.horizontal_wrapped(|ui| {
                let tools = [
                    (PenType::Ballpoint, "Ballpoint", "1"),
                    (PenType::Fountain, "Fountain", "2"),
                    (PenType::Calligraphy, "Calligraphy", "3"),
                    (PenType::Brush, "Brush", "4"),
                    (PenType::Highlighter, "Highlight", "5"),
                    (PenType::Eraser, "Eraser", "6"),
                    (PenType::Lasso, "Lasso", "7"),
                    (PenType::Shape, "Shape", "8"),
                    (PenType::Text, "Text", "9"),
                    (PenType::Code, "Code", "0"),
                    (PenType::Pan, "Pan", "Space"),
                ];
                for (pen, label, key) in tools {
                    let active = style.pen_type == pen;
                    let btn = egui::Button::new(
                        RichText::new(label)
                            .size(12.0)
                            .color(if active { Color32::WHITE } else { ui.visuals().text_color() }),
                    )
                    .fill(if active { ACCENT } else { ui.visuals().widgets.inactive.bg_fill });
                    if ui
                        .add(btn)
                        .on_hover_text(format!("{} ({key})", pen.label()))
                        .clicked()
                    {
                        action = ToolbarAction::SelectTool(pen);
                    }
                }

                if style.pen_type == PenType::Shape {
                    egui::ComboBox::from_id_salt("toolbar_shape_kind")
                        .selected_text(shape_kind.label())
                        .width(92.0)
                        .show_ui(ui, |ui| {
                            for kind in ShapeKind::ALL {
                                if ui.selectable_label(shape_kind == kind, kind.label()).clicked() {
                                    action = ToolbarAction::SelectShapeKind(kind);
                                }
                            }
                        });
                }

                if ui.button("+ Image").on_hover_text("Insert PNG/JPEG/WebP image onto page").clicked() {
                    action = ToolbarAction::InsertImage;
                }

                ui.separator();

                ui.label(RichText::new("Size").size(11.5).weak());
                ui.add(egui::Slider::new(&mut style.size, 1.0..=28.0).show_value(true));

                ui.separator();

                for &c in &INK_PALETTE {
                    let col = to_color32(c);
                    let selected = style.color == c;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::click());
                    ui.painter().circle_filled(rect.center(), 8.0, col);
                    if selected {
                        ui.painter().circle_stroke(
                            rect.center(),
                            9.5,
                            Stroke::new(2.0_f32, ACCENT),
                        );
                    }
                    if resp.clicked() {
                        style.color = c;
                    }
                }

                let mut srgba = egui::Color32::from_rgba_unmultiplied(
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
