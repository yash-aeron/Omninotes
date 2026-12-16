use std::collections::{HashMap, HashSet};

use eframe::egui::{self, Color32, CornerRadius, Margin, Pos2, Rect, RichText, Shape, Stroke, TextureHandle, Vec2};

use crate::engine::ink::{build_stroke_ribbon, ribbon_to_egui_mesh, stroke_color_with_opacity};
use crate::engine::pdf_render::PdfRenderWorker;
use crate::model::Page;
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{serif_font, ACCENT, DANGER, WARN};

pub struct PagesPanelState {
    pub grid_view: bool,
    pub pinned_only: bool,
    pub outline_view: bool,
    pub select_mode: bool,
    pub selected_page_ids: HashSet<String>,
    pub new_tag_buf: String,
    pub jump_page_buf: String,
}

impl Default for PagesPanelState {
    fn default() -> Self {
        Self {
            grid_view: true,
            pinned_only: false,
            outline_view: false,
            select_mode: false,
            selected_page_ids: HashSet::new(),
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
    ExportSelectedPdf(Vec<usize>),
    OpenAddPageModal,
    ImportPdf,
}

pub fn show_pages_panel(
    ctx: &egui::Context,
    drawer_width: f32,
    pages: &[Page],
    active_index: usize,
    pdf_thumbs: &HashMap<(String, usize), TextureHandle>,
    pdf_renderer: &mut PdfRenderWorker,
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
                    if ui
                        .selectable_label(state.select_mode, "Select")
                        .on_hover_text("Select pages to export together as a PDF")
                        .clicked()
                    {
                        state.select_mode = !state.select_mode;
                        if !state.select_mode {
                            state.selected_page_ids.clear();
                        }
                    }
                });
            });

            if state.select_mode {
                let sel_count = pages
                    .iter()
                    .filter(|p| state.selected_page_ids.contains(&p.id))
                    .count();
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .stroke(Stroke::new(1.0_f32, ACCENT))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{sel_count} sel")).size(11.0).strong());
                            if ui.small_button("All").clicked() {
                                state.selected_page_ids = pages.iter().map(|p| p.id.clone()).collect();
                            }
                            if ui.small_button("None").clicked() {
                                state.selected_page_ids.clear();
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        sel_count > 0,
                                        egui::Button::new(
                                            RichText::new("Export PDF")
                                                .size(11.0)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(ACCENT),
                                    )
                                    .clicked()
                                {
                                    let chosen: Vec<usize> = pages
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, p)| state.selected_page_ids.contains(&p.id))
                                        .map(|(i, _)| i)
                                        .collect();
                                    if !chosen.is_empty() {
                                        action = PagesPanelAction::ExportSelectedPdf(chosen);
                                    }
                                }
                            });
                        });
                    });
            }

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
                // Virtualized 2-column grid (guaranteed <= 204px wide inside 248px drawer)
                let row_count = indices.len().div_ceil(2);
                let row_height = 158.0;
                let mut toggle_sel_id: Option<String> = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, row_count, |ui, row_range| {
                        for row in row_range {
                            ui.horizontal(|ui| {
                                for col in 0..2 {
                                    let pos = row * 2 + col;
                                    if let Some(&idx) = indices.get(pos) {
                                        let p = &pages[idx];
                                        let meta = ThumbCardMeta {
                                            idx,
                                            is_active: idx == active_index,
                                            is_selected: state.selected_page_ids.contains(&p.id),
                                            select_mode: state.select_mode,
                                            total_pages: pages.len(),
                                        };
                                        if let Some(tid) = draw_page_thumb_card(
                                            ui,
                                            p,
                                            meta,
                                            pdf_thumbs,
                                            pdf_renderer,
                                            &mut action,
                                        ) {
                                            toggle_sel_id = Some(tid);
                                        }
                                    }
                                }
                            });
                            ui.add_space(6.0);
                        }
                    });
                if let Some(tid) = toggle_sel_id {
                    if !state.selected_page_ids.remove(&tid) {
                        state.selected_page_ids.insert(tid);
                    }
                }
            } else {
                let row_height = 48.0;
                let mut toggle_sel_id: Option<String> = None;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_height, indices.len(), |ui, row_range| {
                        for pos in row_range {
                            let idx = indices[pos];
                            let p = &pages[idx];
                            let meta = ThumbCardMeta {
                                idx,
                                is_active: idx == active_index,
                                is_selected: state.selected_page_ids.contains(&p.id),
                                select_mode: state.select_mode,
                                total_pages: pages.len(),
                            };
                            if let Some(tid) = draw_page_list_row(ui, p, meta, &mut action) {
                                toggle_sel_id = Some(tid);
                            }
                            ui.add_space(4.0);
                        }
                    });
                if let Some(tid) = toggle_sel_id {
                    if !state.selected_page_ids.remove(&tid) {
                        state.selected_page_ids.insert(tid);
                    }
                }
            }
        });

    action
}

struct ThumbCardMeta {
    idx: usize,
    is_active: bool,
    is_selected: bool,
    select_mode: bool,
    total_pages: usize,
}

fn draw_page_thumb_card(
    ui: &mut egui::Ui,
    page: &Page,
    meta: ThumbCardMeta,
    pdf_thumbs: &HashMap<(String, usize), TextureHandle>,
    pdf_renderer: &mut PdfRenderWorker,
    action: &mut PagesPanelAction,
) -> Option<String> {
    let mut toggle_sel: Option<String> = None;
    let highlighted = if meta.select_mode {
        meta.is_selected
    } else {
        meta.is_active
    };
    let border = if highlighted {
        Stroke::new(2.0_f32, ACCENT)
    } else {
        ui.visuals().widgets.noninteractive.bg_stroke
    };

    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(border)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(5))
        .show(ui, |ui| {
            let thumb_w = 84.0_f32;
            let aspect = (page.height / page.width.max(1.0)).clamp(0.7, 1.38);
            let thumb_h = (thumb_w * aspect).round();
            let scale = thumb_w / page.width.max(1.0);

            ui.vertical(|ui| {
                ui.set_width(thumb_w);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(thumb_w, thumb_h), egui::Sense::click());
                let painter = ui.painter_at(rect);
                paint_paper_template(&painter, rect, scale, page.pattern, page.theme, true);

                if let Some(ref pdf) = page.pdf_backing {
                    if let Some(ref file) = pdf.pdf_file {
                        let key = (file.clone(), pdf.page_index);
                        if let Some(tex) = pdf_thumbs.get(&key) {
                            painter.image(
                                tex.id(),
                                rect,
                                Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            pdf_renderer.request_page(file.clone(), pdf.page_index, 180);
                        }
                    } else {
                        let badge = Rect::from_center_size(rect.center(), Vec2::new(36.0, 18.0));
                        painter.rect_filled(badge, CornerRadius::same(4), Color32::from_rgb(242, 240, 229));
                        painter.text(
                            badge.center(),
                            egui::Align2::CENTER_CENTER,
                            "PDF",
                            egui::FontId::proportional(10.0),
                            Color32::from_rgb(157, 67, 16),
                        );
                    }
                }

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
                        Pos2::new(rect.right() - 7.0, rect.top() + 7.0),
                        3.5,
                        WARN,
                    );
                }

                if meta.select_mode {
                    let badge_c = Pos2::new(rect.left() + 11.0, rect.top() + 11.0);
                    if meta.is_selected {
                        painter.circle_filled(badge_c, 7.5, ACCENT);
                        let chk = Stroke::new(1.8_f32, Color32::WHITE);
                        painter.line_segment(
                            [badge_c + Vec2::new(-3.2, 0.2), badge_c + Vec2::new(-0.8, 2.8)],
                            chk,
                        );
                        painter.line_segment(
                            [badge_c + Vec2::new(-0.8, 2.8), badge_c + Vec2::new(3.6, -2.8)],
                            chk,
                        );
                    } else {
                        painter.circle_filled(
                            badge_c,
                            7.5,
                            Color32::from_rgba_unmultiplied(255, 252, 240, 210),
                        );
                        painter.circle_stroke(badge_c, 7.5, Stroke::new(1.2_f32, ACCENT));
                    }
                }

                if resp.clicked() {
                    if meta.select_mode {
                        toggle_sel = Some(page.id.clone());
                    } else {
                        *action = PagesPanelAction::SelectPage(meta.idx);
                    }
                }
                resp.context_menu(|ui| {
                    if ui
                        .button(if page.pinned { "Unpin Page" } else { "Pin Page" })
                        .clicked()
                    {
                        *action = PagesPanelAction::TogglePin(meta.idx);
                        ui.close_menu();
                    }
                    if ui.button("Duplicate Page").clicked() {
                        *action = PagesPanelAction::DuplicatePage(meta.idx);
                        ui.close_menu();
                    }
                    if meta.idx > 0 && ui.button("Move Up").clicked() {
                        *action = PagesPanelAction::MoveUp(meta.idx);
                        ui.close_menu();
                    }
                    if meta.idx + 1 < meta.total_pages && ui.button("Move Down").clicked() {
                        *action = PagesPanelAction::MoveDown(meta.idx);
                        ui.close_menu();
                    }
                    if meta.total_pages > 1
                        && ui.button(RichText::new("Delete").color(DANGER)).clicked()
                    {
                        *action = PagesPanelAction::DeletePage(meta.idx);
                        ui.close_menu();
                    }
                });

                ui.add_space(3.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{}. {}", meta.idx + 1, truncate(&page.title, 6)))
                            .size(10.5)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button("...", |ui| {
                            if ui
                                .button(if page.pinned { "Unpin" } else { "Pin" })
                                .clicked()
                            {
                                *action = PagesPanelAction::TogglePin(meta.idx);
                                ui.close_menu();
                            }
                            if ui.button("Duplicate").clicked() {
                                *action = PagesPanelAction::DuplicatePage(meta.idx);
                                ui.close_menu();
                            }
                            if meta.idx > 0 && ui.button("Move Up").clicked() {
                                *action = PagesPanelAction::MoveUp(meta.idx);
                                ui.close_menu();
                            }
                            if meta.idx + 1 < meta.total_pages && ui.button("Move Down").clicked() {
                                *action = PagesPanelAction::MoveDown(meta.idx);
                                ui.close_menu();
                            }
                            if meta.total_pages > 1
                                && ui.button(RichText::new("Delete").color(DANGER)).clicked()
                            {
                                *action = PagesPanelAction::DeletePage(meta.idx);
                                ui.close_menu();
                            }
                        });
                    });
                });
            });
        });

    toggle_sel
}

fn draw_page_list_row(
    ui: &mut egui::Ui,
    page: &Page,
    meta: ThumbCardMeta,
    action: &mut PagesPanelAction,
) -> Option<String> {
    let mut toggle_sel = None;
    let highlighted = if meta.select_mode {
        meta.is_selected
    } else {
        meta.is_active
    };
    let border = if highlighted {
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
                if meta.select_mode {
                    let mut checked = meta.is_selected;
                    if ui.checkbox(&mut checked, format!("{}. {}", meta.idx + 1, truncate(&page.title, 16))).changed() {
                        toggle_sel = Some(page.id.clone());
                    }
                } else if ui
                    .selectable_label(meta.is_active, format!("{}. {}", meta.idx + 1, truncate(&page.title, 18)))
                    .clicked()
                {
                    *action = PagesPanelAction::SelectPage(meta.idx);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if meta.total_pages > 1
                        && ui.small_button(RichText::new("x").color(DANGER)).clicked()
                    {
                        *action = PagesPanelAction::DeletePage(meta.idx);
                    }
                    if ui.small_button("Dup").clicked() {
                        *action = PagesPanelAction::DuplicatePage(meta.idx);
                    }
                    if ui.small_button(if page.pinned { "*" } else { "o" }).clicked() {
                        *action = PagesPanelAction::TogglePin(meta.idx);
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
    toggle_sel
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
