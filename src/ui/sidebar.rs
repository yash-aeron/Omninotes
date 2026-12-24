use eframe::egui::{self, CornerRadius, Key, Margin, RichText, Vec2};

use crate::model::{page_match_snippet, Notebook};
use crate::ui::theme::{to_color32, ACCENT, DANGER};

#[derive(Default)]
pub struct SidebarState {
    pub search_query: String,
    pub new_section_name: String,
    pub renaming_section_id: Option<String>,
    pub rename_buf: String,
}

pub enum SidebarAction {
    None,
    SelectNotebook(String),
    SelectSection(String),
    AddSection(String),
    RenameSection(String, String),
    DeleteSection(String),
    SelectPage(String, usize),
}

pub fn show_notebook_sidebar(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    active_notebook_id: &str,
    state: &mut SidebarState,
) -> SidebarAction {
    let mut action = SidebarAction::None;

    egui::SidePanel::left("notebook_tree_sidebar")
        .resizable(true)
        .default_width(240.0)
        .min_width(190.0)
        .max_width(340.0)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.label(RichText::new("Notebooks & Sections").strong().size(14.0));
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.search_query)
                    .hint_text("Filter pages, tags, PDF text...")
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(6.0);

            let q = state.search_query.trim().to_lowercase();

            egui::ScrollArea::vertical().show(ui, |ui| {
                for nb in notebooks {
                    let is_active_nb = nb.id == active_notebook_id;
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(3), to_color32(nb.color));
                        if ui
                            .selectable_label(is_active_nb, RichText::new(&nb.title).strong())
                            .clicked()
                        {
                            action = SidebarAction::SelectNotebook(nb.id.clone());
                        }
                    });

                    if is_active_nb {
                        ui.indent(&nb.id, |ui| {
                            for sec in &nb.sections {
                                let is_active_sec = sec.id == nb.active_section_id;
                                let is_renaming =
                                    state.renaming_section_id.as_deref() == Some(sec.id.as_str());
                                ui.horizontal(|ui| {
                                    if is_renaming {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut state.rename_buf)
                                                .desired_width(110.0),
                                        );
                                        let enter = resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter));
                                        let esc = ui.input(|i| i.key_pressed(Key::Escape));
                                        if esc {
                                            state.renaming_section_id = None;
                                        } else if enter || ui.small_button("Save").clicked() {
                                            let trimmed = state.rename_buf.trim().to_string();
                                            if !trimmed.is_empty() {
                                                action = SidebarAction::RenameSection(
                                                    sec.id.clone(),
                                                    trimmed,
                                                );
                                            }
                                            state.renaming_section_id = None;
                                        }
                                    } else {
                                        let resp = ui.selectable_label(
                                            is_active_sec,
                                            format!("{} ({})", sec.title, sec.pages.len()),
                                        );
                                        if resp.double_clicked() {
                                            state.renaming_section_id = Some(sec.id.clone());
                                            state.rename_buf = sec.title.clone();
                                        } else if resp.clicked() {
                                            action = SidebarAction::SelectSection(sec.id.clone());
                                        }
                                        if ui
                                            .small_button("✎")
                                            .on_hover_text("Rename Section")
                                            .clicked()
                                        {
                                            state.renaming_section_id = Some(sec.id.clone());
                                            state.rename_buf = sec.title.clone();
                                        }
                                        if nb.sections.len() > 1
                                            && ui
                                                .small_button(RichText::new("×").color(DANGER))
                                                .on_hover_text("Delete Section")
                                                .clicked()
                                        {
                                            action = SidebarAction::DeleteSection(sec.id.clone());
                                        }
                                    }
                                });

                                if is_active_sec || !q.is_empty() {
                                    ui.indent(&sec.id, |ui| {
                                        for (p_idx, p) in sec.pages.iter().enumerate() {
                                            if !q.is_empty() && page_match_snippet(p, &q).is_none() {
                                                continue;
                                            }
                                            let active_p = is_active_sec && p_idx == sec.active_page_index;
                                            if ui
                                                .selectable_label(
                                                    active_p,
                                                    RichText::new(format!("{}. {}", p_idx + 1, p.title))
                                                        .size(12.0),
                                                )
                                                .clicked()
                                            {
                                                action = SidebarAction::SelectPage(sec.id.clone(), p_idx);
                                            }
                                        }
                                    });
                                }
                            }

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.new_section_name)
                                        .hint_text("New section...")
                                        .desired_width(115.0),
                                );
                                let enter =
                                    resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if (enter
                                    || ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("+").color(egui::Color32::WHITE),
                                            )
                                            .fill(ACCENT),
                                        )
                                        .clicked())
                                    && !state.new_section_name.trim().is_empty()
                                {
                                    action = SidebarAction::AddSection(
                                        state.new_section_name.trim().to_string(),
                                    );
                                    state.new_section_name.clear();
                                }
                            });
                        });
                    }
                    ui.add_space(6.0);
                }
            });
        });

    action
}
