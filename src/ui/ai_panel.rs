use eframe::egui::{self, Color32, CornerRadius, Margin, RichText};

use crate::engine::ollama::{AiMode, ChatMessage};
use crate::model::Page;
use crate::ui::theme::{ACCENT, DANGER, SUCCESS, WARN};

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
            selected_model: "moondream".to_string(),
            status_message: "Click Check to connect to local Ollama".to_string(),
            is_busy: false,
            prompt_input: String::new(),
            messages: vec![ChatMessage {
                is_user: false,
                content: "Local AI Second Brain ready. Connect to Ollama (`http://localhost:11434`) to transcribe handwritten ink via Vision models (moondream / llava) or generate flashcards with Llama 3.2.".to_string(),
                model: None,
                timestamp: 0,
            }],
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
    page: &mut Page,
    ollama_host: &mut String,
    allow_remote_ollama: &mut bool,
    state: &mut AiPanelState,
) -> AiPanelAction {
    let mut action = AiPanelAction::None;

    egui::SidePanel::right("ai_second_brain_panel")
        .resizable(true)
        .default_width(345.0)
        .min_width(280.0)
        .max_width(480.0)
        .frame(
            egui::Frame::new()
                .fill(ctx.style().visuals.panel_fill)
                .stroke(ctx.style().visuals.widgets.noninteractive.bg_stroke)
                .inner_margin(Margin::same(12)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("AI Second Brain").strong().size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("x").clicked() {
                        action = AiPanelAction::Close;
                    }
                    if ui.small_button("MCP Hub").clicked() {
                        action = AiPanelAction::OpenMcpHub;
                    }
                });
            });

            ui.add_space(4.0);
            let (badge_col, badge_text) = match state.ollama_connected {
                Some(true) => (SUCCESS, "Ollama Connected"),
                Some(false) => (DANGER, "Ollama Offline"),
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
                        .hint_text("http://localhost:11434"),
                );
            });
            ui.checkbox(allow_remote_ollama, "Allow non-localhost Ollama host (opt-in)");

            if !state.available_models.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Model:").size(11.5).weak());
                    egui::ComboBox::from_id_salt("ollama_model_select")
                        .selected_text(&state.selected_model)
                        .width(210.0)
                        .show_ui(ui, |ui| {
                            for m in &state.available_models {
                                ui.selectable_value(&mut state.selected_model, m.clone(), m);
                            }
                        });
                });
            }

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

            let avail_h = (ui.available_height() - 185.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(avail_h)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for msg in &state.messages {
                        let bg = if msg.is_user {
                            Color32::from_rgba_unmultiplied(99, 102, 241, 34)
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
