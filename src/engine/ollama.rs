use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::engine::security::{
    read_bounded_bytes, validate_ollama_host, MAX_OLLAMA_RESPONSE_BYTES,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiMode {
    Transcribe,
    ActionItems,
    SolveMath,
    StudyFlashcards,
    Summarize,
}

impl AiMode {
    pub fn label(self) -> &'static str {
        match self {
            AiMode::Transcribe => "Transcribe Ink",
            AiMode::ActionItems => "Action Items",
            AiMode::SolveMath => "Solve Math",
            AiMode::StudyFlashcards => "Flashcards",
            AiMode::Summarize => "Summarize",
        }
    }

    pub fn prompt_for(self, context: &str) -> String {
        match self {
            AiMode::Transcribe => format!(
                "Transcribe all handwritten ink and visible notes accurately into clean Markdown. Preserve headings, lists, and equations. Context:\n{context}"
            ),
            AiMode::ActionItems => format!(
                "Extract all action items, tasks, deadlines, and owners from these notes as a Markdown checklist (- [ ] ...). Context:\n{context}"
            ),
            AiMode::SolveMath => format!(
                "Read any mathematical expressions or equations in the notes, show step-by-step solutions, and give the final simplified answer. Context:\n{context}"
            ),
            AiMode::StudyFlashcards => format!(
                "Create 5 concise Q&A study flashcards formatted strictly as lines starting with 'Q: ...' followed by 'A: ...' from these notes. Context:\n{context}"
            ),
            AiMode::Summarize => format!(
                "Provide a crisp structured summary with key takeaways and concepts from these notes. Context:\n{context}"
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub is_user: bool,
    pub content: String,
    pub model: Option<String>,
    pub timestamp: i64,
}

pub enum OllamaRequest {
    CheckModels {
        host: String,
        allow_remote: bool,
    },
    Generate {
        host: String,
        allow_remote: bool,
        model: String,
        prompt: String,
        image_base64: Option<String>,
        is_transcription: bool,
    },
}

pub enum OllamaResponse {
    ModelsChecked {
        connected: bool,
        models: Vec<String>,
        error: Option<String>,
    },
    Generated {
        model: String,
        reply: String,
        is_transcription: bool,
        error: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    models: Vec<TagModel>,
}

#[derive(Debug, Deserialize)]
struct TagModel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct GenerateResponse {
    response: Option<String>,
    error: Option<String>,
}

pub struct OllamaClient {
    tx_req: Sender<OllamaRequest>,
    rx_res: Receiver<OllamaResponse>,
}

impl OllamaClient {
    pub fn spawn() -> Self {
        let (tx_req, rx_req) = mpsc::channel::<OllamaRequest>();
        let (tx_res, rx_res) = mpsc::channel::<OllamaResponse>();

        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(4))
                .timeout_read(Duration::from_secs(90))
                .build();

            while let Ok(req) = rx_req.recv() {
                match req {
                    OllamaRequest::CheckModels { host, allow_remote } => {
                        let base = match validate_ollama_host(&host, allow_remote) {
                            Ok(b) => b,
                            Err(err) => {
                                let _ = tx_res.send(OllamaResponse::ModelsChecked {
                                    connected: false,
                                    models: Vec::new(),
                                    error: Some(err),
                                });
                                continue;
                            }
                        };
                        let url = format!("{base}/api/tags");
                        let res = match agent.get(&url).call() {
                            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
                                .and_then(|b| {
                                    serde_json::from_slice::<TagsResponse>(&b)
                                        .map_err(|e| format!("Invalid Ollama response: {e}"))
                                }) {
                                Ok(parsed) => OllamaResponse::ModelsChecked {
                                    connected: true,
                                    models: parsed.models.into_iter().map(|m| m.name).collect(),
                                    error: None,
                                },
                                Err(err) => OllamaResponse::ModelsChecked {
                                    connected: false,
                                    models: Vec::new(),
                                    error: Some(err),
                                },
                            },
                            Err(e) => OllamaResponse::ModelsChecked {
                                connected: false,
                                models: Vec::new(),
                                error: Some(format!(
                                    "Ollama offline at {base} ({e}). Start Ollama with `ollama serve`."
                                )),
                            },
                        };
                        let _ = tx_res.send(res);
                    }
                    OllamaRequest::Generate {
                        host,
                        allow_remote,
                        model,
                        prompt,
                        image_base64,
                        is_transcription,
                    } => {
                        let base = match validate_ollama_host(&host, allow_remote) {
                            Ok(b) => b,
                            Err(err) => {
                                let _ = tx_res.send(OllamaResponse::Generated {
                                    model,
                                    reply: String::new(),
                                    is_transcription,
                                    error: Some(err),
                                });
                                continue;
                            }
                        };
                        let url = format!("{base}/api/generate");
                        let mut body = serde_json::json!({
                            "model": model,
                            "prompt": prompt,
                            "stream": false,
                        });
                        if let Some(img) = image_base64 {
                            body["images"] = serde_json::json!([img]);
                        }

                        let res = match agent.post(&url).send_json(body) {
                            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
                                .and_then(|b| {
                                    serde_json::from_slice::<GenerateResponse>(&b)
                                        .map_err(|e| format!("Decode error: {e}"))
                                }) {
                                Ok(parsed) => {
                                    if let Some(err) = parsed.error {
                                        OllamaResponse::Generated {
                                            model,
                                            reply: String::new(),
                                            is_transcription,
                                            error: Some(err),
                                        }
                                    } else {
                                        OllamaResponse::Generated {
                                            model,
                                            reply: parsed.response.unwrap_or_default().trim().to_string(),
                                            is_transcription,
                                            error: None,
                                        }
                                    }
                                }
                                Err(err) => OllamaResponse::Generated {
                                    model,
                                    reply: String::new(),
                                    is_transcription,
                                    error: Some(err),
                                },
                            },
                            Err(e) => OllamaResponse::Generated {
                                model,
                                reply: String::new(),
                                is_transcription,
                                error: Some(format!(
                                    "Could not reach Ollama at {base} ({e}). Ensure `ollama serve` is running and the model is pulled."
                                )),
                            },
                        };
                        let _ = tx_res.send(res);
                    }
                }
            }
        });

        Self { tx_req, rx_res }
    }

    pub fn check_models(&self, host: &str, allow_remote: bool) {
        let _ = self.tx_req.send(OllamaRequest::CheckModels {
            host: host.to_string(),
            allow_remote,
        });
    }

    pub fn generate(
        &self,
        host: &str,
        allow_remote: bool,
        model: &str,
        prompt: String,
        image_base64: Option<String>,
        is_transcription: bool,
    ) {
        let _ = self.tx_req.send(OllamaRequest::Generate {
            host: host.to_string(),
            allow_remote,
            model: model.to_string(),
            prompt,
            image_base64,
            is_transcription,
        });
    }

    pub fn try_recv(&self) -> Option<OllamaResponse> {
        self.rx_res.try_recv().ok()
    }
}

pub fn pick_vision_model(available: &[String], preferred: &str) -> String {
    let vision_keywords = ["moondream", "llava", "vision", "qwen2.5vl", "minicpm-v"];
    if !preferred.is_empty()
        && available.iter().any(|m| m == preferred)
        && vision_keywords.iter().any(|k| preferred.to_lowercase().contains(k))
    {
        return preferred.to_string();
    }
    for kw in vision_keywords {
        if let Some(found) = available.iter().find(|m| m.to_lowercase().contains(kw)) {
            return found.clone();
        }
    }
    available
        .first()
        .cloned()
        .unwrap_or_else(|| preferred.to_string())
}

pub fn pick_chat_model(available: &[String], preferred: &str) -> String {
    if !preferred.is_empty() && available.iter().any(|m| m == preferred) {
        return preferred.to_string();
    }
    for kw in ["llama3.2", "llama3", "qwen", "mistral", "gemma"] {
        if let Some(found) = available.iter().find(|m| m.to_lowercase().contains(kw)) {
            return found.clone();
        }
    }
    available
        .first()
        .cloned()
        .unwrap_or_else(|| preferred.to_string())
}
