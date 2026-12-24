use eframe::egui::{self, Color32, CornerRadius, Key, Margin, RichText, Stroke, Vec2};

use crate::engine::mcp::{McpExecutionRecord, McpServerConfig, McpToolInfo};
use crate::model::{format_ts_full, page_match_snippet, Notebook, Page, PaperPattern, PaperTheme};
use crate::ui::templates::paint_paper_template;
use crate::ui::theme::{ACCENT, DANGER, SUCCESS};

pub struct CommandEntry {
    pub id: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub shortcut: &'static str,
}

/// Multi-token case-insensitive matching across label, category, and shortcut.
pub fn command_matches(entry: &CommandEntry, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {}",
        entry.label.to_lowercase(),
        entry.category.to_lowercase(),
        entry.shortcut.to_lowercase()
    );
    q.split_whitespace().all(|tok| hay.contains(tok))
}

#[derive(Default)]
pub struct CommandPaletteState {
    pub is_open: bool,
    pub query: String,
    pub selected_idx: usize,
    pub scroll_to_selected: bool,
}

pub fn show_command_palette(
    ctx: &egui::Context,
    commands: &[CommandEntry],
    state: &mut CommandPaletteState,
) -> Option<&'static str> {
    if !state.is_open {
        return None;
    }

    let filtered: Vec<&CommandEntry> = commands
        .iter()
        .filter(|c| command_matches(c, &state.query))
        .collect();

    if state.selected_idx >= filtered.len() {
        state.selected_idx = filtered.len().saturating_sub(1);
    }

    let mut triggered: Option<&'static str> = None;

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.is_open = false;
        return None;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !filtered.is_empty() {
        state.selected_idx = (state.selected_idx + 1) % filtered.len();
        state.scroll_to_selected = true;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && !filtered.is_empty() {
        state.selected_idx = if state.selected_idx == 0 {
            filtered.len() - 1
        } else {
            state.selected_idx - 1
        };
        state.scroll_to_selected = true;
    }
    if ctx.input(|i| i.key_pressed(Key::Enter)) {
        if let Some(cmd) = filtered.get(state.selected_idx) {
            triggered = Some(cmd.id);
            state.is_open = false;
            return triggered;
        }
    }

    let mut open = state.is_open;
    egui::Window::new("Command Palette")
        .open(&mut open)
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 90.0))
        .fixed_size(Vec2::new(520.0, 380.0))
        .show(ctx, |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text("Type a command (e.g., exp pdf, cornell, ai, tape)...")
                    .desired_width(f32::INFINITY),
            );
            if resp.changed() {
                state.selected_idx = 0;
                state.scroll_to_selected = true;
            }
            resp.request_focus();
            ui.separator();

            let scroll_target = state.scroll_to_selected;
            state.scroll_to_selected = false;

            egui::ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                for (i, cmd) in filtered.iter().enumerate() {
                    let selected = i == state.selected_idx;
                    let fill = if selected {
                        ACCENT.linear_multiply(0.24)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let row = egui::Frame::new()
                        .fill(fill)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(cmd.category).size(11.0).weak());
                                ui.label(
                                    RichText::new(cmd.label)
                                        .strong()
                                        .size(12.5)
                                        .color(ui.visuals().text_color()),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if !cmd.shortcut.is_empty() {
                                        ui.label(RichText::new(cmd.shortcut).size(11.0).weak());
                                    }
                                });
                            });
                        });
                    let click_resp = ui.interact(
                        row.response.rect,
                        egui::Id::new(("cmd_row", cmd.id)),
                        egui::Sense::click(),
                    );
                    if click_resp.hovered() {
                        state.selected_idx = i;
                    }
                    if selected && scroll_target {
                        row.response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if click_resp.clicked() {
                        triggered = Some(cmd.id);
                        state.is_open = false;
                    }
                }
                if filtered.is_empty() {
                    ui.add_space(12.0);
                    ui.label(RichText::new("No matching commands.").weak());
                }
            });
        });
    if !open {
        state.is_open = false;
    }

    triggered
}

#[derive(Default)]
pub struct InEditorSearchState {
    pub is_open: bool,
    pub query: String,
    pub selected_idx: usize,
    pub scroll_to_selected: bool,
}

/// Floating `Ctrl+F` in-notebook search across titles, tags, text, code, stickers, notes, and PDF text.
pub fn show_in_editor_search(
    ctx: &egui::Context,
    notebook: &Notebook,
    state: &mut InEditorSearchState,
) -> Option<(String, usize)> {
    if !state.is_open {
        return None;
    }

    let q = state.query.trim().to_lowercase();
    let mut hits: Vec<(String, String, usize, &str, String)> = Vec::new();
    if !q.is_empty() {
        for sec in &notebook.sections {
            for (p_idx, page) in sec.pages.iter().enumerate() {
                if let Some((badge, snip)) = page_match_snippet(page, &q) {
                    hits.push((sec.id.clone(), sec.title.clone(), p_idx, badge, snip));
                    if hits.len() >= 100 {
                        break;
                    }
                }
            }
            if hits.len() >= 100 {
                break;
            }
        }
    }

    if state.selected_idx >= hits.len() {
        state.selected_idx = hits.len().saturating_sub(1);
    }

    let mut jump: Option<(String, usize)> = None;
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.is_open = false;
        return None;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !hits.is_empty() {
        state.selected_idx = (state.selected_idx + 1) % hits.len();
        state.scroll_to_selected = true;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && !hits.is_empty() {
        state.selected_idx = if state.selected_idx == 0 {
            hits.len() - 1
        } else {
            state.selected_idx - 1
        };
        state.scroll_to_selected = true;
    }
    if ctx.input(|i| i.key_pressed(Key::Enter)) {
        if let Some((sec_id, _, p_idx, _, _)) = hits.get(state.selected_idx) {
            jump = Some((sec_id.clone(), *p_idx));
            state.is_open = false;
            return jump;
        }
    }

    let mut open = state.is_open;
    egui::Window::new(format!("Find in {}", notebook.title))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 90.0))
        .fixed_size(Vec2::new(560.0, 380.0))
        .show(ctx, |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text("Search page titles, #tags, text, code, stickers, or PDF text...")
                    .desired_width(f32::INFINITY),
            );
            if resp.changed() {
                state.selected_idx = 0;
                state.scroll_to_selected = true;
            }
            resp.request_focus();
            ui.horizontal(|ui| {
                let msg = if q.is_empty() {
                    "Type to search this notebook".to_string()
                } else if hits.len() >= 100 {
                    "Showing first 100 matches".to_string()
                } else {
                    format!("{} match{}", hits.len(), if hits.len() == 1 { "" } else { "es" })
                };
                ui.label(RichText::new(msg).size(11.0).weak());
            });
            ui.separator();

            let scroll_target = state.scroll_to_selected;
            state.scroll_to_selected = false;

            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for (i, (sec_id, sec_title, p_idx, badge, snip)) in hits.iter().enumerate() {
                    let selected = i == state.selected_idx;
                    let fill = if selected {
                        ACCENT.linear_multiply(0.22)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let row = egui::Frame::new()
                        .fill(fill)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("[{badge}]"))
                                        .size(10.5)
                                        .strong()
                                        .color(ACCENT),
                                );
                                ui.label(
                                    RichText::new(format!("{sec_title} · Page {}", p_idx + 1))
                                        .size(12.0)
                                        .strong(),
                                );
                            });
                            ui.label(RichText::new(snip).size(11.5).weak());
                        });
                    let click_resp = ui.interact(
                        row.response.rect,
                        egui::Id::new(("search_hit", i, *p_idx)),
                        egui::Sense::click(),
                    );
                    if click_resp.hovered() {
                        state.selected_idx = i;
                    }
                    if selected && scroll_target {
                        row.response.scroll_to_me(Some(egui::Align::Center));
                    }
                    if click_resp.clicked() {
                        jump = Some((sec_id.clone(), *p_idx));
                        state.is_open = false;
                    }
                }
                if !q.is_empty() && hits.is_empty() {
                    ui.add_space(16.0);
                    ui.label(RichText::new("No matching pages found.").weak());
                }
            });
        });
    if !open {
        state.is_open = false;
    }
    jump
}

pub fn show_shortcuts_modal(ctx: &egui::Context, is_open: &mut bool) {
    if !*is_open {
        return;
    }
    let mut open = true;
    egui::Window::new("Keyboard Shortcuts")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(680.0)
        .show(ctx, |ui| {
            let draw_group = |ui: &mut egui::Ui, title: &str, items: &[(&str, &str)]| {
                ui.label(RichText::new(title).strong().size(12.5).color(ACCENT));
                ui.add_space(3.0);
                egui::Grid::new(("sc_grid", title))
                    .num_columns(2)
                    .spacing(Vec2::new(14.0, 5.0))
                    .show(ui, |ui| {
                        for (k, desc) in items {
                            ui.label(RichText::new(*k).monospace().size(11.5).strong());
                            ui.label(RichText::new(*desc).size(11.5));
                            ui.end_row();
                        }
                    });
                ui.add_space(12.0);
            };

            ui.spacing_mut().item_spacing.x = 28.0;
            ui.columns(2, |cols| {
                draw_group(
                    &mut cols[0],
                    "Tools & Ink",
                    &[
                        ("1 – 5", "Ballpoint / Fountain / Callig. / Brush / Highlighter"),
                        ("6 or E", "Toggle Eraser <-> last pen"),
                        ("7", "Toggle Lasso <-> last pen"),
                        ("8", "Shape tool (hold Shift to constrain)"),
                        ("P / H / T / L", "Pen / Hand / Study Tape / Laser"),
                        ("R", "Toggle Straightedge Ruler"),
                        ("[ / ]", "Decrease / increase tool size"),
                        ("Ctrl+Shift+M", "Precision Zoom Box"),
                    ],
                );
                draw_group(
                    &mut cols[0],
                    "Selection & Editing",
                    &[
                        ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                        ("Ctrl+C / X / V", "Copy / Cut / Paste (images, text, ink)"),
                        ("Ctrl+D", "Duplicate selection (or page)"),
                        ("Ctrl+A", "Select all on unlocked layers"),
                        ("Delete / Backspace", "Delete selected items"),
                        ("Esc", "Exit text edit / clear selection / close modal"),
                    ],
                );
                draw_group(
                    &mut cols[1],
                    "Navigation & Zoom",
                    &[
                        ("Ctrl+F", "Find in current notebook"),
                        ("Ctrl+K", "Command Palette"),
                        ("Ctrl+P / Ctrl+B", "Pages drawer / Sidebar"),
                        ("PgUp / PgDn", "Previous / next page"),
                        ("Alt+Left / Right", "Previous / next page"),
                        ("Ctrl+Home / End", "First / last page"),
                        ("Arrows (+Shift)", "Pan canvas / flip page at edge"),
                        ("Ctrl + + / - / 0", "Zoom in / out / reset"),
                    ],
                );
                draw_group(
                    &mut cols[1],
                    "Workspace & Study",
                    &[
                        ("Ctrl+S", "Save workspace now"),
                        ("Ctrl+Shift+N", "Add new page with template"),
                        ("Ctrl+W / Ctrl+Shift+T", "Close tab / reopen closed tab"),
                        ("Ctrl+Tab", "Cycle open notebook tabs"),
                        ("F11", "Focus Mode"),
                        ("? or F1", "Toggle this shortcuts guide"),
                        ("Flashcards", "Space flip · 1 Again · 2 Good · 3 Easy"),
                    ],
                );
            });
        });
    if !open {
        *is_open = false;
    }
}

pub struct AddPageModalState {
    pub is_open: bool,
    pub title: String,
    pub pattern: PaperPattern,
    pub theme: PaperTheme,
    pub insert_after_current: bool,
}

impl Default for AddPageModalState {
    fn default() -> Self {
        Self {
            is_open: false,
            title: String::new(),
            pattern: PaperPattern::Ruled,
            theme: PaperTheme::White,
            insert_after_current: true,
        }
    }
}

pub enum AddPageAction {
    None,
    Create {
        title: String,
        pattern: PaperPattern,
        theme: PaperTheme,
        after_current: bool,
    },
    ImportPdf,
}

pub fn show_add_page_modal(ctx: &egui::Context, state: &mut AddPageModalState) -> AddPageAction {
    if !state.is_open {
        return AddPageAction::None;
    }
    let mut action = AddPageAction::None;
    let mut open = true;

    egui::Window::new("Add Page & Stationery Template")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(640.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Page Title:");
                ui.add(
                    egui::TextEdit::singleline(&mut state.title)
                        .hint_text("Untitled Note")
                        .desired_width(240.0),
                );
                ui.checkbox(&mut state.insert_after_current, "Insert after current page");
            });

            ui.add_space(8.0);
            ui.label(RichText::new("Paper Theme").strong().size(12.5));
            ui.horizontal(|ui| {
                for th in PaperTheme::ALL {
                    if ui.selectable_label(state.theme == th, th.label()).clicked() {
                        state.theme = th;
                    }
                }
            });

            ui.add_space(8.0);
            ui.label(RichText::new("Stationery Template (11 Styles)").strong().size(12.5));
            egui::ScrollArea::vertical().max_height(310.0).show(ui, |ui| {
                egui::Grid::new("add_page_template_gallery")
                    .num_columns(4)
                    .spacing(Vec2::new(12.0, 12.0))
                    .show(ui, |ui| {
                        for (i, pat) in PaperPattern::ALL.iter().enumerate() {
                            let selected = state.pattern == *pat;
                            let border = if selected {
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
                                    ui.vertical_centered(|ui| {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(118.0, 88.0),
                                            egui::Sense::click(),
                                        );
                                        let painter = ui.painter_at(rect);
                                        paint_paper_template(
                                            &painter,
                                            rect,
                                            118.0 / 820.0,
                                            *pat,
                                            state.theme,
                                            true,
                                        );
                                        if resp.clicked() {
                                            state.pattern = *pat;
                                        }
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(pat.label()).size(11.5).strong());
                                        ui.label(RichText::new(pat.category()).size(10.0).weak());
                                    });
                                });
                            if (i + 1) % 4 == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });

            ui.add_space(10.0);
            let enter_create = !ctx.memory(|m| m.any_popup_open())
                && ctx.input(|i| i.key_pressed(Key::Enter));
            ui.horizontal(|ui| {
                if enter_create
                    || ui
                        .add(
                            egui::Button::new(RichText::new("Add Page").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked()
                {
                    let title = if state.title.trim().is_empty() {
                        format!("{} Note", state.pattern.label())
                    } else {
                        state.title.trim().to_string()
                    };
                    action = AddPageAction::Create {
                        title,
                        pattern: state.pattern,
                        theme: state.theme,
                        after_current: state.insert_after_current,
                    };
                    state.is_open = false;
                }
                if ui.button("Import PDF Document...").clicked() {
                    action = AddPageAction::ImportPdf;
                    state.is_open = false;
                }
                if ui.button("Cancel").clicked() {
                    state.is_open = false;
                }
            });
        });

    if !open {
        state.is_open = false;
    }
    action
}

pub fn show_layers_window(ctx: &egui::Context, page: &mut Page, is_open: &mut bool) -> bool {
    if !*is_open {
        return false;
    }
    let mut mutated = false;
    let mut open = true;
    egui::Window::new("Canvas Layers")
        .open(&mut open)
        .collapsible(false)
        .default_width(340.0)
        .show(ctx, |ui| {
            let mut remove_idx: Option<usize> = None;
            let mut swap_pair: Option<(usize, usize)> = None;
            let total_layers = page.layers.len();
            let mut counts: Vec<(String, usize)> = Vec::with_capacity(total_layers);
            for l in &page.layers {
                let n = page.strokes.iter().filter(|s| s.layer_id == l.id).count()
                    + page.text_blocks.iter().filter(|t| t.layer_id == l.id).count()
                    + page.code_blocks.iter().filter(|c| c.layer_id == l.id).count()
                    + page.images.iter().filter(|im| im.layer_id == l.id).count()
                    + page.stickers.iter().filter(|st| st.layer_id == l.id).count()
                    + page.tape_strips.iter().filter(|tp| tp.layer_id == l.id).count();
                counts.push((l.id.clone(), n));
            }

            for (i, layer) in page.layers.iter_mut().enumerate() {
                let is_active = page.active_layer_id == layer.id;
                let item_count = counts.get(i).map_or(0, |(_, n)| *n);
                egui::Frame::new()
                    .fill(if is_active {
                        ACCENT.linear_multiply(0.18)
                    } else {
                        ui.visuals().faint_bg_color
                    })
                    .corner_radius(CornerRadius::same(7))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui.selectable_label(is_active, "●").clicked() && !is_active {
                                page.active_layer_id = layer.id.clone();
                                mutated = true;
                            }
                            if ui
                                .add(egui::TextEdit::singleline(&mut layer.name).desired_width(115.0))
                                .changed()
                            {
                                mutated = true;
                            }
                            if ui.checkbox(&mut layer.visible, "Vis").changed() {
                                mutated = true;
                            }
                            if ui.checkbox(&mut layer.locked, "Lock").changed() {
                                mutated = true;
                            }
                            if ui
                                .add_enabled(i > 0, egui::Button::new("↑").small())
                                .on_hover_text("Move layer down (behind)")
                                .clicked()
                            {
                                swap_pair = Some((i, i - 1));
                            }
                            if ui
                                .add_enabled(i + 1 < total_layers, egui::Button::new("↓").small())
                                .on_hover_text("Move layer up (in front)")
                                .clicked()
                            {
                                swap_pair = Some((i, i + 1));
                            }
                            if total_layers > 1
                                && ui.small_button(RichText::new("×").color(DANGER)).clicked()
                            {
                                remove_idx = Some(i);
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui
                                .add(egui::Slider::new(&mut layer.opacity, 0.1..=1.0).text("Opacity"))
                                .changed()
                            {
                                mutated = true;
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{item_count} item{}",
                                    if item_count == 1 { "" } else { "s" }
                                ))
                                .size(10.5)
                                .weak(),
                            );
                        });
                    });
                ui.add_space(4.0);
            }

            if let Some((a, b)) = swap_pair {
                page.layers.swap(a, b);
                mutated = true;
            }

            if let Some(idx) = remove_idx {
                let removed_id = page.layers[idx].id.clone();
                page.layers.remove(idx);
                page.strokes.retain(|s| s.layer_id != removed_id);
                page.text_blocks.retain(|t| t.layer_id != removed_id);
                page.code_blocks.retain(|c| c.layer_id != removed_id);
                page.images.retain(|img| img.layer_id != removed_id);
                page.tape_strips.retain(|t| t.layer_id != removed_id);
                page.stickers.retain(|s| s.layer_id != removed_id);
                if page.active_layer_id == removed_id {
                    page.active_layer_id = page.layers.last().unwrap().id.clone();
                }
                mutated = true;
            }

            ui.add_space(6.0);
            if ui.button("+ Add Layer").clicked() {
                let id = format!("layer-{}", uuid::Uuid::new_v4());
                let name = format!("Layer {}", page.layers.len() + 1);
                page.layers.push(crate::model::CanvasLayer {
                    id: id.clone(),
                    name,
                    visible: true,
                    locked: false,
                    opacity: 1.0,
                });
                page.active_layer_id = id;
                mutated = true;
            }
        });
    if !open {
        *is_open = false;
    }
    if mutated {
        page.touch();
    }
    mutated
}

pub struct TimeLapseState {
    pub is_open: bool,
    pub is_playing: bool,
    pub progress: f32,
    pub speed: f32,
}

impl Default for TimeLapseState {
    fn default() -> Self {
        Self {
            is_open: false,
            is_playing: false,
            progress: 1.0,
            speed: 2.0,
        }
    }
}

pub fn show_timelapse_window(
    ctx: &egui::Context,
    total_strokes: usize,
    state: &mut TimeLapseState,
) {
    if !state.is_open {
        return;
    }

    if state.is_playing {
        let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.1);
        state.progress = (state.progress + dt * 0.12 * state.speed).min(1.0);
        if state.progress >= 1.0 {
            state.is_playing = false;
        }
        ctx.request_repaint();
    }

    let mut open = true;
    egui::Window::new("Stroke Time-Lapse Replay")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -48.0))
        .show(ctx, |ui| {
            let shown = ((total_strokes as f32) * state.progress).ceil() as usize;
            ui.horizontal(|ui| {
                if ui
                    .button(if state.is_playing { "Pause" } else { "Play" })
                    .clicked()
                {
                    if state.progress >= 1.0 {
                        state.progress = 0.01;
                    }
                    state.is_playing = !state.is_playing;
                }
                if ui.button("Reset").clicked() {
                    state.is_playing = false;
                    state.progress = 0.01;
                }
                ui.add(egui::Slider::new(&mut state.progress, 0.0..=1.0).show_value(false));
                if ui.button(format!("{}x", state.speed as u32)).clicked() {
                    state.speed = match state.speed as u32 {
                        1 => 2.0,
                        2 => 5.0,
                        5 => 10.0,
                        _ => 1.0,
                    };
                }
                ui.label(format!("{shown} / {total_strokes} strokes"));
            });
        });

    if !open {
        state.is_open = false;
        state.is_playing = false;
        state.progress = 1.0;
    }
}

pub enum HistoryModalAction {
    None,
    CreateSnapshot(String),
    RestoreSnapshot(String),
    DeleteSnapshot(String),
}

pub fn show_history_modal(
    ctx: &egui::Context,
    page: &Page,
    is_open: &mut bool,
    label_buf: &mut String,
) -> HistoryModalAction {
    if !*is_open {
        return HistoryModalAction::None;
    }
    let mut action = HistoryModalAction::None;
    let mut open = true;

    egui::Window::new("Page Version Snapshots")
        .open(&mut open)
        .collapsible(false)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(label_buf)
                        .hint_text("Snapshot label (e.g., Before diagram cleanup)")
                        .desired_width(260.0),
                );
                if ui
                    .add(egui::Button::new(RichText::new("Save Snapshot").color(Color32::WHITE)).fill(ACCENT))
                    .clicked()
                {
                    let label = if label_buf.trim().is_empty() {
                        format!("Snapshot #{}", page.snapshots.len() + 1)
                    } else {
                        label_buf.trim().to_string()
                    };
                    action = HistoryModalAction::CreateSnapshot(label);
                    label_buf.clear();
                }
            });

            ui.separator();
            if page.snapshots.is_empty() {
                ui.label(RichText::new("No saved snapshots for this page yet.").weak());
            } else {
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for snap in page.snapshots.iter().rev() {
                        let ts = format_ts_full(snap.timestamp);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&snap.label).strong());
                            ui.label(
                                RichText::new(format!("{} strokes • {ts}", snap.stroke_count))
                                    .size(11.0)
                                    .weak(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button(RichText::new("×").color(DANGER)).clicked() {
                                    action = HistoryModalAction::DeleteSnapshot(snap.id.clone());
                                }
                                if ui.small_button("Restore").clicked() {
                                    action = HistoryModalAction::RestoreSnapshot(snap.id.clone());
                                }
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            }
        });

    if !open {
        *is_open = false;
    }
    action
}

pub struct McpModalState {
    pub is_open: bool,
    pub selected_tool: String,
    pub args_json: String,
    pub new_server_name: String,
    pub new_server_endpoint: String,
    pub remote_tools: Vec<McpToolInfo>,
    pub servers: Vec<McpServerConfig>,
    pub history: Vec<McpExecutionRecord>,
}

impl McpModalState {
    pub fn new(servers: Vec<McpServerConfig>) -> Self {
        Self {
            is_open: false,
            selected_tool: "calculator".to_string(),
            args_json: r#"{"expression": "(12 * 8 + sqrt(144)) / 3"}"#.to_string(),
            new_server_name: String::new(),
            new_server_endpoint: String::new(),
            remote_tools: Vec::new(),
            servers,
            history: Vec::new(),
        }
    }
}

pub enum McpModalAction {
    None,
    RunTool { tool_name: String, args_json: String, server_name: String },
    AddServer { name: String, endpoint: String },
    PingServer { id: String, endpoint: String },
    RemoveServer(String),
}

pub fn show_mcp_modal(
    ctx: &egui::Context,
    builtin_tools: &[McpToolInfo],
    state: &mut McpModalState,
) -> McpModalAction {
    if !state.is_open {
        return McpModalAction::None;
    }
    let mut action = McpModalAction::None;
    let mut open = true;

    egui::Window::new("Model Context Protocol (MCP) Hub")
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(680.0)
        .default_height(460.0)
        .show(ctx, |ui| {
            ui.columns(2, |cols| {
                // Left column: Tools & Runner
                cols[0].label(RichText::new("Available MCP Tools").strong());
                cols[0].add_space(4.0);

                let all_tools: Vec<&McpToolInfo> =
                    builtin_tools.iter().chain(state.remote_tools.iter()).collect();
                let mut selected_server = "Omninotes Core".to_string();

                egui::ScrollArea::vertical()
                    .id_salt("mcp_tools_scroll")
                    .max_height(215.0)
                    .show(&mut cols[0], |ui| {
                        for tool in &all_tools {
                            let active = state.selected_tool == tool.name;
                            if active {
                                selected_server = tool.server_name.clone();
                            }
                            if ui
                                .selectable_label(active, format!("{}  [{}]", tool.name, tool.server_name))
                                .clicked()
                            {
                                state.selected_tool = tool.name.clone();
                                state.args_json = tool.sample_args.clone();
                            }
                            ui.label(RichText::new(&tool.description).size(11.0).weak());
                            ui.add_space(4.0);
                        }
                    });

                cols[0].add_space(4.0);
                cols[0].separator();
                cols[0].label(RichText::new("Arguments (JSON)").strong().size(12.0));
                cols[0].add(
                    egui::TextEdit::multiline(&mut state.args_json)
                        .code_editor()
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if cols[0]
                    .add(
                        egui::Button::new(RichText::new("Execute Tool").color(Color32::WHITE))
                            .fill(ACCENT),
                    )
                    .clicked()
                {
                    action = McpModalAction::RunTool {
                        tool_name: state.selected_tool.clone(),
                        args_json: state.args_json.clone(),
                        server_name: selected_server,
                    };
                }

                // Right column: External Servers & Execution Log
                cols[1].label(RichText::new("External HTTP/JSON-RPC MCP Servers").strong());
                cols[1].horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_server_name)
                            .hint_text("Name")
                            .desired_width(90.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut state.new_server_endpoint)
                            .hint_text("http://localhost:3100/mcp")
                            .desired_width(145.0),
                    );
                    if ui.button("Add").clicked()
                        && !state.new_server_name.trim().is_empty()
                        && !state.new_server_endpoint.trim().is_empty()
                    {
                        action = McpModalAction::AddServer {
                            name: state.new_server_name.trim().to_string(),
                            endpoint: state.new_server_endpoint.trim().to_string(),
                        };
                        state.new_server_name.clear();
                        state.new_server_endpoint.clear();
                    }
                });

                for srv in &state.servers {
                    cols[1].horizontal(|ui| {
                        ui.label(RichText::new(&srv.name).strong().size(12.0));
                        ui.label(RichText::new(&srv.status).size(11.0).weak());
                        if ui.small_button("Connect").clicked() {
                            action = McpModalAction::PingServer {
                                id: srv.id.clone(),
                                endpoint: srv.endpoint.clone(),
                            };
                        }
                        if ui.small_button(RichText::new("×").color(DANGER)).clicked() {
                            action = McpModalAction::RemoveServer(srv.id.clone());
                        }
                    });
                }

                cols[1].separator();
                cols[1].label(RichText::new("Execution History").strong());
                egui::ScrollArea::vertical()
                    .id_salt("mcp_hist_scroll")
                    .max_height(240.0)
                    .show(&mut cols[1], |ui| {
                        for rec in state.history.iter().rev() {
                            let badge = if rec.success { SUCCESS } else { DANGER };
                            ui.horizontal(|ui| {
                                ui.colored_label(badge, "●");
                                ui.label(RichText::new(&rec.tool_name).strong().size(12.0));
                                ui.label(RichText::new(format!("[{}]", rec.server_name)).size(11.0).weak());
                                ui.label(RichText::new(format!("{} ms", rec.elapsed_ms)).size(11.0).weak());
                            });
                            let mut out = rec.output.clone();
                            ui.add(
                                egui::TextEdit::multiline(&mut out)
                                    .code_editor()
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(4.0);
                        }
                    });
            });
        });

    if !open {
        state.is_open = false;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_matches_supports_multi_token_queries() {
        let entry = CommandEntry {
            id: "export_pdf",
            label: "Export Notebook as Vector PDF",
            category: "Export",
            shortcut: "",
        };
        assert!(command_matches(&entry, ""));
        assert!(command_matches(&entry, "exp pdf"));
        assert!(command_matches(&entry, "vector notebook"));
        assert!(!command_matches(&entry, "exp svg"));
    }
}
