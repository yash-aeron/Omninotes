use std::path::Path;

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
            status_message: "Click Auto-Detect or start your llama.cpp GGUF server below".to_string(),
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
    AutoDetect,
    StartLlamaServer,
    StopLlamaServer,
    BrowseGgufModel,
    BrowseLlamaServerExe,
    RunMode(AiMode),
    SendPrompt(String),
    CancelRequest,
    ClearChat,
    StampTextToCanvas(String),
    ImportFlashcardsFromText(String),
    OpenMcpHub,
    Close,
}

fn short_model_display(raw: &str) -> String {
    let base = raw.rsplit(['\\', '/']).next().unwrap_or(raw);
    if base.chars().count() > 24 {
        let short: String = base.chars().take(21).collect();
        format!("{short}...")
    } else {
        base.to_string()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_ai_panel(
    ctx: &egui::Context,
    drawer_width: f32,
    page: &mut Page,
    context_summary: &str,
    ollama_host: &mut String,
    allow_remote_ollama: &mut bool,
    llama_server_path: &str,
    llama_model_path: &str,
    llama_port: &mut u16,
    llama_running: bool,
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
            ui.set_max_width((drawer_width - 24.0).max(1.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Assistant").font(serif_font(16.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("x").frame(false)).clicked() {
                        action = AiPanelAction::Close;
                    }
                    if ui.add(egui::Button::new("MCP").frame(false)).clicked() {
                        action = AiPanelAction::OpenMcpHub;
                    }
                    if !state.messages.is_empty()
                        && ui
                            .add(egui::Button::new("Clear").frame(false))
                            .on_hover_text("Clear chat history")
                            .clicked()
                    {
                        action = AiPanelAction::ClearChat;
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
                if ui
                    .small_button("Auto-Detect")
                    .on_hover_text("Scan :8081, :8080 (llama.cpp), :11434 (Ollama), and :1234 (LM Studio)")
                    .clicked()
                {
                    action = AiPanelAction::AutoDetect;
                }
            });

            ui.horizontal(|ui| {
                ui.label(RichText::new("Host:").size(11.5).weak());
                ui.add(
                    egui::TextEdit::singleline(ollama_host)
                        .desired_width(f32::INFINITY)
                        .hint_text("http://127.0.0.1:8081 or http://127.0.0.1:11434"),
                );
            });

            ui.horizontal_wrapped(|ui| {
                for (lbl, preset) in [
                    ("llama.cpp :8081", "http://127.0.0.1:8081"),
                    ("llama.cpp :8080", "http://127.0.0.1:8080"),
                    ("Ollama :11434", "http://127.0.0.1:11434"),
                    ("LM Studio :1234", "http://127.0.0.1:1234/v1"),
                ] {
                    let selected = ollama_host.trim_end_matches('/') == preset;
                    if ui.selectable_label(selected, RichText::new(lbl).size(10.5)).clicked() {
                        *ollama_host = preset.to_string();
                        action = AiPanelAction::CheckOllama;
                    }
                }
            });

            ui.checkbox(allow_remote_ollama, "Allow non-localhost AI host (opt-in)");

            ui.horizontal(|ui| {
                ui.label(RichText::new("Model:").size(11.5).weak());
                if !state.available_models.is_empty() {
                    let selected_preview = if state.selected_model.is_empty() {
                        "Pick...".to_string()
                    } else {
                        short_model_display(&state.selected_model)
                    };
                    egui::ComboBox::from_id_salt("ollama_model_select")
                        .selected_text(selected_preview)
                        .width(142.0)
                        .truncate()
                        .show_ui(ui, |ui| {
                            for m in &state.available_models {
                                ui.selectable_value(
                                    &mut state.selected_model,
                                    m.clone(),
                                    short_model_display(m),
                                );
                            }
                        });
                }
                let edit_w = (ui.available_width()).max(60.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.selected_model)
                        .desired_width(edit_w)
                        .hint_text("Nanbeige4.3 / qwen2.5"),
                );
            });

            // Built-in llama.cpp GGUF Server Launcher
            egui::CollapsingHeader::new(RichText::new("llama.cpp GGUF Server").strong().size(11.5))
                .default_open(state.ollama_connected != Some(true) || llama_running)
                .show(ui, |ui| {
                    let model_name = if llama_model_path.trim().is_empty() {
                        "No .gguf selected".to_string()
                    } else {
                        Path::new(llama_model_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or(llama_model_path)
                            .to_string()
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("GGUF:").size(11.0).weak());
                        ui.label(RichText::new(&model_name).size(11.0))
                            .on_hover_text(llama_model_path);
                        if ui.small_button("Browse .gguf").clicked() {
                            action = AiPanelAction::BrowseGgufModel;
                        }
                    });

                    let srv_label = if llama_server_path.trim().is_empty() {
                        "Not found".to_string()
                    } else {
                        Path::new(llama_server_path)
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("llama-server")
                            .to_string()
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Server:").size(11.0).weak());
                        ui.label(RichText::new(srv_label).size(11.0))
                            .on_hover_text(llama_server_path);
                        if ui.small_button("Exe...").clicked() {
                            action = AiPanelAction::BrowseLlamaServerExe;
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Port:").size(11.0).weak());
                        let mut port_val = (*llama_port).max(1024);
                        if ui
                            .add(egui::DragValue::new(&mut port_val).range(1024..=65535))
                            .changed()
                        {
                            *llama_port = port_val;
                        }
                        if llama_running {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Stop Server").color(Color32::WHITE))
                                        .fill(DANGER),
                                )
                                .clicked()
                            {
                                action = AiPanelAction::StopLlamaServer;
                            }
                        } else if ui
                            .add_enabled(
                                !llama_server_path.trim().is_empty() && !llama_model_path.trim().is_empty(),
                                egui::Button::new(RichText::new("Start Server").color(Color32::WHITE))
                                    .fill(ACCENT),
                            )
                            .clicked()
                        {
                            action = AiPanelAction::StartLlamaServer;
                        }
                    });
                });

            ui.add(egui::Label::new(RichText::new(&state.status_message).size(11.0).weak()).wrap());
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
            ui.label(RichText::new(context_summary).size(10.5).weak());

            ui.add_space(4.0);
            ui.separator();

            let avail_h = (ui.available_height() - 108.0).max(120.0);
            egui::ScrollArea::vertical()
                .max_height(avail_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    if state.messages.is_empty() {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(
                                "Works with llama.cpp (llama-server :8081/:8080), Ollama (:11434), or LM Studio (/v1). Ask a question or pick an action above.",
                            )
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
                                ui.add(egui::Label::new(&msg.content).wrap().selectable(true));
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
                let edit_w = (ui.available_width() - 68.0).max(80.0);
                let prompt_id = egui::Id::new("ai_panel_prompt_input");
                let prompt_focused = ctx.memory(|m| m.focused() == Some(prompt_id));
                let enter_send = prompt_focused
                    && !state.is_busy
                    && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));

                ui.add(
                    egui::TextEdit::multiline(&mut state.prompt_input)
                        .id(prompt_id)
                        .desired_rows(2)
                        .hint_text("Ask about this page... (Enter sends, Shift+Enter newline)")
                        .desired_width(edit_w),
                );

                let mut send_clicked = false;
                if state.is_busy {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Stop").color(Color32::WHITE))
                                .fill(DANGER),
                        )
                        .on_hover_text("Stop generating")
                        .clicked()
                    {
                        action = AiPanelAction::CancelRequest;
                    }
                } else {
                    send_clicked = ui
                        .add_enabled(
                            !state.prompt_input.trim().is_empty(),
                            egui::Button::new(RichText::new("Send").color(Color32::WHITE))
                                .fill(ACCENT),
                        )
                        .clicked();
                }

                if (enter_send || send_clicked) && !state.prompt_input.trim().is_empty() && !state.is_busy
                {
                    let prompt = state.prompt_input.trim().to_string();
                    state.prompt_input.clear();
                    action = AiPanelAction::SendPrompt(prompt);
                }
            });

            ui.add_space(4.0);
            egui::CollapsingHeader::new(RichText::new("Page Transcription").strong().size(11.5))
                .default_open(false)
                .show(ui, |ui| {
                    let mut tr = page.ai_transcription.clone().unwrap_or_default();
                    egui::ScrollArea::vertical()
                        .max_height(110.0)
                        .show(ui, |ui| {
                            if ui
                                .add(
                                    egui::TextEdit::multiline(&mut tr)
                                        .desired_rows(4)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("Transcribed ink or extracted PDF text appears here..."),
                                )
                                .changed()
                            {
                                page.ai_transcription =
                                    if tr.is_empty() { None } else { Some(tr) };
                                page.touch();
                            }
                        });
                });
        });

    action
}
