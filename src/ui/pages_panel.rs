use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, RichText, Shape, Stroke, Vec2};

use crate::engine::ink::{build_stroke_ribbon, ribbon_to_egui_mesh, stroke_color_with_opacity};
use crate::model::Page;
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{ACCENT, DANGER, WARN};

pub struct PagesPanelState {
    pub grid_view: bool,
    pub pinned_only: bool,
}

impl Default for PagesPanelState {
    fn default() -> Self {
        Self {
            grid_view: true,
            pinned_only: false,
        }
    }
}

pub enum PagesPanelAction {
    None,
    SelectPage(usize),
    DuplicatePage(usize),
    MoveUp(usize),
    MoveDown(usize),
    TogglePin(usize),
    DeletePage(usize),
    OpenAddPageModal,
    ImportPdf,
}

pub fn show_pages_panel(
    ctx: &egui::Context,
    pages: &[Page],
    active_index: usize,
    state: &mut PagesPanelState,
) -> PagesPanelAction {
    let mut action = PagesPanelAction::None;

    egui::SidePanel::left("goodnotes_pages_panel")
        .resizable(true)
        .default_width(268.0)
        .min_width(220.0)
        .max_width(400.0)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Pages ({})", pages.len())).strong().size(14.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(!state.grid_view, "List").clicked() {
                        state.grid_view = false;
                    }
                    if ui.selectable_label(state.grid_view, "Grid").clicked() {
                        state.grid_view = true;
                    }
                    if ui
                        .selectable_label(state.pinned_only, "Pinned")
                        .on_hover_text("Filter bookmarked pages")
                        .clicked()
                    {
                        state.pinned_only = !state.pinned_only;
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("+ Add Page").color(Color32::WHITE))
                            .fill(ACCENT),
                    )
                    .clicked()
                {
                    action = PagesPanelAction::OpenAddPageModal;
                }
                if ui.button("Import PDF").clicked() {
                    action = PagesPanelAction::ImportPdf;
                }
            });

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            egui::ScrollArea::vertical().show(ui, |ui| {
                let indices: Vec<usize> = (0..pages.len())
                    .filter(|&i| !state.pinned_only || pages[i].pinned)
                    .collect();

                if state.grid_view {
                    egui::Grid::new("pages_thumb_grid")
                        .num_columns(2)
                        .spacing(Vec2::new(10.0, 12.0))
                        .show(ui, |ui| {
                            for (pos, &idx) in indices.iter().enumerate() {
                                draw_page_thumb_card(
                                    ui,
                                    &pages[idx],
                                    idx,
                                    idx == active_index,
                                    pages.len(),
                                    &mut action,
                                );
                                if (pos + 1) % 2 == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                } else {
                    for &idx in &indices {
                        draw_page_list_row(
                            ui,
                            &pages[idx],
                            idx,
                            idx == active_index,
                            pages.len(),
                            &mut action,
                        );
                        ui.add_space(4.0);
                    }
                }
            });
        });

    action
}

fn draw_page_thumb_card(
    ui: &mut egui::Ui,
    page: &Page,
    idx: usize,
    is_active: bool,
    total_pages: usize,
    action: &mut PagesPanelAction,
) {
    let border = if is_active {
        Stroke::new(2.0_f32, ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };

    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            let thumb_w = 104.0_f32;
            let aspect = (page.height / page.width.max(1.0)).clamp(0.7, 1.6);
            let thumb_h = (thumb_w * aspect).round();
            let scale = thumb_w / page.width.max(1.0);

            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::click());
            let painter = ui.painter_at(rect);
            paint_paper_template(&painter, rect, scale, page.pattern, page.theme, true);

            // Live miniature vector strokes preview!
            for stroke in page.strokes.iter().take(120) {
                let ribbon = build_stroke_ribbon(&stroke.points, &stroke.style);
                let col = stroke_color_with_opacity(&stroke.style, 1.0);
                let mesh = ribbon_to_egui_mesh(&ribbon, col, rect.min, scale);
                if !mesh.indices.is_empty() {
                    painter.add(Shape::mesh(mesh));
                }
            }

            if page.pinned {
                painter.circle_filled(
                    Pos2::new(rect.right() - 8.0, rect.top() + 8.0),
                    4.0,
                    WARN,
                );
            }

            if resp.clicked() {
                *action = PagesPanelAction::SelectPage(idx);
            }

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{}. {}", idx + 1, truncate(&page.title, 11)))
                        .size(11.0)
                        .strong(),
                );
            });
            ui.horizontal(|ui| {
                if ui.small_button(if page.pinned { "★" } else { "☆" }).on_hover_text("Pin").clicked() {
                    *action = PagesPanelAction::TogglePin(idx);
                }
                if ui.small_button("Dup").on_hover_text("Duplicate page").clicked() {
                    *action = PagesPanelAction::DuplicatePage(idx);
                }
                if idx > 0 && ui.small_button("↑").on_hover_text("Move Up").clicked() {
                    *action = PagesPanelAction::MoveUp(idx);
                }
                if idx + 1 < total_pages && ui.small_button("↓").on_hover_text("Move Down").clicked() {
                    *action = PagesPanelAction::MoveDown(idx);
                }
                if total_pages > 1
                    && ui
                        .small_button(RichText::new("×").color(DANGER))
                        .on_hover_text("Delete Page")
                        .clicked()
                {
                    *action = PagesPanelAction::DeletePage(idx);
                }
            });
        });
}

fn draw_page_list_row(
    ui: &mut egui::Ui,
    page: &Page,
    idx: usize,
    is_active: bool,
    total_pages: usize,
    action: &mut PagesPanelAction,
) {
    let border = if is_active {
        Stroke::new(1.5_f32, ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(is_active, format!("{}. {}", idx + 1, truncate(&page.title, 18)))
                    .clicked()
                {
                    *action = PagesPanelAction::SelectPage(idx);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if total_pages > 1
                        && ui.small_button(RichText::new("×").color(DANGER)).clicked()
                    {
                        *action = PagesPanelAction::DeletePage(idx);
                    }
                    if ui.small_button("Dup").clicked() {
                        *action = PagesPanelAction::DuplicatePage(idx);
                    }
                    if ui.small_button(if page.pinned { "★" } else { "☆" }).clicked() {
                        *action = PagesPanelAction::TogglePin(idx);
                    }
                });
            });
            ui.label(
                RichText::new(format!(
                    "{} • {} strokes",
                    page.pattern.label(),
                    page.strokes.len()
                ))
                .size(10.5)
                .weak(),
            );
        });
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}
