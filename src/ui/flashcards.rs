use std::collections::HashSet;

use eframe::egui::{self, Color32, CornerRadius, Key, Margin, RichText, Stroke, Vec2};

use crate::model::{now_ms, Flashcard, Notebook};
use crate::ui::theme::{ACCENT, DANGER, SUCCESS, WARN};

#[derive(Default)]
pub struct FlashcardsModalState {
    pub is_open: bool,
    pub study_mode: bool,
    pub flipped: bool,
    pub new_front: String,
    pub new_back: String,
    pub show_all_cards: bool,
    /// Card IDs already rated in the current study session so practice-all
    /// advances instead of repeatedly showing the first card.
    pub practiced_card_ids: HashSet<String>,
    pub editing_card_id: Option<String>,
    pub edit_front: String,
    pub edit_back: String,
}

impl FlashcardsModalState {
    pub fn reset_practice_session(&mut self) {
        self.practiced_card_ids.clear();
        self.flipped = false;
    }
}

fn next_good_days(box_num: u8) -> i64 {
    match (box_num + 1).min(5) {
        1 => 1,
        2 => 1,
        3 => 3,
        4 => 7,
        _ => 14,
    }
}

fn next_easy_days(box_num: u8) -> i64 {
    match (box_num + 2).min(5) {
        1..=2 => 2,
        3 => 5,
        4 => 10,
        _ => 21,
    }
}

/// Indices of cards still eligible for the current study session.
pub fn study_card_indices(
    cards: &[Flashcard],
    practice_all: bool,
    practiced_card_ids: &HashSet<String>,
    now: i64,
) -> Vec<usize> {
    cards
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            !practiced_card_ids.contains(&c.id) && (practice_all || c.is_due(now))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Parse `Q: ...` / `A: ...` pairs from AI Second Brain markdown output into Flashcards.
pub fn parse_flashcards_from_ai_text(text: &str) -> Vec<Flashcard> {
    let mut cards = Vec::new();
    let mut cur_q: Option<String> = None;
    let mut cur_a: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let line = raw_line.trim();
        let clean = line
            .trim_start_matches(|c: char| c == '-' || c == '*' || c.is_ascii_digit() || c == '.')
            .trim();

        let lower = clean.to_lowercase();
        if lower.starts_with("q:") || lower.starts_with("**q:") || lower.starts_with("question:") {
            if let (Some(q), false) = (cur_q.take(), cur_a.is_empty()) {
                cards.push(Flashcard::new(q, cur_a.join(" ").trim().to_string()));
                cur_a.clear();
            }
            let stripped = clean
                .split_once(':')
                .map(|(_, r)| r.trim().trim_matches('*').trim().to_string())
                .unwrap_or_default();
            if !stripped.is_empty() {
                cur_q = Some(stripped);
            }
        } else if lower.starts_with("a:") || lower.starts_with("**a:") || lower.starts_with("answer:") {
            let stripped = clean
                .split_once(':')
                .map(|(_, r)| r.trim().trim_matches('*').trim().to_string())
                .unwrap_or_default();
            if !stripped.is_empty() {
                cur_a.push(stripped);
            }
        } else if cur_q.is_some() && !cur_a.is_empty() && !clean.is_empty() {
            cur_a.push(clean.to_string());
        }
    }

    if let (Some(q), false) = (cur_q, cur_a.is_empty()) {
        cards.push(Flashcard::new(q, cur_a.join(" ").trim().to_string()));
    }
    cards
}

pub fn show_flashcards_modal(
    ctx: &egui::Context,
    notebook: &mut Notebook,
    state: &mut FlashcardsModalState,
) -> bool {
    if !state.is_open {
        state.reset_practice_session();
        return false;
    }

    let mut mutated = false;
    let mut open = true;
    let now = now_ms();

    egui::Window::new(format!("Study Flashcards — {}", notebook.title))
        .open(&mut open)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(560.0)
        .default_height(440.0)
        .show(ctx, |ui| {
            let total = notebook.flashcards.len();
            let due_indices = study_card_indices(
                &notebook.flashcards,
                state.show_all_cards,
                &state.practiced_card_ids,
                now,
            );
            let mastered = notebook
                .flashcards
                .iter()
                .filter(|c| c.leitner_box >= 4)
                .count();

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{total} cards  |  {} due  |  {mastered} mastered",
                        notebook.flashcards.iter().filter(|c| c.is_due(now)).count()
                    ))
                    .size(12.5)
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(!state.study_mode, "Manage Deck")
                        .clicked()
                    {
                        state.study_mode = false;
                        state.reset_practice_session();
                    }
                    if ui
                        .selectable_label(state.study_mode, "Study Mode")
                        .clicked()
                    {
                        state.study_mode = true;
                        state.reset_practice_session();
                    }
                });
            });

            if total > 0 {
                let frac = mastered as f32 / total as f32;
                ui.add(
                    egui::ProgressBar::new(frac)
                        .text(format!("Mastery: {:.0}%", frac * 100.0)),
                );
            }
            ui.separator();

            if state.study_mode {
                if ui
                    .checkbox(&mut state.show_all_cards, "Practice all cards (include non-due)")
                    .changed()
                {
                    state.reset_practice_session();
                }
                ui.add_space(8.0);

                if let Some(&card_idx) = due_indices.first() {
                    let wants_kb = ctx.wants_keyboard_input();
                    let done_count = state.practiced_card_ids.len();
                    let session_total = done_count + due_indices.len();
                    let card_box = notebook.flashcards[card_idx].leitner_box;
                    let card_id = notebook.flashcards[card_idx].id.clone();

                    if !wants_kb {
                        if !state.flipped
                            && ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter))
                        {
                            state.flipped = true;
                        } else if state.flipped {
                            if ctx.input(|i| i.key_pressed(Key::Num1)) {
                                notebook.flashcards[card_idx].rate_again(now);
                                state.practiced_card_ids.insert(card_id.clone());
                                state.flipped = false;
                                mutated = true;
                            } else if ctx.input(|i| i.key_pressed(Key::Num2)) {
                                notebook.flashcards[card_idx].rate_good(now);
                                state.practiced_card_ids.insert(card_id.clone());
                                state.flipped = false;
                                mutated = true;
                            } else if ctx.input(|i| i.key_pressed(Key::Num3)) {
                                notebook.flashcards[card_idx].rate_easy(now);
                                state.practiced_card_ids.insert(card_id.clone());
                                state.flipped = false;
                                mutated = true;
                            }
                        }
                    }

                    let card = &notebook.flashcards[card_idx];
                    egui::Frame::new()
                        .fill(ui.visuals().faint_bg_color)
                        .stroke(Stroke::new(1.5_f32, ACCENT))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::same(20))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width() - 8.0);
                            ui.set_min_height(170.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "Card {} / {}  •  Leitner Box {} / 5  •  Reviews: {}",
                                        done_count + 1,
                                        session_total,
                                        card.leitner_box,
                                        card.review_count
                                    ))
                                    .size(11.0)
                                    .weak(),
                                );
                            });
                            ui.add_space(12.0);
                            ui.centered_and_justified(|ui| {
                                if !state.flipped {
                                    ui.label(RichText::new(&card.front).size(18.0).strong());
                                } else {
                                    ui.vertical_centered(|ui| {
                                        ui.label(RichText::new(&card.front).size(13.0).weak());
                                        ui.add_space(8.0);
                                        ui.label(RichText::new(&card.back).size(17.0).strong());
                                    });
                                }
                            });
                        });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if !state.flipped {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Show Answer [Space]").color(Color32::WHITE),
                                    )
                                    .fill(ACCENT)
                                    .min_size(Vec2::new(160.0, 32.0)),
                                )
                                .clicked()
                            {
                                state.flipped = true;
                            }
                        } else {
                            let good_days = next_good_days(card_box);
                            let easy_days = next_easy_days(card_box);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Again (1m) [1]").color(Color32::WHITE),
                                    )
                                    .fill(DANGER),
                                )
                                .clicked()
                            {
                                let cid = notebook.flashcards[card_idx].id.clone();
                                notebook.flashcards[card_idx].rate_again(now);
                                state.practiced_card_ids.insert(cid);
                                state.flipped = false;
                                mutated = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("Good ({good_days}d) [2]"))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(WARN),
                                )
                                .clicked()
                            {
                                let cid = notebook.flashcards[card_idx].id.clone();
                                notebook.flashcards[card_idx].rate_good(now);
                                state.practiced_card_ids.insert(cid);
                                state.flipped = false;
                                mutated = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("Easy ({easy_days}d) [3]"))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(SUCCESS),
                                )
                                .clicked()
                            {
                                let cid = notebook.flashcards[card_idx].id.clone();
                                notebook.flashcards[card_idx].rate_easy(now);
                                state.practiced_card_ids.insert(cid);
                                state.flipped = false;
                                mutated = true;
                            }
                        }
                    });
                } else {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("All caught up!").size(17.0).strong());
                        ui.label(
                            RichText::new("No due cards right now. Add new cards in Manage Deck or enable practice mode.")
                                .weak(),
                        );
                    });
                }
            } else {
                // Manage Deck
                ui.label(RichText::new("Add New Flashcard").strong().size(12.5));
                ui.add(
                    egui::TextEdit::singleline(&mut state.new_front)
                        .hint_text("Front (Question / Prompt)")
                        .desired_width(f32::INFINITY),
                );
                let back_resp = ui.add(
                    egui::TextEdit::singleline(&mut state.new_back)
                        .hint_text("Back (Answer / Definition — press Enter to add)")
                        .desired_width(f32::INFINITY),
                );
                let enter_add = back_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.horizontal(|ui| {
                    let clicked_add = ui
                        .add(
                            egui::Button::new(RichText::new("+ Add Card").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked();
                    if (clicked_add || enter_add)
                        && !state.new_front.trim().is_empty()
                        && !state.new_back.trim().is_empty()
                    {
                        notebook.flashcards.push(Flashcard::new(
                            state.new_front.trim(),
                            state.new_back.trim(),
                        ));
                        state.new_front.clear();
                        state.new_back.clear();
                        mutated = true;
                    }
                    if total > 0 && ui.button("Start Study Session").clicked() {
                        state.study_mode = true;
                        state.reset_practice_session();
                    }
                });

                ui.add_space(6.0);
                ui.separator();

                let mut delete_idx: Option<usize> = None;
                let mut save_edit: Option<(usize, String, String)> = None;
                egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    for (i, card) in notebook.flashcards.iter().enumerate() {
                        let is_editing =
                            state.editing_card_id.as_deref() == Some(card.id.as_str());
                        egui::Frame::new()
                            .fill(ui.visuals().faint_bg_color)
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                if is_editing {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.edit_front)
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.edit_back)
                                            .desired_width(f32::INFINITY),
                                    );
                                    ui.horizontal(|ui| {
                                        if ui.small_button("Save").clicked()
                                            && !state.edit_front.trim().is_empty()
                                            && !state.edit_back.trim().is_empty()
                                        {
                                            save_edit = Some((
                                                i,
                                                state.edit_front.trim().to_string(),
                                                state.edit_back.trim().to_string(),
                                            ));
                                        }
                                        if ui.small_button("Cancel").clicked() {
                                            state.editing_card_id = None;
                                        }
                                    });
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "Box {} | Q: {}",
                                                card.leitner_box, card.front
                                            ))
                                            .strong()
                                            .size(12.0),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if ui
                                                    .small_button(RichText::new("x").color(DANGER))
                                                    .clicked()
                                                {
                                                    delete_idx = Some(i);
                                                }
                                                if ui.small_button("Edit").clicked() {
                                                    state.editing_card_id = Some(card.id.clone());
                                                    state.edit_front = card.front.clone();
                                                    state.edit_back = card.back.clone();
                                                }
                                            },
                                        );
                                    });
                                    ui.label(
                                        RichText::new(format!("A: {}", card.back))
                                            .size(11.5)
                                            .weak(),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                    }
                });
                if let Some((idx, front, back)) = save_edit {
                    notebook.flashcards[idx].front = front;
                    notebook.flashcards[idx].back = back;
                    state.editing_card_id = None;
                    mutated = true;
                }
                if let Some(idx) = delete_idx {
                    let removed_id = notebook.flashcards.remove(idx).id;
                    if state.editing_card_id.as_deref() == Some(removed_id.as_str()) {
                        state.editing_card_id = None;
                    }
                    mutated = true;
                }
            }
        });

    if !open {
        state.is_open = false;
        state.reset_practice_session();
    }
    if mutated {
        notebook.updated_at = now;
    }
    mutated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_qa_flashcards_from_ai_output() {
        let sample = "1. Q: What is Rust ownership?\nA: Each value has a single owner.\n2. **Q:** What is RAII?\n**A:** Resource Acquisition Is Initialization";
        let cards = parse_flashcards_from_ai_text(sample);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].front, "What is Rust ownership?");
        assert_eq!(cards[1].back, "Resource Acquisition Is Initialization");
    }

    #[test]
    fn practice_all_advances_after_rating_cards() {
        let now = now_ms();
        let mut cards = vec![
            Flashcard::new("Q1", "A1"),
            Flashcard::new("Q2", "A2"),
        ];
        cards[0].due_at_ms = now + 86_400_000;
        cards[1].due_at_ms = now + 86_400_000;
        let mut practiced = HashSet::new();

        let all = study_card_indices(&cards, true, &practiced, now);
        assert_eq!(all, vec![0, 1]);
        // Not due yet, so normal mode skips both.
        assert!(study_card_indices(&cards, false, &practiced, now).is_empty());

        practiced.insert(cards[0].id.clone());
        assert_eq!(study_card_indices(&cards, true, &practiced, now), vec![1]);

        practiced.insert(cards[1].id.clone());
        assert!(study_card_indices(&cards, true, &practiced, now).is_empty());
    }
}
