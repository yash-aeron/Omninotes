use std::collections::{BTreeMap, BTreeSet, HashSet};

use eframe::egui::{self, Color32, CornerRadius, Key, Margin, RichText, Sense, Stroke, Vec2};

use crate::model::{format_ts_short, now_ms, page_match_snippet, Notebook, PaperPattern, PaperTheme, UiTheme};
use crate::ui::icons::{paint_tool_icon, ToolIcon};
use crate::ui::theme::{
    accent_for, accent_soft_for, muted_text_for, serif_font, to_color32, ACCENT, DANGER,
    NOTEBOOK_COLORS, SUCCESS, WARN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibrarySortOrder {
    #[default]
    RecentlyUpdated,
    NameAsc,
    MostPages,
}

impl LibrarySortOrder {
    pub fn label(self) -> &'static str {
        match self {
            LibrarySortOrder::RecentlyUpdated => "Recently Updated",
            LibrarySortOrder::NameAsc => "Name (A–Z)",
            LibrarySortOrder::MostPages => "Most Pages",
        }
    }
}

pub struct LibraryUiState {
    pub search_query: String,
    pub focus_search: bool,
    pub selected_folder: String,
    pub selected_tag: Option<String>,
    pub sort_order: LibrarySortOrder,
    pub grid_view: bool,
    pub show_new_modal: bool,
    pub new_title: String,
    pub new_folder: String,
    pub new_color: [u8; 4],
    pub new_pattern: PaperPattern,
    pub new_theme: PaperTheme,
    pub props_notebook_id: Option<String>,
    pub props_folder: String,
    pub props_color: [u8; 4],
    pub renaming_id: Option<String>,
    pub rename_buffer: String,
}

impl Default for LibraryUiState {
    fn default() -> Self {
        Self {
            search_query: String::new(),
            focus_search: false,
            selected_folder: "All".to_string(),
            selected_tag: None,
            sort_order: LibrarySortOrder::RecentlyUpdated,
            grid_view: true,
            show_new_modal: false,
            new_title: String::new(),
            new_folder: "General".to_string(),
            new_color: NOTEBOOK_COLORS[0],
            new_pattern: PaperPattern::Ruled,
            new_theme: PaperTheme::Ivory,
            props_notebook_id: None,
            props_folder: "General".to_string(),
            props_color: NOTEBOOK_COLORS[0],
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
    UpdateNotebookMeta {
        id: String,
        folder: String,
        color: [u8; 4],
    },
    DeleteNotebook(String),
    PromptLockNotebook(String),
    RemoveNotebookLock(String),
    ImportPdfAsNotebook,
    BackupWorkspace,
    RestoreWorkspace,
    ToggleUiTheme,
}

pub fn sort_notebooks(items: &mut [&Notebook], order: LibrarySortOrder) {
    match order {
        LibrarySortOrder::RecentlyUpdated => {
            items.sort_by_key(|a| std::cmp::Reverse(a.updated_at));
        }
        LibrarySortOrder::NameAsc => {
            items.sort_by_key(|a| a.title.to_lowercase());
        }
        LibrarySortOrder::MostPages => {
            items.sort_by(|a, b| {
                b.total_pages()
                    .cmp(&a.total_pages())
                    .then_with(|| b.updated_at.cmp(&a.updated_at))
            });
        }
    }
}

fn notebook_has_pdf(nb: &Notebook) -> bool {
    nb.sections
        .iter()
        .any(|s| s.pages.iter().any(|p| p.pdf_backing.is_some()))
}

fn notebook_due_cards(nb: &Notebook, now: i64) -> usize {
    nb.flashcards.iter().filter(|c| c.is_due(now)).count()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() > max_chars {
        let mut s: String = text.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    } else {
        text.to_string()
    }
}

fn draw_mini_book(ui: &mut egui::Ui, rect: egui::Rect, cover: Color32) {
    let page_edge = rect.translate(Vec2::new(2.0, 2.0));
    ui.painter().rect_filled(
        page_edge,
        CornerRadius::same(3),
        Color32::from_rgb(255, 252, 240),
    );
    ui.painter().rect_filled(rect, CornerRadius::same(3), cover);
    let spine = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.left() + 6.0, rect.bottom()),
    );
    ui.painter()
        .rect_filled(spine, CornerRadius::same(2), cover.linear_multiply(0.7));
    let plate = egui::Rect::from_center_size(
        rect.center() + Vec2::new(3.0, -2.0),
        Vec2::new((rect.width() - 12.0).max(8.0), 10.0),
    );
    ui.painter().rect_filled(
        plate,
        CornerRadius::same(1),
        Color32::from_rgb(255, 252, 240),
    );
}

fn draw_cover_preview(ui: &mut egui::Ui, rect: egui::Rect, title: &str, subtitle: &str, cover: Color32, hairline: Color32) {
    // Soft layered drop shadow behind the book
    ui.painter().rect_filled(
        rect.translate(Vec2::new(5.0, 7.0)),
        CornerRadius::same(8),
        Color32::from_black_alpha(30),
    );
    // Warm archival paper block peeking out on right/bottom edges
    let pages_rect = rect.translate(Vec2::new(4.0, 4.0));
    ui.painter().rect_filled(
        pages_rect,
        CornerRadius::same(7),
        Color32::from_rgb(250, 246, 232),
    );
    ui.painter().rect_stroke(
        pages_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, hairline),
        egui::StrokeKind::Inside,
    );

    // Cloth-bound cover body
    ui.painter().rect_filled(rect, CornerRadius::same(7), cover);
    // Subtle top sheen highlight
    let sheen = egui::Rect::from_min_max(
        rect.min + Vec2::new(18.0, 1.0),
        egui::pos2(rect.right() - 2.0, rect.top() + 3.0),
    );
    ui.painter().rect_filled(
        sheen,
        CornerRadius::same(2),
        Color32::from_white_alpha(28),
    );
    // Embossed book spine
    let spine = egui::Rect::from_min_max(
        rect.min,
        egui::pos2(rect.left() + 20.0, rect.bottom()),
    );
    ui.painter()
        .rect_filled(spine, CornerRadius::same(5), cover.linear_multiply(0.70));
    // Dual-line binding groove
    let gx = rect.left() + 21.0;
    ui.painter().line_segment(
        [egui::pos2(gx, rect.top() + 3.0), egui::pos2(gx, rect.bottom() - 3.0)],
        Stroke::new(1.0_f32, Color32::from_black_alpha(52)),
    );
    ui.painter().line_segment(
        [egui::pos2(gx + 2.0, rect.top() + 3.0), egui::pos2(gx + 2.0, rect.bottom() - 3.0)],
        Stroke::new(0.8_f32, Color32::from_white_alpha(24)),
    );
    // Subtle elastic band near right edge
    let bx = rect.right() - 16.0;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(egui::pos2(bx, rect.top()), egui::pos2(bx + 5.0, rect.bottom())),
        CornerRadius::ZERO,
        Color32::from_black_alpha(32),
    );

    // Double-bordered cream archival label plate
    let plate_w = (rect.width() - 68.0).max(110.0);
    let plate_rect = egui::Rect::from_center_size(
        rect.center() + Vec2::new(6.0, -3.0),
        Vec2::new(plate_w, 72.0),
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
    ui.painter().rect_stroke(
        plate_rect.shrink(3.5),
        CornerRadius::same(2),
        Stroke::new(0.6_f32, Color32::from_rgb(220, 218, 206)),
        egui::StrokeKind::Inside,
    );

    let max_title_chars = ((plate_w - 16.0) / 7.2).max(12.0) as usize;
    let display_title = truncate_chars(title, max_title_chars);
    let display_sub = truncate_chars(subtitle, max_title_chars + 8);

    ui.painter().text(
        plate_rect.center() + Vec2::new(0.0, -9.0),
        egui::Align2::CENTER_CENTER,
        display_title,
        serif_font(15.0),
        Color32::from_rgb(16, 15, 15),
    );
    ui.painter().text(
        plate_rect.center() + Vec2::new(0.0, 13.0),
        egui::Align2::CENTER_CENTER,
        display_sub,
        egui::FontId::proportional(10.5),
        Color32::from_rgb(111, 110, 105),
    );
}

fn draw_badge_pill(painter: &egui::Painter, right_top: egui::Pos2, label: &str, bg: Color32, fg: Color32) -> f32 {
    let w = (label.len() as f32 * 6.2 + 12.0).max(30.0);
    let r = egui::Rect::from_min_size(egui::pos2(right_top.x - w, right_top.y), Vec2::new(w, 18.0));
    painter.rect_filled(r, CornerRadius::same(9), bg);
    painter.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(9.5),
        fg,
    );
    w + 5.0
}

pub fn show_library_view(
    ctx: &egui::Context,
    notebooks: &[Notebook],
    unlocked_ids: &HashSet<String>,
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
) -> LibraryAction {
    let mut action = LibraryAction::None;
    let now = now_ms();
    let accent = accent_for(ui_theme);
    let muted = muted_text_for(ui_theme);

    egui::TopBottomPanel::top("library_header")
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::symmetric(28, 14)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                paint_tool_icon(ui, logo_rect, ToolIcon::AppLogo, 1.0);
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Omninotes")
                        .font(serif_font(24.0))
                        .color(ui.visuals().text_color()),
                );
                ui.add_space(8.0);
                let count_label = if notebooks.len() == 1 {
                    "1 notebook".to_string()
                } else {
                    format!("{} notebooks", notebooks.len())
                };
                ui.label(RichText::new(count_label).size(12.5).color(muted));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let create_btn = egui::Button::new(
                        RichText::new("+ New Notebook").color(Color32::WHITE).strong(),
                    )
                    .fill(accent)
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(124.0, 30.0));
                    if ui
                        .add(create_btn)
                        .on_hover_text("Create a new cloth-bound notebook")
                        .clicked()
                    {
                        state.new_title = "New Notebook".to_string();
                        state.new_folder = if state.selected_folder == "All" {
                            "General".to_string()
                        } else {
                            state.selected_folder.clone()
                        };
                        state.show_new_modal = true;
                    }
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    if ui
                        .add(egui::Button::new("Import PDF").frame(false))
                        .on_hover_text("Import a PDF document as a new notebook (or drag & drop a .pdf here)")
                        .clicked()
                    {
                        action = LibraryAction::ImportPdfAsNotebook;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(egui::Button::new("Backup").frame(false))
                        .on_hover_text("Export workspace JSON backup")
                        .clicked()
                    {
                        action = LibraryAction::BackupWorkspace;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(egui::Button::new("Restore").frame(false))
                        .on_hover_text("Restore workspace from a JSON backup")
                        .clicked()
                    {
                        action = LibraryAction::RestoreWorkspace;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new(if ui_theme == UiTheme::Light {
                                "Ink Theme"
                            } else {
                                "Paper Theme"
                            })
                            .frame(false),
                        )
                        .on_hover_text("Switch between Paper Light and Ink Dark")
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
                .inner_margin(Margin::symmetric(28, 20)),
        )
        .show(ctx, |ui| {
            // Search capsule + Sort + View switcher bar
            ui.horizontal(|ui| {
                let search_w = (ui.available_width() - 330.0).clamp(220.0, 460.0);
                egui::Frame::new()
                    .fill(ui.visuals().window_fill)
                    .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                    .corner_radius(CornerRadius::same(18))
                    .inner_margin(Margin::symmetric(12, 5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Paint a crisp vector magnifying glass (avoids Windows missing-glyph tofu box).
                            let (icon_r, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            let c = icon_r.center() + Vec2::new(-1.0, -1.0);
                            ui.painter().circle_stroke(c, 4.2, Stroke::new(1.4_f32, muted));
                            ui.painter().line_segment(
                                [c + Vec2::new(3.0, 3.0), c + Vec2::new(6.0, 6.0)],
                                Stroke::new(1.5_f32, muted),
                            );
                            let search_resp = ui.add(
                                egui::TextEdit::singleline(&mut state.search_query)
                                    .frame(false)
                                    .hint_text("Search notebooks, folders, #tags, or PDF text...")
                                    .desired_width((search_w - 52.0).max(120.0)),
                            );
                            if state.focus_search {
                                search_resp.request_focus();
                                state.focus_search = false;
                            }
                            if !state.search_query.is_empty()
                                && ui
                                    .add(
                                        egui::Button::new(RichText::new("×").size(12.5).color(muted))
                                            .frame(false),
                                    )
                                    .on_hover_text("Clear search")
                                    .clicked()
                            {
                                state.search_query.clear();
                            }
                        });
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // Segmented Grid | List pill
                    egui::Frame::new()
                        .fill(ui.visuals().window_fill)
                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("List").size(11.5).color(if !state.grid_view {
                                                accent
                                            } else {
                                                muted
                                            }),
                                        )
                                        .fill(if !state.grid_view {
                                            accent_soft_for(ui_theme)
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(CornerRadius::same(6)),
                                    )
                                    .clicked()
                                {
                                    state.grid_view = false;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Grid").size(11.5).color(if state.grid_view {
                                                accent
                                            } else {
                                                muted
                                            }),
                                        )
                                        .fill(if state.grid_view {
                                            accent_soft_for(ui_theme)
                                        } else {
                                            Color32::TRANSPARENT
                                        })
                                        .corner_radius(CornerRadius::same(6)),
                                    )
                                    .clicked()
                                {
                                    state.grid_view = true;
                                }
                            });
                        });

                    ui.add_space(6.0);
                    egui::ComboBox::from_id_salt("library_sort_order")
                        .selected_text(RichText::new(state.sort_order.label()).size(11.5))
                        .width(138.0)
                        .show_ui(ui, |ui| {
                            for ord in [
                                LibrarySortOrder::RecentlyUpdated,
                                LibrarySortOrder::NameAsc,
                                LibrarySortOrder::MostPages,
                            ] {
                                ui.selectable_value(&mut state.sort_order, ord, ord.label());
                            }
                        });
                });
            });

            // Folder underline tabs with counts
            let mut folder_counts: BTreeMap<String, usize> = BTreeMap::new();
            let mut all_tags: BTreeSet<String> = BTreeSet::new();
            for nb in notebooks {
                *folder_counts.entry(nb.folder.clone()).or_insert(0) += 1;
                if !nb.is_locked() || unlocked_ids.contains(&nb.id) {
                    for sec in &nb.sections {
                        for p in &sec.pages {
                            for t in &p.tags {
                                if !t.trim().is_empty() {
                                    all_tags.insert(t.trim().to_string());
                                }
                            }
                        }
                    }
                }
            }
            if state.selected_folder != "All" && !folder_counts.contains_key(&state.selected_folder) {
                state.selected_folder = "All".to_string();
            }
            if let Some(ref sel_tag) = state.selected_tag {
                if !all_tags.contains(sel_tag) {
                    state.selected_tag = None;
                }
            }

            ui.add_space(14.0);
            ui.horizontal_wrapped(|ui| {
                let mut draw_tab = |label: String, selected: bool| -> bool {
                    let fg = if selected {
                        ui.visuals().text_color()
                    } else {
                        muted
                    };
                    let resp = ui.add(
                        egui::Button::new(RichText::new(label).size(13.0).color(fg).strong())
                            .frame(false),
                    );
                    if selected {
                        let y = resp.rect.bottom() + 2.0;
                        ui.painter().line_segment(
                            [
                                egui::pos2(resp.rect.left() + 2.0, y),
                                egui::pos2(resp.rect.right() - 2.0, y),
                            ],
                            Stroke::new(2.0_f32, accent),
                        );
                    }
                    resp.clicked()
                };

                if draw_tab(format!("All ({})", notebooks.len()), state.selected_folder == "All") {
                    state.selected_folder = "All".to_string();
                }
                for (folder, count) in folder_counts {
                    let selected = state.selected_folder == folder;
                    if draw_tab(format!("{folder} ({count})"), selected) {
                        state.selected_folder = folder;
                    }
                }
            });
            ui.separator();

            // Optional `#tag` filter chips row when tags exist across unlocked notebooks
            if !all_tags.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Tags:").size(11.0).color(muted));
                    for tag in &all_tags {
                        let selected = state.selected_tag.as_deref() == Some(tag.as_str());
                        let chip = egui::Button::new(
                            RichText::new(format!("#{tag}"))
                                .size(11.0)
                                .color(if selected { Color32::WHITE } else { accent }),
                        )
                        .fill(if selected {
                            accent
                        } else {
                            accent_soft_for(ui_theme)
                        })
                        .corner_radius(CornerRadius::same(12));
                        if ui.add(chip).clicked() {
                            if selected {
                                state.selected_tag = None;
                            } else {
                                state.selected_tag = Some(tag.clone());
                            }
                        }
                    }
                });
            }

            ui.add_space(14.0);

            let q = state.search_query.trim().to_lowercase();

            egui::ScrollArea::vertical().show(ui, |ui| {
                if !q.is_empty() {
                    ui.label(RichText::new("Matching Pages").strong().size(13.5));
                    ui.add_space(6.0);
                    let mut hit_count = 0usize;
                    for nb in notebooks {
                        if nb.is_locked() && !unlocked_ids.contains(&nb.id) {
                            continue;
                        }
                        for sec in &nb.sections {
                            for (p_idx, page) in sec.pages.iter().enumerate() {
                                if let Some((badge, snip)) = page_match_snippet(page, &q) {
                                    hit_count += 1;
                                    if hit_count <= 40 {
                                        egui::Frame::new()
                                            .fill(ui.visuals().window_fill)
                                            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::symmetric(10, 6))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!("[{badge}]"))
                                                            .size(10.5)
                                                            .strong()
                                                            .color(accent),
                                                    );
                                                    if ui
                                                        .link(
                                                            RichText::new(format!(
                                                                "{} / {} — {}",
                                                                nb.title, sec.title, page.title
                                                            ))
                                                            .strong()
                                                            .size(12.5),
                                                        )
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
                                                ui.label(RichText::new(snip).size(11.5).weak());
                                            });
                                        ui.add_space(4.0);
                                    }
                                }
                            }
                        }
                    }
                    if hit_count == 0 {
                        ui.label(RichText::new("No matching pages found.").weak());
                    }
                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(14.0);
                }

                let mut filtered: Vec<&Notebook> = notebooks
                    .iter()
                    .filter(|nb| {
                        let folder_ok = state.selected_folder == "All"
                            || nb.folder == state.selected_folder;
                        let tag_ok = match state.selected_tag {
                            None => true,
                            Some(ref sel_t) => {
                                (!nb.is_locked() || unlocked_ids.contains(&nb.id))
                                    && nb.sections.iter().any(|s| {
                                        s.pages
                                            .iter()
                                            .any(|p| p.tags.iter().any(|t| t == sel_t))
                                    })
                            }
                        };
                        let query_ok = q.is_empty()
                            || nb.title.to_lowercase().contains(&q)
                            || nb.folder.to_lowercase().contains(&q);
                        folder_ok && tag_ok && query_ok
                    })
                    .collect();
                sort_notebooks(&mut filtered, state.sort_order);

                if filtered.is_empty() {
                    ui.add_space(48.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No notebooks match your filter")
                                .font(serif_font(18.0))
                                .color(ui.visuals().text_color()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Try clearing the search/tag filter, or create a new notebook.")
                                .color(muted)
                                .size(12.5),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            if (!state.search_query.is_empty() || state.selected_tag.is_some())
                                && ui.button("Clear Filters").clicked()
                            {
                                state.search_query.clear();
                                state.selected_tag = None;
                                state.selected_folder = "All".to_string();
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+ New Notebook").color(Color32::WHITE),
                                    )
                                    .fill(accent),
                                )
                                .clicked()
                            {
                                state.new_title = "New Notebook".to_string();
                                state.show_new_modal = true;
                            }
                        });
                    });
                } else if state.grid_view {
                    let avail_w = ui.available_width();
                    let card_w = 248.0_f32;
                    let cols = ((avail_w / (card_w + 22.0)).floor() as usize).max(1);

                    egui::Grid::new("notebook_shelf_grid")
                        .spacing(Vec2::new(22.0, 24.0))
                        .show(ui, |ui| {
                            let mut idx = 0usize;
                            for nb in &filtered {
                                draw_notebook_card(
                                    ui,
                                    nb,
                                    notebooks.len(),
                                    unlocked_ids.contains(&nb.id),
                                    now,
                                    ui_theme,
                                    state,
                                    &mut action,
                                    card_w,
                                );
                                idx += 1;
                                if idx.is_multiple_of(cols) {
                                    ui.end_row();
                                }
                            }
                            // Subtle dashed quick-create card at the end of the shelf
                            if q.is_empty() && state.selected_tag.is_none() {
                                draw_new_notebook_slot(ui, card_w, muted, accent, ui_theme, state);
                            }
                        });
                } else {
                    for nb in filtered {
                        draw_notebook_row(
                            ui,
                            nb,
                            notebooks.len(),
                            unlocked_ids.contains(&nb.id),
                            now,
                            ui_theme,
                            state,
                            &mut action,
                        );
                        ui.add_space(7.0);
                    }
                }
            });
        });

    // Create New Notebook Modal with live cover preview + Enter submit
    if state.show_new_modal {
        let mut open = true;
        egui::Window::new("Create New Notebook")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(400.0);
                let prev_w = 240.0_f32;
                let (prev_row, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 140.0), Sense::hover());
                let prev_rect = egui::Rect::from_center_size(
                    prev_row.center(),
                    Vec2::new(prev_w, 136.0),
                );
                let prev_title = if state.new_title.trim().is_empty() {
                    "Untitled Notebook"
                } else {
                    state.new_title.trim()
                };
                let prev_sub = format!("{} • {}", state.new_folder.trim(), state.new_pattern.label());
                draw_cover_preview(
                    ui,
                    prev_rect,
                    prev_title,
                    &prev_sub,
                    to_color32(state.new_color),
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                );
                ui.add_space(10.0);

                ui.label("Notebook Title");
                ui.add(egui::TextEdit::singleline(&mut state.new_title).desired_width(f32::INFINITY));
                ui.add_space(6.0);

                ui.label("Folder / Category");
                ui.add(egui::TextEdit::singleline(&mut state.new_folder).desired_width(f32::INFINITY));
                ui.add_space(8.0);

                ui.label("Cover Color");
                ui.horizontal(|ui| {
                    for &c in &NOTEBOOK_COLORS {
                        let col = to_color32(c);
                        let selected = state.new_color == c;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        ui.painter().circle_filled(rect.center(), 10.5, col);
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                12.5,
                                Stroke::new(2.0_f32, ui.visuals().text_color()),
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
                let enter_create = !ctx.memory(|m| m.any_popup_open())
                    && ctx.input(|i| i.key_pressed(Key::Enter));
                if ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.memory(|m| m.any_popup_open()) {
                    state.show_new_modal = false;
                }
                ui.horizontal(|ui| {
                    if enter_create
                        || ui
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

    // Notebook Properties Modal (edit folder & cover color after creation)
    if let Some(ref props_id) = state.props_notebook_id.clone() {
        let nb_title = notebooks
            .iter()
            .find(|n| &n.id == props_id)
            .map(|n| n.title.clone())
            .unwrap_or_else(|| "Notebook".to_string());
        let mut open = true;
        egui::Window::new(format!("Properties — {nb_title}"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(360.0);
                let (prev_row, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 134.0), Sense::hover());
                let prev_rect = egui::Rect::from_center_size(
                    prev_row.center(),
                    Vec2::new(236.0, 130.0),
                );
                draw_cover_preview(
                    ui,
                    prev_rect,
                    &nb_title,
                    state.props_folder.trim(),
                    to_color32(state.props_color),
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                );
                ui.add_space(10.0);
                ui.label("Folder / Category");
                ui.add(egui::TextEdit::singleline(&mut state.props_folder).desired_width(f32::INFINITY));
                ui.add_space(8.0);
                ui.label("Cover Color");
                ui.horizontal(|ui| {
                    for &c in &NOTEBOOK_COLORS {
                        let col = to_color32(c);
                        let selected = state.props_color == c;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        ui.painter().circle_filled(rect.center(), 10.5, col);
                        if selected {
                            ui.painter().circle_stroke(
                                rect.center(),
                                12.5,
                                Stroke::new(2.0_f32, ui.visuals().text_color()),
                            );
                        }
                        if resp.clicked() {
                            state.props_color = c;
                        }
                    }
                });
                ui.add_space(12.0);
                let enter_save = ctx.input(|i| i.key_pressed(Key::Enter));
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    state.props_notebook_id = None;
                }
                ui.horizontal(|ui| {
                    if enter_save
                        || ui
                            .add(
                                egui::Button::new(RichText::new("Save").color(Color32::WHITE))
                                    .fill(ACCENT),
                            )
                            .clicked()
                    {
                        let folder = if state.props_folder.trim().is_empty() {
                            "General".to_string()
                        } else {
                            state.props_folder.trim().to_string()
                        };
                        action = LibraryAction::UpdateNotebookMeta {
                            id: props_id.clone(),
                            folder,
                            color: state.props_color,
                        };
                        state.props_notebook_id = None;
                    }
                    if ui.button("Cancel").clicked() {
                        state.props_notebook_id = None;
                    }
                });
            });
        if !open {
            state.props_notebook_id = None;
        }
    }

    action
}

fn draw_new_notebook_slot(
    ui: &mut egui::Ui,
    width: f32,
    muted: Color32,
    accent: Color32,
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
) {
    ui.vertical(|ui| {
        ui.set_width(width);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width - 6.0, 168.0), Sense::click());
        let bg = if resp.hovered() {
            accent_soft_for(ui_theme)
        } else {
            Color32::from_black_alpha(10)
        };
        let border_col = if resp.hovered() { accent } else { muted };
        ui.painter().rect_filled(rect, CornerRadius::same(7), bg);
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(7),
            Stroke::new(1.2_f32, border_col.linear_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, -10.0),
            egui::Align2::CENTER_CENTER,
            "+ New Notebook",
            serif_font(15.0),
            if resp.hovered() { accent } else { muted },
        );
        ui.painter().text(
            rect.center() + Vec2::new(0.0, 12.0),
            egui::Align2::CENTER_CENTER,
            "Click or drop a .pdf",
            egui::FontId::proportional(11.0),
            muted,
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if resp.clicked() {
            state.new_title = "New Notebook".to_string();
            state.new_folder = if state.selected_folder == "All" {
                "General".to_string()
            } else {
                state.selected_folder.clone()
            };
            state.show_new_modal = true;
        }
    });
}

fn draw_notebook_menu_items(
    ui: &mut egui::Ui,
    nb: &Notebook,
    total_notebooks: usize,
    locked_closed: bool,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
) {
    if ui
        .button(if locked_closed { "Unlock" } else { "Open" })
        .clicked()
    {
        *action = LibraryAction::OpenNotebook(nb.id.clone());
        ui.close_menu();
    }
    if ui.button("Rename").clicked() {
        state.renaming_id = Some(nb.id.clone());
        state.rename_buffer = nb.title.clone();
        ui.close_menu();
    }
    if ui.button("Properties (Color & Folder)").clicked() {
        state.props_notebook_id = Some(nb.id.clone());
        state.props_folder = nb.folder.clone();
        state.props_color = nb.color;
        ui.close_menu();
    }
    if nb.is_locked() {
        if ui.button("Remove Password Lock").clicked() {
            *action = LibraryAction::RemoveNotebookLock(nb.id.clone());
            ui.close_menu();
        }
    } else if ui.button("Password Lock...").clicked() {
        *action = LibraryAction::PromptLockNotebook(nb.id.clone());
        ui.close_menu();
    }
    if total_notebooks > 1 {
        ui.separator();
        if ui.button(RichText::new("Delete").color(DANGER)).clicked() {
            *action = LibraryAction::DeleteNotebook(nb.id.clone());
            ui.close_menu();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_notebook_card(
    ui: &mut egui::Ui,
    nb: &Notebook,
    total_notebooks: usize,
    is_unlocked: bool,
    now: i64,
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
    width: f32,
) {
    let cover = to_color32(nb.color);
    let locked_closed = nb.is_locked() && !is_unlocked;
    let hairline = ui.visuals().widgets.noninteractive.bg_stroke.color;
    let accent = accent_for(ui_theme);

    ui.vertical(|ui| {
        ui.set_width(width);

        let (book_rect, resp) =
            ui.allocate_exact_size(Vec2::new(width - 6.0, 168.0), Sense::click());

        let subtitle = if locked_closed {
            "Password Protected".to_string()
        } else {
            format!("{} • {}", nb.folder, nb.sections[0].pages[0].pattern.label())
        };
        draw_cover_preview(ui, book_rect, &nb.title, &subtitle, cover, hairline);

        // Corner status pills (PDF / Locked / Due cards)
        let mut badge_x = book_rect.right() - 8.0;
        let badge_y = book_rect.top() + 8.0;
        if nb.is_locked() {
            let (lbl, bg) = if is_unlocked { ("OPEN", SUCCESS) } else { ("LOCKED", WARN) };
            badge_x -= draw_badge_pill(ui.painter(), egui::pos2(badge_x, badge_y), lbl, bg, Color32::WHITE);
        }
        if notebook_has_pdf(nb) && !locked_closed {
            badge_x -= draw_badge_pill(
                ui.painter(),
                egui::pos2(badge_x, badge_y),
                "PDF",
                Color32::from_black_alpha(150),
                Color32::WHITE,
            );
        }
        let due = notebook_due_cards(nb, now);
        if due > 0 && !locked_closed {
            draw_badge_pill(
                ui.painter(),
                egui::pos2(badge_x, badge_y),
                &format!("{due} due"),
                accent,
                Color32::WHITE,
            );
        }

        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            ui.painter().rect_stroke(
                book_rect,
                CornerRadius::same(7),
                Stroke::new(2.0_f32, accent),
                egui::StrokeKind::Outside,
            );
        }
        if resp.clicked() {
            *action = LibraryAction::OpenNotebook(nb.id.clone());
        }
        resp.context_menu(|ui| {
            draw_notebook_menu_items(ui, nb, total_notebooks, locked_closed, state, action);
        });

        ui.add_space(10.0);
        if state.renaming_id.as_deref() == Some(nb.id.as_str()) {
            ui.horizontal(|ui| {
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut state.rename_buffer)
                        .desired_width(width - 76.0),
                );
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    state.renaming_id = None;
                } else if (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                    || ui.small_button("Save").clicked()
                {
                    let trimmed = state.rename_buffer.trim().to_string();
                    if !trimmed.is_empty() {
                        *action = LibraryAction::RenameNotebook(nb.id.clone(), trimmed);
                    }
                    state.renaming_id = None;
                }
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(truncate_chars(&nb.title, 22))
                        .strong()
                        .size(14.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button(RichText::new("···").size(13.0).strong(), |ui| {
                        draw_notebook_menu_items(
                            ui,
                            nb,
                            total_notebooks,
                            locked_closed,
                            state,
                            action,
                        );
                    });
                });
            });
        }

        let pages_lbl = if nb.total_pages() == 1 {
            "1 page".to_string()
        } else {
            format!("{} pages", nb.total_pages())
        };
        let cards_lbl = if nb.flashcards.len() == 1 {
            "1 card".to_string()
        } else {
            format!("{} cards", nb.flashcards.len())
        };
        ui.label(
            RichText::new(format!(
                "{pages_lbl} • {cards_lbl} • {}",
                format_ts_short(nb.updated_at)
            ))
            .size(11.0)
            .weak(),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn draw_notebook_row(
    ui: &mut egui::Ui,
    nb: &Notebook,
    total_notebooks: usize,
    is_unlocked: bool,
    now: i64,
    ui_theme: UiTheme,
    state: &mut LibraryUiState,
    action: &mut LibraryAction,
) {
    let cover = to_color32(nb.color);
    let locked_closed = nb.is_locked() && !is_unlocked;
    let accent = accent_for(ui_theme);
    let due = notebook_due_cards(nb, now);

    let frame_resp = egui::Frame::new()
        .fill(ui.visuals().window_fill)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (thumb, _) =
                    ui.allocate_exact_size(Vec2::new(26.0, 34.0), Sense::hover());
                draw_mini_book(ui, thumb, cover);
                ui.add_space(6.0);

                if state.renaming_id.as_deref() == Some(nb.id.as_str()) {
                    let edit = ui.text_edit_singleline(&mut state.rename_buffer);
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        state.renaming_id = None;
                    } else if (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        || ui.button("Save").clicked()
                    {
                        let trimmed = state.rename_buffer.trim().to_string();
                        if !trimmed.is_empty() {
                            *action = LibraryAction::RenameNotebook(nb.id.clone(), trimmed);
                        }
                        state.renaming_id = None;
                    }
                } else if ui.link(RichText::new(&nb.title).strong().size(14.0)).clicked() {
                    *action = LibraryAction::OpenNotebook(nb.id.clone());
                }

                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(accent_soft_for(ui_theme))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(6, 1))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&nb.folder).size(10.5).color(accent));
                    });
                if notebook_has_pdf(nb) && !locked_closed {
                    ui.label(RichText::new("PDF").size(10.0).strong().weak());
                }
                if nb.is_locked() {
                    let (lbl, col) = if is_unlocked {
                        ("Unlocked", SUCCESS)
                    } else {
                        ("Locked", WARN)
                    };
                    ui.label(RichText::new(lbl).size(10.5).color(col).strong());
                }
                if due > 0 && !locked_closed {
                    ui.label(RichText::new(format!("{due} due")).size(10.5).color(accent).strong());
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button(RichText::new("···").size(13.0).strong(), |ui| {
                        draw_notebook_menu_items(
                            ui,
                            nb,
                            total_notebooks,
                            locked_closed,
                            state,
                            action,
                        );
                    });
                    ui.add_space(6.0);
                    let pages_lbl = if nb.total_pages() == 1 {
                        "1 page".to_string()
                    } else {
                        format!("{} pages", nb.total_pages())
                    };
                    ui.label(
                        RichText::new(format!(
                            "{pages_lbl} • {}",
                            format_ts_short(nb.updated_at)
                        ))
                        .size(11.5)
                        .weak(),
                    );
                });
            });
        });

    frame_resp.response.context_menu(|ui| {
        draw_notebook_menu_items(ui, nb, total_notebooks, locked_closed, state, action);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_notebooks_supports_recent_name_and_pages() {
        let mut a = Notebook::new("Zebra", NOTEBOOK_COLORS[0], PaperPattern::Blank, PaperTheme::White);
        a.updated_at = 100;
        let mut b = Notebook::new("Alpha", NOTEBOOK_COLORS[1], PaperPattern::Blank, PaperTheme::White);
        b.updated_at = 300;
        b.sections[0].pages.push(crate::model::Page::new("P2", PaperPattern::Blank, PaperTheme::White));
        let mut c = Notebook::new("Middle", NOTEBOOK_COLORS[2], PaperPattern::Blank, PaperTheme::White);
        c.updated_at = 200;

        let mut list = vec![&a, &b, &c];
        sort_notebooks(&mut list, LibrarySortOrder::RecentlyUpdated);
        assert_eq!(list[0].title, "Alpha");
        assert_eq!(list[1].title, "Middle");

        sort_notebooks(&mut list, LibrarySortOrder::NameAsc);
        assert_eq!(list[0].title, "Alpha");
        assert_eq!(list[2].title, "Zebra");

        sort_notebooks(&mut list, LibrarySortOrder::MostPages);
        assert_eq!(list[0].title, "Alpha");
    }
}
