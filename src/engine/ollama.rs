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

#[derive(Debug, Deserialize)]
struct OpenAiModelsResponse {
    data: Vec<OpenAiModel>,
}

#[derive(Debug, Deserialize)]
struct OpenAiModel {
    id: String,
}

#[derive(Debug, Deserialize)]
struct OpenAiChatResponse {
    choices: Option<Vec<OpenAiChoice>>,
    error: Option<OpenAiError>,
}

#[derive(Debug, Deserialize)]
struct OpenAiChoice {
    message: Option<OpenAiMessage>,
}

#[derive(Debug, Deserialize)]
struct OpenAiMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiError {
    message: String,
}

/// True when the user configured an explicit OpenAI-compatible `/v1` base URL
/// (for example LM Studio `http://localhost:1234/v1` or llama-server `/v1`).
pub fn is_openai_compat_url(base: &str) -> bool {
    base.trim_end_matches('/').to_ascii_lowercase().ends_with("/v1")
}

/// Parses model IDs from either Ollama `/api/tags` JSON or OpenAI `/v1/models` JSON.
pub fn parse_models_response(bytes: &[u8]) -> Result<Vec<String>, String> {
    if let Ok(parsed) = serde_json::from_slice::<TagsResponse>(bytes) {
        return Ok(parsed.models.into_iter().map(|m| m.name).collect());
    }
    if let Ok(parsed) = serde_json::from_slice::<OpenAiModelsResponse>(bytes) {
        return Ok(parsed.data.into_iter().map(|m| m.id).collect());
    }
    Err("Unrecognized local AI models response (expected Ollama /api/tags or OpenAI /v1/models)".to_string())
}

fn build_openai_chat_body(model: &str, prompt: &str, image_base64: Option<&str>) -> serde_json::Value {
    let content = if let Some(img) = image_base64 {
        serde_json::json!([
            { "type": "text", "text": prompt },
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{img}") } }
        ])
    } else {
        serde_json::json!(prompt)
    };
    serde_json::json!({
        "model": model,
        "messages": [{ "role": "user", "content": content }],
        "stream": false
    })
}

fn check_models_with_agent(agent: &ureq::Agent, base: &str) -> OllamaResponse {
    let base_trimmed = base.trim_end_matches('/');
    let candidates: Vec<String> = if is_openai_compat_url(base_trimmed) {
        vec![format!("{base_trimmed}/models")]
    } else {
        vec![
            format!("{base_trimmed}/api/tags"),
            format!("{base_trimmed}/v1/models"),
        ]
    };

    let mut last_err = None;
    for url in candidates {
        match agent.get(&url).call() {
            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
                .and_then(|b| parse_models_response(&b))
            {
                Ok(models) => {
                    return OllamaResponse::ModelsChecked {
                        connected: true,
                        models,
                        error: None,
                    };
                }
                Err(err) => last_err = Some(err),
            },
            Err(e) => last_err = Some(format!("{e}")),
        }
    }

    OllamaResponse::ModelsChecked {
        connected: false,
        models: Vec::new(),
        error: Some(format!(
            "Local AI offline at {base_trimmed} ({}). Start Ollama or an OpenAI-compatible server.",
            last_err.unwrap_or_else(|| "no response".to_string())
        )),
    }
}

fn parse_openai_chat_reply(bytes: &[u8]) -> Result<String, String> {
    let parsed: OpenAiChatResponse =
        serde_json::from_slice(bytes).map_err(|e| format!("Decode error: {e}"))?;
    if let Some(err) = parsed.error {
        return Err(err.message);
    }
    let text = parsed
        .choices
        .and_then(|mut c| c.pop())
        .and_then(|c| c.message)
        .and_then(|m| m.content)
        .unwrap_or_default();
    Ok(text.trim().to_string())
}

fn generate_with_agent(
    agent: &ureq::Agent,
    base: &str,
    model: String,
    prompt: &str,
    image_base64: Option<String>,
    is_transcription: bool,
) -> OllamaResponse {
    let base_trimmed = base.trim_end_matches('/');
    let use_openai = is_openai_compat_url(base_trimmed);

    if !use_openai {
        let url = format!("{base_trimmed}/api/generate");
        let mut body = serde_json::json!({
            "model": &model,
            "prompt": prompt,
            "stream": false,
        });
        if let Some(ref img) = image_base64 {
            body["images"] = serde_json::json!([img]);
        }
        match agent.post(&url).send_json(body) {
            Ok(resp) => {
                match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES).and_then(|b| {
                    serde_json::from_slice::<GenerateResponse>(&b)
                        .map_err(|e| format!("Decode error: {e}"))
                }) {
                    Ok(parsed) => {
                        if let Some(err) = parsed.error {
                            return OllamaResponse::Generated {
                                model,
                                reply: String::new(),
                                is_transcription,
                                error: Some(err),
                            };
                        }
                        return OllamaResponse::Generated {
                            model,
                            reply: parsed.response.unwrap_or_default().trim().to_string(),
                            is_transcription,
                            error: None,
                        };
                    }
                    Err(err) => {
                        return OllamaResponse::Generated {
                            model,
                            reply: String::new(),
                            is_transcription,
                            error: Some(err),
                        };
                    }
                }
            }
            // Fall through to OpenAI `/v1/chat/completions` when Ollama route returns 404/405.
            Err(ureq::Error::Status(404 | 405, _)) => {}
            Err(e) => {
                return OllamaResponse::Generated {
                    model,
                    reply: String::new(),
                    is_transcription,
                    error: Some(format!(
                        "Could not reach local AI at {base_trimmed} ({e}). Ensure Ollama or LM Studio / llama-server is running."
                    )),
                };
            }
        }
    }

    let chat_url = if use_openai {
        format!("{base_trimmed}/chat/completions")
    } else {
        format!("{base_trimmed}/v1/chat/completions")
    };
    let chat_body = build_openai_chat_body(&model, prompt, image_base64.as_deref());
    match agent.post(&chat_url).send_json(chat_body) {
        Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
            .and_then(|b| parse_openai_chat_reply(&b))
        {
            Ok(reply) => OllamaResponse::Generated {
                model,
                reply,
                is_transcription,
                error: None,
            },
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
                "Could not reach local AI at {chat_url} ({e}). Check the server URL and loaded model name."
            )),
        },
    }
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
                .timeout_read(Duration::from_secs(180))
                .build();

            while let Ok(req) = rx_req.recv() {
                match req {
                    OllamaRequest::CheckModels { host, allow_remote } => {
                        let res = match validate_ollama_host(&host, allow_remote) {
                            Ok(base) => check_models_with_agent(&agent, &base),
                            Err(err) => OllamaResponse::ModelsChecked {
                                connected: false,
                                models: Vec::new(),
                                error: Some(err),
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
                        let res = match validate_ollama_host(&host, allow_remote) {
                            Ok(base) => generate_with_agent(
                                &agent,
                                &base,
                                model,
                                &prompt,
                                image_base64,
                                is_transcription,
                            ),
                            Err(err) => OllamaResponse::Generated {
                                model,
                                reply: String::new(),
                                is_transcription,
                                error: Some(err),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_openai_compatible_base_urls() {
        assert!(is_openai_compat_url("http://localhost:1234/v1"));
        assert!(is_openai_compat_url("http://127.0.0.1:8080/V1/"));
        assert!(!is_openai_compat_url("http://localhost:11434"));
    }

    #[test]
    fn parses_both_ollama_and_openai_model_lists() {
        let ollama = br#"{"models":[{"name":"qwen2.5:3b-instruct"},{"name":"moondream:latest"}]}"#;
        assert_eq!(
            parse_models_response(ollama).unwrap(),
            vec!["qwen2.5:3b-instruct", "moondream:latest"]
        );

        let openai = br#"{"data":[{"id":"nanbeige-4.3"},{"id":"qwen2.5"}]}"#;
        assert_eq!(
            parse_models_response(openai).unwrap(),
            vec!["nanbeige-4.3", "qwen2.5"]
        );
    }

    #[test]
    fn parses_openai_chat_completion_reply() {
        let raw = br#"{"choices":[{"message":{"content":"  Hello from local LLM!  "}}]}"#;
        assert_eq!(parse_openai_chat_reply(raw).unwrap(), "Hello from local LLM!");
    }
}
