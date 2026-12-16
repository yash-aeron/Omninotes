use eframe::egui::{self, CornerRadius, Margin, Pos2, RichText, Shape, Stroke, Vec2};

use crate::engine::ink::{build_stroke_ribbon, ribbon_to_egui_mesh, stroke_color_with_opacity};
use crate::model::Page;
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{serif_font, ACCENT, DANGER, WARN};

pub struct PagesPanelState {
    pub grid_view: bool,
    pub pinned_only: bool,
    pub outline_view: bool,
    pub new_tag_buf: String,
    pub jump_page_buf: String,
}

impl Default for PagesPanelState {
    fn default() -> Self {
        Self {
            grid_view: true,
            pinned_only: false,
            outline_view: false,
            new_tag_buf: String::new(),
            jump_page_buf: String::new(),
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
    AddTagToActive(String),
    RemoveTagFromActive(String),
    OpenAddPageModal,
    ImportPdf,
}

pub fn show_pages_panel(
    ctx: &egui::Context,
    drawer_width: f32,
    pages: &[Page],
    active_index: usize,
    state: &mut PagesPanelState,
) -> PagesPanelAction {
    if drawer_width < 8.0 {
        return PagesPanelAction::None;
    }

    let mut action = PagesPanelAction::None;

    egui::SidePanel::left("goodnotes_pages_panel")
        .resizable(false)
        .exact_width(drawer_width)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.set_max_width((drawer_width - 20.0).max(1.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Pages ({})", pages.len()))
                        .font(serif_font(15.0)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(state.pinned_only, "Pinned")
                        .on_hover_text("Filter bookmarked pages")
                        .clicked()
                    {
                        state.pinned_only = !state.pinned_only;
                    }
                });
            });

            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if ui.selectable_label(state.grid_view && !state.outline_view, "Grid").clicked() {
                    state.outline_view = false;
                    state.grid_view = true;
                }
                if ui.selectable_label(!state.grid_view && !state.outline_view, "List").clicked() {
                    state.outline_view = false;
                    state.grid_view = false;
                }
                if ui.selectable_label(state.outline_view, "Outline").clicked() {
                    state.outline_view = !state.outline_view;
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("+ Page").clicked() {
                    action = PagesPanelAction::OpenAddPageModal;
                }
                if ui.button("Import PDF").clicked() {
                    action = PagesPanelAction::ImportPdf;
                }
            });

            // Quick "Go to Page #" jump input for 1,000+ page PDF books
            if pages.len() > 5 {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Go to:").size(11.0).weak());
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.jump_page_buf)
                                .hint_text("Page #")
                                .desired_width(64.0),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (enter || ui.small_button("Go").clicked())
                        && !state.jump_page_buf.trim().is_empty()
                    {
                        if let Ok(num) = state.jump_page_buf.trim().parse::<usize>() {
                            if num >= 1 && num <= pages.len() {
                                action = PagesPanelAction::SelectPage(num - 1);
                            }
                        }
                        state.jump_page_buf.clear();
                    }
                });
            }

            if let Some(active_page) = pages.get(active_index) {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Tags:").size(11.0).weak());
                    for tag in &active_page.tags {
                        if ui
                            .small_button(format!("#{tag} x"))
                            .on_hover_text("Click to remove tag")
                            .clicked()
                        {
                            action = PagesPanelAction::RemoveTagFromActive(tag.clone());
                        }
                    }
                });
                ui.horizontal(|ui| {
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.new_tag_buf)
                                .hint_text("Add #tag...")
                                .desired_width(120.0),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let add_clicked = ui.small_button("+ Tag").clicked();
                    if (enter || add_clicked) && !state.new_tag_buf.trim().is_empty() {
                        let clean = state.new_tag_buf.trim().trim_start_matches('#').to_string();
                        if !clean.is_empty() {
                            action = PagesPanelAction::AddTagToActive(clean);
                        }
                        state.new_tag_buf.clear();
                    }
                });
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(6.0);

            let indices: Vec<usize> = (0..pages.len())
                .filter(|&i| !state.pinned_only || pages[i].pinned)
                .collect();

            if state.outline_view {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.label(RichText::new("Pinned Bookmarks").strong().size(12.0));
                    let mut has_pins = false;
                    for (idx, p) in pages.iter().enumerate() {
                        if p.pinned {
                            has_pins = true;
                            if ui
                                .selectable_label(
                                    idx == active_index,
                                    format!("* Page {} — {}", idx + 1, p.title),
                                )
                                .clicked()
                            {
                                action = PagesPanelAction::SelectPage(idx);
                            }
                        }
                    }
                    if !has_pins {
                        ui.label(RichText::new("No pinned pages yet.").size(11.0).weak());
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new("All Pages Outline").strong().size(12.0));
                    let row_h = 22.0;
                    egui::ScrollArea::vertical().show_rows(ui, row_h, indices.len(), |ui, range| {
                        for row_pos in range {
                            let idx = indices[row_pos];
                            let p = &pages[idx];
                            let tags_str = if p.tags.is_empty() {
                                String::new()
                            } else {
                                format!(" [{}]", p.tags.join(", "))
                            };
                            if ui
                                .selectable_label(
                                    idx == active_index,
                                    format!("{}. {}{}", idx + 1, p.title, tags_str),
                                )
                                .clicked()
                            {
                                action = PagesPanelAction::SelectPage(idx);
                            }
                        }
                    });
                });
            } else if state.grid_view {
                // Virtualized 2-column grid for 60fps scrolling even with 2,000+ page PDF books!
                let row_count = indices.len().div_ceil(2);
                let row_height = 180.0;
                egui::ScrollArea::vertical().show_rows(ui, row_height, row_count, |ui, row_range| {
                    for row in row_range {
                        ui.horizontal(|ui| {
                            for col in 0..2 {
                                let pos = row * 2 + col;
                                if let Some(&idx) = indices.get(pos) {
                                    draw_page_thumb_card(
                                        ui,
                                        &pages[idx],
                                        idx,
                                        idx == active_index,
                                        pages.len(),
                                        &mut action,
                                    );
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                });
            } else {
                let row_height = 48.0;
                egui::ScrollArea::vertical().show_rows(
                    ui,
                    row_height,
                    indices.len(),
                    |ui, row_range| {
                        for pos in row_range {
                            let idx = indices[pos];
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
                    },
                );
            }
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
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::same(6))
        .show(ui, |ui| {
            let thumb_w = 88.0_f32;
            let aspect = (page.height / page.width.max(1.0)).clamp(0.7, 1.45);
            let thumb_h = (thumb_w * aspect).round();
            let scale = thumb_w / page.width.max(1.0);

            ui.vertical(|ui| {
                ui.set_width(thumb_w);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::click());
                let painter = ui.painter_at(rect);
                paint_paper_template(&painter, rect, scale, page.pattern, page.theme, true);

                for stroke in page.strokes.iter().take(100) {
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
                ui.label(
                    RichText::new(format!("{}. {}", idx + 1, truncate(&page.title, 12)))
                        .size(11.0)
                        .strong(),
                );
                ui.horizontal(|ui| {
                    if ui
                        .small_button(if page.pinned { "*" } else { "o" })
                        .on_hover_text("Pin / Bookmark")
                        .clicked()
                    {
                        *action = PagesPanelAction::TogglePin(idx);
                    }
                    if ui.small_button("Dup").on_hover_text("Duplicate page").clicked() {
                        *action = PagesPanelAction::DuplicatePage(idx);
                    }
                    if idx > 0 && ui.small_button("^").on_hover_text("Move Up").clicked() {
                        *action = PagesPanelAction::MoveUp(idx);
                    }
                    if idx + 1 < total_pages
                        && ui.small_button("v").on_hover_text("Move Down").clicked()
                    {
                        *action = PagesPanelAction::MoveDown(idx);
                    }
                    if total_pages > 1
                        && ui
                            .small_button(RichText::new("x").color(DANGER))
                            .on_hover_text("Delete Page")
                            .clicked()
                    {
                        *action = PagesPanelAction::DeletePage(idx);
                    }
                });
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
                        && ui.small_button(RichText::new("x").color(DANGER)).clicked()
                    {
                        *action = PagesPanelAction::DeletePage(idx);
                    }
                    if ui.small_button("Dup").clicked() {
                        *action = PagesPanelAction::DuplicatePage(idx);
                    }
                    if ui.small_button(if page.pinned { "*" } else { "o" }).clicked() {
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
        out.push_str("..");
        out
    }
}
