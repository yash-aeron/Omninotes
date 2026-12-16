use eframe::egui::{self, Color32, CornerRadius, Margin, RichText};

use crate::engine::ollama::{AiMode, ChatMessage};
use crate::model::Page;
use crate::ui::theme::{serif_font, ACCENT, DANGER, SUCCESS, WARN};

pub struct AiPanelState {
    pub ollama_connected: Option<bool>,
    pub available_models: Vec<String>,
    pub selected_model: String,
    pub status_message: String,
    pub is_busy: bool,
    pub prompt_input: String,
    pub messages: Vec<ChatMessage>,
    pub include_canvas_snapshot: bool,
}

impl Default for AiPanelState {
    fn default() -> Self {
        Self {
            ollama_connected: None,
            available_models: Vec::new(),
            selected_model: String::new(),
            status_message: "Click Check to connect (Ollama :11434 or OpenAI /v1)".to_string(),
            is_busy: false,
            prompt_input: String::new(),
            messages: Vec::new(),
            include_canvas_snapshot: true,
        }
    }
}

pub enum AiPanelAction {
    None,
    CheckOllama,
    RunMode(AiMode),
    SendPrompt(String),
    StampTextToCanvas(String),
    ImportFlashcardsFromText(String),
    OpenMcpHub,
    Close,
}

pub fn show_ai_panel(
    ctx: &egui::Context,
    drawer_width: f32,
    page: &mut Page,
    ollama_host: &mut String,
    allow_remote_ollama: &mut bool,
    state: &mut AiPanelState,
) -> AiPanelAction {
    if drawer_width < 8.0 {
        return AiPanelAction::None;
    }

    let mut action = AiPanelAction::None;

    egui::SidePanel::right("ai_second_brain_panel")
        .resizable(false)
        .exact_width(drawer_width)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Assistant").font(serif_font(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("x").frame(false)).clicked() {
                        action = AiPanelAction::Close;
                    }
                    if ui.add(egui::Button::new("MCP").frame(false)).clicked() {
                        action = AiPanelAction::OpenMcpHub;
                    }
                });
            });

            ui.add_space(4.0);
            let (badge_col, badge_text) = match state.ollama_connected {
                Some(true) => (SUCCESS, "Local AI Connected"),
                Some(false) => (DANGER, "Local AI Offline"),
                None => (WARN, "Not Checked"),
            };
            ui.horizontal(|ui| {
                ui.colored_label(badge_col, format!("* {badge_text}"));
                if ui.small_button("Check").clicked() {
                    action = AiPanelAction::CheckOllama;
                }
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Host:").size(11.5).weak());
                ui.add(
                    egui::TextEdit::singleline(ollama_host)
                        .desired_width(f32::INFINITY)
                        .hint_text("http://localhost:11434 or http://localhost:1234/v1"),
                );
            });
            ui.checkbox(allow_remote_ollama, "Allow non-localhost AI host (opt-in)");

            ui.horizontal(|ui| {
                ui.label(RichText::new("Model:").size(11.5).weak());
                let combo_w = if state.available_models.is_empty() {
                    0.0
                } else {
                    126.0
                };
                if !state.available_models.is_empty() {
                    let selected_preview = if state.selected_model.is_empty() {
                        "Pick..."
                    } else {
                        &state.selected_model
                    };
                    egui::ComboBox::from_id_salt("ollama_model_select")
                        .selected_text(selected_preview)
                        .width(combo_w)
                        .show_ui(ui, |ui| {
                            for m in &state.available_models {
                                ui.selectable_value(&mut state.selected_model, m.clone(), m);
                            }
                        });
                }
                ui.add(
                    egui::TextEdit::singleline(&mut state.selected_model)
                        .desired_width(f32::INFINITY)
                        .hint_text("e.g. nanbeige4.3 / qwen2.5"),
                );
            });

            ui.label(RichText::new(&state.status_message).size(11.0).weak());
            ui.separator();

            ui.label(RichText::new("Quick Canvas Actions").strong().size(12.0));
            ui.horizontal_wrapped(|ui| {
                for mode in [
                    AiMode::Transcribe,
                    AiMode::ActionItems,
                    AiMode::SolveMath,
                    AiMode::StudyFlashcards,
                    AiMode::Summarize,
                ] {
                    if ui
                        .add_enabled(!state.is_busy, egui::Button::new(mode.label()))
                        .clicked()
                    {
                        action = AiPanelAction::RunMode(mode);
                    }
                }
            });

            ui.checkbox(
                &mut state.include_canvas_snapshot,
                "Attach canvas ink snapshot (Vision OCR)",
            );

            ui.add_space(6.0);
            ui.separator();

            let avail_h = (ui.available_height() - 142.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(avail_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if state.messages.is_empty() {
                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Ollama (:11434) or OpenAI /v1 server. Ask a question or pick an action above.")
                                .size(11.5)
                                .weak(),
                        );
                    }
                    for msg in &state.messages {
                        let bg = if msg.is_user {
                            Color32::from_rgba_unmultiplied(188, 82, 21, 24)
                        } else {
                            ui.visuals().window_fill
                        };
                        egui::Frame::new()
                            .fill(bg)
                            .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if msg.is_user { "You" } else { "Omninotes AI" })
                                            .size(11.0)
                                            .strong(),
                                    );
                                    if let Some(ref m) = msg.model {
                                        ui.label(RichText::new(m).size(10.0).weak());
                                    }
                                });
                                ui.label(&msg.content);
                                if !msg.is_user {
                                    ui.horizontal_wrapped(|ui| {
                                        if ui.small_button("Copy").clicked() {
                                            ui.ctx().copy_text(msg.content.clone());
                                        }
                                        if ui.small_button("Stamp to Canvas").clicked() {
                                            action = AiPanelAction::StampTextToCanvas(
                                                msg.content.clone(),
                                            );
                                        }
                                        if ui.small_button("Save as Flashcards").clicked() {
                                            action = AiPanelAction::ImportFlashcardsFromText(
                                                msg.content.clone(),
                                            );
                                        }
                                    });
                                }
                            });
                        ui.add_space(6.0);
                    }
                });

            ui.separator();

            ui.horizontal(|ui| {
                let enter = ui
                    .add(
                        egui::TextEdit::singleline(&mut state.prompt_input)
                            .hint_text("Ask about this page or handwritten notes...")
                            .desired_width(ui.available_width() - 64.0),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));

                let send_clicked = ui
                    .add_enabled(
                        !state.is_busy && !state.prompt_input.trim().is_empty(),
                        egui::Button::new(RichText::new("Send").color(Color32::WHITE)).fill(ACCENT),
                    )
                    .clicked();

                if (enter || send_clicked) && !state.prompt_input.trim().is_empty() && !state.is_busy
                {
                    let prompt = state.prompt_input.trim().to_string();
                    state.prompt_input.clear();
                    action = AiPanelAction::SendPrompt(prompt);
                }
            });

            ui.add_space(6.0);
            ui.label(RichText::new("Page Transcription").strong().size(12.0));
            let mut tr = page.ai_transcription.clone().unwrap_or_default();
            if ui
                .add(
                    egui::TextEdit::multiline(&mut tr)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Transcribed ink or extracted PDF text appears here..."),
                )
                .changed()
            {
                page.ai_transcription = if tr.is_empty() { None } else { Some(tr) };
                page.touch();
            }
        });

    action
}
