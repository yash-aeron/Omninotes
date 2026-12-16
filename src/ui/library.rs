use chrono::{DateTime, Local};
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::model::{Notebook, PaperPattern, PaperTheme, UiTheme};
use crate::ui::theme::{to_color32, ACCENT, DANGER, NOTEBOOK_COLORS};

pub struct LibraryUiState {
    pub search_query: String,
    pub grid_view: bool,
    pub show_new_modal: bool,
    pub new_title: String,
    pub new_color: [u8; 4],
    pub new_pattern: PaperPattern,
    pub new_theme: PaperTheme,
    pub renaming_id: Option<String>,
    pub rename_buffer: String,
}

impl Default for LibraryUiState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            grid_view: true,
            show_new_modal: false,
            new_title: String::new(),
            new_color: NOTEBOOK_COLORS[0],
            new_pattern: PaperPattern::Ruled,
            new_theme: PaperTheme::White,
            renaming_id: None,
            rename_buffer: String::new(),
        }
    }
}

pub enum LibraryAction {
    None,
    OpenNotebook(String),
    OpenNotebookPage(String, String, usize),
    CreateNotebook {
        title: String,
        color: [u8; 4],
        pattern: PaperPattern,
        theme: PaperTheme,
    },
    RenameNotebook(String, String),
    DeleteNotebook(String),
    ImportPdfAsNotebook,
    BackupWorkspace,
    RestoreWorkspace,
    ToggleUiTheme,
}

fn format_timestamp(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|dt| dt.with_timezone(&Local).format("%b %d, %H:%M").to_string())
        .unwrap_or_else(|| "Recently".to_string())
}

pub fn show_library_view(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
) -> LibraryAction {
    let mut action = LibraryAction::None;

    egui::TopBottomPanel::top("library_header")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .inner_margin(Margin::symmetric(24, 16)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Omninotes Studio")
                            .size(22.0)
                            .strong(),
                    );
                    ui.label(
                        RichText::new("Pure Rust Stylus Ink  •  Offline Ollama Vision  •  Vector PDF")
                            .size(12.0)
                            .weak(),
                    );
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(if ui_theme == UiTheme::Dark { "Light UI" } else { "Dark UI" })
                        .clicked()
                    {
                        action = LibraryAction::ToggleUiTheme;
                    }
                    if ui.button("Restore Backup").clicked() {
                        action = LibraryAction::RestoreWorkspace;
                    }
                    if ui.button("Backup JSON").clicked() {
                        action = LibraryAction::BackupWorkspace;
                    }
                    if ui.button("Import PDF").clicked() {
                        action = LibraryAction::ImportPdfAsNotebook;
                    }
                    let create_btn = egui::Button::new(
                        RichText::new("+ New Notebook").color(Color32::WHITE).strong(),
                    )
                    .fill(ACCENT);
                    if ui.add(create_btn).clicked() {
                        state.new_title = "New Notebook".to_string();
                        state.show_new_modal = true;
                    }
                });
            });
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.extreme_bg_color)
                .inner_margin(Margin::same(24)),
        )
        .show(ctx, |ui| {
            // Search + View Controls
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .hint_text("Search notebooks, page titles, tags, typed notes, or PDF text...")
                        .desired_width(380.0),
                );
                if !state.search_query.is_empty() && ui.button("Clear").clicked() {
                    state.search_query.clear();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.selectable_label(!state.grid_view, "List").clicked() {
                        state.grid_view = false;
                    }
                    if ui.selectable_label(state.grid_view, "Shelf Grid").clicked() {
                        state.grid_view = true;
                    }
                    ui.label(
                        RichText::new(format!("{} notebooks", notebooks.len()))
                            .size(12.0)
                            .weak(),
                    );
                });
            });

            ui.add_space(16.0);

            let q = state.search_query.trim().to_lowercase();

            egui::ScrollArea::vertical().show(ui, |ui| {
                if !q.is_empty() {
                    // Show direct page matches across all notebooks
                    ui.label(RichText::new("Matching Pages").strong().size(14.0));
                    ui.add_space(6.0);
                    let mut any_hit = false;
                    for nb in notebooks {
                        for sec in &nb.sections {
                            for (p_idx, page) in sec.pages.iter().enumerate() {
                                let hay = format!(
                                    "{} {} {} {} {}",
                                    page.title,
                                    page.tags.join(" "),
                                    page.ai_transcription.as_deref().unwrap_or(""),
                                    page.text_blocks
                                        .iter()
                                        .map(|t| t.text.as_str())
                                        .collect::<Vec<_>>()
                                        .join(" "),
                                    page.pdf_backing
                                        .as_ref()
                                        .map(|p| p.extracted_text.as_str())
                                        .unwrap_or("")
                                )
                                .to_lowercase();
                                if hay.contains(&q) {
                                    any_hit = true;
                                    ui.horizontal(|ui| {
                                        if ui
                                            .button(format!(
                                                "{}  /  {}  —  {}",
                                                nb.title, sec.title, page.title
                                            ))
                                            .clicked()
                                        {
                                            action = LibraryAction::OpenNotebookPage(
                                                nb.id.clone(),
                                                sec.id.clone(),
                                                p_idx,
                                            );
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "{} • {} strokes",
                                                page.pattern.label(),
                                                page.strokes.len()
                                            ))
                                            .size(11.0)
                                            .weak(),
                                        );
                                    });
                                }
                            }
                        }
                    }
                    if !any_hit {
                        ui.label(RichText::new("No matching pages found.").weak());
                    }
                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(14.0);
                }

                let filtered: Vec<&Notebook> = notebooks
                    .iter()
                    .filter(|nb| q.is_empty() || nb.title.to_lowercase().contains(&q))
                    .collect();

                if state.grid_view {
                    let avail_w = ui.available_width();
                    let card_w = 230.0_f32;
                    let cols = ((avail_w / (card_w + 16.0)).floor() as usize).max(1);

                    egui::Grid::new("notebook_shelf_grid")
                        .spacing(Vec2::new(18.0, 18.0))
                        .show(ui, |ui| {
                            for (i, nb) in filtered.iter().enumerate() {
                                draw_notebook_card(ui, nb, notebooks.len(), state, &mut action, card_w);
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                } else {
                    for nb in filtered {
                        draw_notebook_row(ui, nb, notebooks.len(), state, &mut action);
                        ui.add_space(6.0);
                    }
                }
            });
        });

    if state.show_new_modal {
        let mut open = true;
        egui::Window::new("Create New Notebook")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.label("Notebook Title");
                ui.text_edit_singleline(&mut state.new_title);
                ui.add_space(8.0);

                ui.label("Cover Color");
                ui.horizontal(|ui| {
                    for &c in &NOTEBOOK_COLORS {
                        let col = to_color32(c);
                        let selected = state.new_color == c;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::click());
                        ui.painter().circle_filled(rect.center(), 10.0, col);
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                12.0,
                                Stroke::new(2.0_f32, Color32::WHITE),
                            );
                        }
                        if resp.clicked() {
                            state.new_color = c;
                        }
                    }
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label("Default Paper:");
                    egui::ComboBox::from_id_salt("new_nb_pattern")
                        .selected_text(state.new_pattern.label())
                        .show_ui(ui, |ui| {
                            for p in PaperPattern::ALL {
                                ui.selectable_value(&mut state.new_pattern, p, p.label());
                            }
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Paper Theme:");
                    egui::ComboBox::from_id_salt("new_nb_theme")
                        .selected_text(state.new_theme.label())
                        .show_ui(ui, |ui| {
                            for t in PaperTheme::ALL {
                                ui.selectable_value(&mut state.new_theme, t, t.label());
                            }
                        });
                });

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Create").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                    {
                        let title = if state.new_title.trim().is_empty() {
                            "Untitled Notebook".to_string()
                        } else {
                            state.new_title.trim().to_string()
                        };
                        action = LibraryAction::CreateNotebook {
                            title,
                            color: state.new_color,
                            pattern: state.new_pattern,
                            theme: state.new_theme,
                        };
                        state.show_new_modal = false;
                    }
                    if ui.button("Cancel").clicked() {
                        state.show_new_modal = false;
                    }
                });
            });
        if !open {
            state.show_new_modal = false;
        }
    }

    action
}

fn draw_notebook_card(
    ui: &mut egui::Ui,
    nb: &Notebook,
    total_notebooks: usize,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
    width: f32,
) {
    let cover = to_color32(nb.color);
    let card_bg = ui.visuals().window_fill;
    let border = ui.visuals().widgets.noninteractive.bg_stroke;

    egui::Frame::new()
        .fill(card_bg)
        .stroke(border)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);

            // Book cover preview with colored spine
            let (cover_rect, resp) =
                ui.allocate_exact_size(Vec2::new(width - 24.0, 128.0), egui::Sense::click());
            ui.painter()
                .rect_filled(cover_rect, CornerRadius::same(8), cover.linear_multiply(0.92));
            let spine = egui::Rect::from_min_max(
                cover_rect.min,
                egui::pos2(cover_rect.left() + 18.0, cover_rect.bottom()),
            );
            ui.painter()
                .rect_filled(spine, CornerRadius::same(4), cover.linear_multiply(0.65));

            let first_page = &nb.sections[0].pages[0];
            ui.painter().text(
                cover_rect.center() + Vec2::new(8.0, -8.0),
                egui::Align2::CENTER_CENTER,
                &nb.title,
                egui::FontId::proportional(15.0),
                Color32::WHITE,
            );
            ui.painter().text(
                cover_rect.center() + Vec2::new(8.0, 16.0),
                egui::Align2::CENTER_CENTER,
                first_page.pattern.label(),
                egui::FontId::proportional(11.0),
                Color32::from_white_alpha(200),
            );
            if resp.clicked() {
                *action = LibraryAction::OpenNotebook(nb.id.clone());
            }

            ui.add_space(8.0);
            if state.renaming_id.as_deref() == Some(nb.id.as_str()) {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.rename_buffer)
                            .desired_width(width - 86.0),
                    );
                    if ui.button("Save").clicked() {
                        *action = LibraryAction::RenameNotebook(
                            nb.id.clone(),
                            state.rename_buffer.trim().to_string(),
                        );
                        state.renaming_id = None;
                    }
                });
            } else {
                ui.label(RichText::new(&nb.title).strong().size(14.0));
            }

            ui.label(
                RichText::new(format!(
                    "{} pages • {}",
                    nb.total_pages(),
                    format_timestamp(nb.updated_at)
                ))
                .size(11.0)
                .weak(),
            );

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Open").clicked() {
                    *action = LibraryAction::OpenNotebook(nb.id.clone());
                }
                if ui.button("Rename").clicked() {
                    state.renaming_id = Some(nb.id.clone());
                    state.rename_buffer = nb.title.clone();
                }
                if total_notebooks > 1
                    && ui
                        .button(RichText::new("Delete").color(DANGER))
                        .clicked()
                {
                    *action = LibraryAction::DeleteNotebook(nb.id.clone());
                }
            });
        });
}

fn draw_notebook_row(
    ui: &mut egui::Ui,
    nb: &Notebook,
    total_notebooks: usize,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
) {
    let cover = to_color32(nb.color);
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (swatch, _) = ui.allocate_exact_size(Vec2::new(10.0, 28.0), egui::Sense::hover());
                ui.painter().rect_filled(swatch, CornerRadius::same(3), cover);

                if state.renaming_id.as_deref() == Some(nb.id.as_str()) {
                    ui.text_edit_singleline(&mut state.rename_buffer);
                    if ui.button("Save").clicked() {
                        *action = LibraryAction::RenameNotebook(
                            nb.id.clone(),
                            state.rename_buffer.trim().to_string(),
                        );
                        state.renaming_id = None;
                    }
                } else if ui.link(RichText::new(&nb.title).strong().size(14.0)).clicked() {
                    *action = LibraryAction::OpenNotebook(nb.id.clone());
                }

                ui.label(
                    RichText::new(format!(
                        "{} sections • {} pages • {}",
                        nb.sections.len(),
                        nb.total_pages(),
                        format_timestamp(nb.updated_at)
                    ))
                    .size(12.0)
                    .weak(),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if total_notebooks > 1
                        && ui.button(RichText::new("Delete").color(DANGER)).clicked()
                    {
                        *action = LibraryAction::DeleteNotebook(nb.id.clone());
                    }
                    if ui.button("Rename").clicked() {
                        state.renaming_id = Some(nb.id.clone());
                        state.rename_buffer = nb.title.clone();
                    }
                    if ui.button("Open").clicked() {
                        *action = LibraryAction::OpenNotebook(nb.id.clone());
                    }
                });
            });
        });
}
