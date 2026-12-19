use std::collections::BTreeSet;

use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};

use crate::model::{format_ts_short, Notebook, PaperPattern, PaperTheme, UiTheme};
use crate::ui::icons::{paint_tool_icon, ToolIcon};
use crate::ui::theme::{
    accent_for, muted_text_for, serif_font, to_color32, ACCENT, DANGER, NOTEBOOK_COLORS, SUCCESS,
    WARN,
};

pub struct LibraryUiState {
    pub search_query: String,
    pub selected_folder: String,
    pub grid_view: bool,
    pub show_new_modal: bool,
    pub new_title: String,
    pub new_folder: String,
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
            selected_folder: "All".to_string(),
            grid_view: true,
            show_new_modal: false,
            new_title: String::new(),
            new_folder: "General".to_string(),
            new_color: NOTEBOOK_COLORS[0],
            new_pattern: PaperPattern::Ruled,
            new_theme: PaperTheme::Ivory,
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
        folder: String,
        color: [u8; 4],
        pattern: PaperPattern,
        theme: PaperTheme,
    },
    RenameNotebook(String, String),
    DeleteNotebook(String),
    PromptLockNotebook(String),
    RemoveNotebookLock(String),
    ImportPdfAsNotebook,
    BackupWorkspace,
    RestoreWorkspace,
    ToggleUiTheme,
}

pub fn show_library_view(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    unlocked_ids: &std::collections::HashSet<String>,
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
) -> LibraryAction {
    let mut action = LibraryAction::None;

    egui::TopBottomPanel::top("library_header")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(24, 14)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), egui::Sense::hover());
                paint_tool_icon(ui, logo_rect, ToolIcon::AppLogo, 1.0);
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Omninotes")
                        .font(serif_font(24.0))
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(6.0);
                let count_label = if notebooks.len() == 1 {
                    "1 notebook".to_string()
                } else {
                    format!("{} notebooks", notebooks.len())
                };
                ui.label(
                    RichText::new(count_label)
                        .size(12.5)
                        .color(muted_text_for(ui_theme)),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let create_btn = egui::Button::new(
                        RichText::new("New Notebook").color(Color32::WHITE).strong(),
                    )
                    .fill(accent_for(ui_theme))
                    .corner_radius(CornerRadius::same(6));
                    if ui.add(create_btn).clicked() {
                        state.new_title = "New Notebook".to_string();
                        state.new_folder = if state.selected_folder == "All" {
                            "General".to_string()
                        } else {
                            state.selected_folder.clone()
                        };
                        state.show_new_modal = true;
                    }
                    if ui
                        .add(egui::Button::new("Import PDF").frame(false))
                        .clicked()
                    {
                        action = LibraryAction::ImportPdfAsNotebook;
                    }
                    if ui.add(egui::Button::new("Backup").frame(false)).clicked() {
                        action = LibraryAction::BackupWorkspace;
                    }
                    if ui.add(egui::Button::new("Restore").frame(false)).clicked() {
                        action = LibraryAction::RestoreWorkspace;
                    }
                    if ui
                        .add(
                            egui::Button::new(if ui_theme == UiTheme::Light {
                                "Ink Theme"
                            } else {
                                "Paper Theme"
                            })
                            .frame(false),
                        )
                        .clicked()
                    {
                        action = LibraryAction::ToggleUiTheme;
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
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.search_query)
                        .hint_text("Search notebooks, folders, page titles, #tags, or PDF book text...")
                        .desired_width(420.0),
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

            let mut folders = BTreeSet::new();
            for nb in notebooks {
                folders.insert(nb.folder.clone());
            }
            if state.selected_folder != "All" && !folders.contains(&state.selected_folder) {
                state.selected_folder = "All".to_string();
            }
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                let mut draw_tab = |label: &str, selected: bool| -> bool {
                    let fg = if selected {
                        ui.visuals().text_color()
                    } else {
                        muted_text_for(ui_theme)
                    };
                    let resp = ui.add(
                        egui::Button::new(RichText::new(label).size(13.0).color(fg)).frame(false),
                    );
                    if selected {
                        let y = resp.rect.bottom() + 2.0;
                        ui.painter().line_segment(
                            [egui::pos2(resp.rect.left() + 4.0, y), egui::pos2(resp.rect.right() - 4.0, y)],
                            Stroke::new(2.0_f32, accent_for(ui_theme)),
                        );
                    }
                    resp.clicked()
                };

                if draw_tab("All", state.selected_folder == "All") {
                    state.selected_folder = "All".to_string();
                }
                for folder in folders {
                    if draw_tab(&folder, state.selected_folder == folder) {
                        state.selected_folder = folder;
                    }
                }
            });

            ui.add_space(16.0);

            let q = state.search_query.trim().to_lowercase();

            egui::ScrollArea::vertical().show(ui, |ui| {
                if !q.is_empty() {
                    ui.label(RichText::new("Matching Pages").strong().size(14.0));
                    ui.add_space(6.0);
                    let mut any_hit = false;
                    for nb in notebooks {
                        if nb.is_locked() && !unlocked_ids.contains(&nb.id) {
                            continue;
                        }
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
                    .filter(|nb| {
                        let folder_ok = state.selected_folder == "All"
                            || nb.folder == state.selected_folder;
                        let query_ok = q.is_empty()
                            || nb.title.to_lowercase().contains(&q)
                            || nb.folder.to_lowercase().contains(&q);
                        folder_ok && query_ok
                    })
                    .collect();

                if state.grid_view {
                    let avail_w = ui.available_width();
                    let card_w = 248.0_f32;
                    let cols = ((avail_w / (card_w + 18.0)).floor() as usize).max(1);

                    egui::Grid::new("notebook_shelf_grid")
                        .spacing(Vec2::new(18.0, 18.0))
                        .show(ui, |ui| {
                            for (i, nb) in filtered.iter().enumerate() {
                                draw_notebook_card(
                                    ui,
                                    nb,
                                    notebooks.len(),
                                    unlocked_ids.contains(&nb.id),
                                    state,
                                    &mut action,
                                    card_w,
                                );
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                } else {
                    for nb in filtered {
                        draw_notebook_row(
                            ui,
                            nb,
                            notebooks.len(),
                            unlocked_ids.contains(&nb.id),
                            state,
                            &mut action,
                        );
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
                ui.set_min_width(370.0);
                ui.label("Notebook Title");
                ui.text_edit_singleline(&mut state.new_title);
                ui.add_space(6.0);

                ui.label("Folder / Category");
                ui.text_edit_singleline(&mut state.new_folder);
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
                        let folder = if state.new_folder.trim().is_empty() {
                            "General".to_string()
                        } else {
                            state.new_folder.trim().to_string()
                        };
                        action = LibraryAction::CreateNotebook {
                            title,
                            folder,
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
    is_unlocked: bool,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
    width: f32,
) {
    let cover = to_color32(nb.color);
    let locked_closed = nb.is_locked() && !is_unlocked;
    let hairline = ui.visuals().widgets.noninteractive.bg_stroke.color;

    ui.vertical(|ui| {
        ui.set_width(width);

        let (book_rect, resp) =
            ui.allocate_exact_size(Vec2::new(width - 6.0, 168.0), egui::Sense::click());

        // Warm archival paper block peeking from under the cloth cover
        let pages_rect = book_rect.translate(Vec2::new(4.0, 4.0));
        ui.painter().rect_filled(
            pages_rect,
            CornerRadius::same(7),
            Color32::from_rgb(255, 252, 240),
        );
        ui.painter().rect_stroke(
            pages_rect,
            CornerRadius::same(7),
            Stroke::new(1.0_f32, hairline),
            egui::StrokeKind::Inside,
        );

        // Soft cast shadow + cloth-bound cover
        ui.painter().rect_filled(
            book_rect,
            CornerRadius::same(7),
            cover.linear_multiply(0.95),
        );
        let spine = egui::Rect::from_min_max(
            book_rect.min,
            egui::pos2(book_rect.left() + 20.0, book_rect.bottom()),
        );
        ui.painter()
            .rect_filled(spine, CornerRadius::same(5), cover.linear_multiply(0.68));
        ui.painter().line_segment(
            [
                egui::pos2(book_rect.left() + 21.0, book_rect.top() + 3.0),
                egui::pos2(book_rect.left() + 21.0, book_rect.bottom() - 3.0),
            ],
            Stroke::new(1.0_f32, Color32::from_black_alpha(45)),
        );

        // Cream paper label plate inset on the book cover
        let plate_rect = egui::Rect::from_center_size(
            book_rect.center() + Vec2::new(9.0, -4.0),
            Vec2::new((width - 66.0).max(110.0), 68.0),
        );
        ui.painter().rect_filled(
            plate_rect,
            CornerRadius::same(4),
            Color32::from_rgb(255, 252, 240),
        );
        ui.painter().rect_stroke(
            plate_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Color32::from_rgb(206, 205, 195)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            plate_rect.center() + Vec2::new(0.0, -9.0),
            egui::Align2::CENTER_CENTER,
            &nb.title,
            serif_font(15.0),
            Color32::from_rgb(16, 15, 15),
        );
        let subtitle = if locked_closed {
            "Password Protected".to_string()
        } else {
            format!("{} • {}", nb.folder, nb.sections[0].pages[0].pattern.label())
        };
        ui.painter().text(
            plate_rect.center() + Vec2::new(0.0, 12.0),
            egui::Align2::CENTER_CENTER,
            subtitle,
            egui::FontId::proportional(10.5),
            Color32::from_rgb(111, 110, 105),
        );

        if resp.hovered() {
            ui.painter().rect_stroke(
                book_rect,
                CornerRadius::same(7),
                Stroke::new(2.0_f32, ACCENT),
                egui::StrokeKind::Outside,
            );
        }
        if resp.clicked() {
            *action = LibraryAction::OpenNotebook(nb.id.clone());
        }

        ui.add_space(10.0);
        if state.renaming_id.as_deref() == Some(nb.id.as_str()) {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.rename_buffer)
                        .desired_width(width - 76.0),
                );
                if ui.small_button("Save").clicked() {
                    *action = LibraryAction::RenameNotebook(
                        nb.id.clone(),
                        state.rename_buffer.trim().to_string(),
                    );
                    state.renaming_id = None;
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&nb.title).strong().size(14.0));
                if nb.is_locked() {
                    let (lbl, col) = if is_unlocked {
                        ("Unlocked", SUCCESS)
                    } else {
                        ("Locked", WARN)
                    };
                    ui.label(RichText::new(lbl).size(10.5).color(col).strong());
                }
            });
        }

        ui.label(
            RichText::new(format!(
                "{} pages • {} cards • {}",
                nb.total_pages(),
                nb.flashcards.len(),
                format_ts_short(nb.updated_at)
            ))
            .size(11.0)
            .weak(),
        );

        ui.add_space(3.0);
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(RichText::new(if locked_closed { "Unlock" } else { "Open" }).size(11.5)).frame(false))
                .clicked()
            {
                *action = LibraryAction::OpenNotebook(nb.id.clone());
            }
            if ui
                .add(egui::Button::new(RichText::new("Rename").size(11.5)).frame(false))
                .clicked()
            {
                state.renaming_id = Some(nb.id.clone());
                state.rename_buffer = nb.title.clone();
            }
            if nb.is_locked() {
                if ui
                    .add(egui::Button::new(RichText::new("Unprotect").size(11.5)).frame(false))
                    .clicked()
                {
                    *action = LibraryAction::RemoveNotebookLock(nb.id.clone());
                }
            } else if ui
                .add(egui::Button::new(RichText::new("Lock").size(11.5)).frame(false))
                .clicked()
            {
                *action = LibraryAction::PromptLockNotebook(nb.id.clone());
            }
            if total_notebooks > 1
                && ui
                    .add(egui::Button::new(RichText::new("Delete").size(11.5).color(DANGER)).frame(false))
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
    is_unlocked: bool,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
) {
    let cover = to_color32(nb.color);
    let locked_closed = nb.is_locked() && !is_unlocked;
    egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (swatch, _) =
                    ui.allocate_exact_size(Vec2::new(10.0, 28.0), egui::Sense::hover());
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
                        "[{}] • {} pages • {}",
                        nb.folder,
                        nb.total_pages(),
                        format_ts_short(nb.updated_at)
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
                    if nb.is_locked() {
                        if ui.button("Unprotect").clicked() {
                            *action = LibraryAction::RemoveNotebookLock(nb.id.clone());
                        }
                    } else if ui.button("Lock").clicked() {
                        *action = LibraryAction::PromptLockNotebook(nb.id.clone());
                    }
                    if ui.button("Rename").clicked() {
                        state.renaming_id = Some(nb.id.clone());
                        state.rename_buffer = nb.title.clone();
                    }
                    if ui
                        .button(if locked_closed { "Unlock" } else { "Open" })
                        .clicked()
                    {
                        *action = LibraryAction::OpenNotebook(nb.id.clone());
                    }
                });
            });
        });
}
