use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use url::Url;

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
    AutoDetect {
        allow_remote: bool,
        preferred_port: u16,
    },
    Generate {
        host: String,
        allow_remote: bool,
        model: String,
        prompt: String,
        history: Vec<ChatMessage>,
        image_base64: Option<String>,
        is_transcription: bool,
    },
}

pub enum OllamaResponse {
    ModelsChecked {
        connected: bool,
        models: Vec<String>,
        detected_host: Option<String>,
        error: Option<String>,
    },
    StreamToken {
        token: String,
    },
    StreamFinished {
        model: String,
        is_transcription: bool,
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
    #[serde(default)]
    reasoning_content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OpenAiError {
    message: String,
}

/// Normalize `http://localhost...` to `http://127.0.0.1...` so Windows avoids IPv6 `::1` connect timeouts.
pub fn normalize_local_loopback(url: &str) -> String {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    for (prefix, scheme) in [("http://localhost", "http://127.0.0.1"), ("https://localhost", "https://127.0.0.1")] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest.is_empty() || rest.starts_with(':') || rest.starts_with('/') {
                let tail = &trimmed[prefix.len()..];
                return format!("{scheme}{tail}");
            }
        }
    }
    trimmed.to_string()
}

/// True when the user configured an explicit OpenAI-compatible `/v1` base URL
/// (for example LM Studio `http://127.0.0.1:1234/v1` or llama-server `/v1`).
pub fn is_openai_compat_url(base: &str) -> bool {
    base.trim_end_matches('/').to_ascii_lowercase().ends_with("/v1")
}

fn prefers_openai_first(base: &str) -> bool {
    if is_openai_compat_url(base) {
        return true;
    }
    Url::parse(base)
        .ok()
        .and_then(|u| u.port())
        .is_some_and(|p| p != 11434)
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

fn build_openai_chat_body_with_history(
    model: &str,
    prompt: &str,
    history: &[ChatMessage],
    image_base64: Option<&str>,
    stream: bool,
) -> serde_json::Value {
    let mut messages: Vec<serde_json::Value> = Vec::new();
    let keep = history.len().saturating_sub(6);
    for msg in &history[keep..] {
        if msg.content.trim().is_empty() {
            continue;
        }
        messages.push(serde_json::json!({
            "role": if msg.is_user { "user" } else { "assistant" },
            "content": msg.content,
        }));
    }
    let content = if let Some(img) = image_base64 {
        serde_json::json!([
            { "type": "text", "text": prompt },
            { "type": "image_url", "image_url": { "url": format!("data:image/png;base64,{img}") } }
        ])
    } else {
        serde_json::json!(prompt)
    };
    messages.push(serde_json::json!({ "role": "user", "content": content }));
    serde_json::json!({
        "model": model,
        "messages": messages,
        "stream": stream
    })
}

pub fn parse_sse_delta_line(line: &str) -> Option<Result<Option<String>, String>> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return None;
    }
    let data = trimmed.strip_prefix("data:")?.trim();
    if data == "[DONE]" {
        return Some(Ok(None));
    }
    let val: serde_json::Value = match serde_json::from_str(data) {
        Ok(v) => v,
        Err(e) => return Some(Err(format!("SSE decode error: {e}"))),
    };
    if let Some(err) = val.get("error").and_then(|e| e.get("message")).and_then(|m| m.as_str()) {
        return Some(Err(err.to_string()));
    }
    let delta = val
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|arr| arr.first())
        .and_then(|first| first.get("delta"));
    let tok = delta
        .and_then(|d| d.get("content"))
        .and_then(|s| s.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            delta
                .and_then(|d| d.get("reasoning_content"))
                .and_then(|s| s.as_str())
                .filter(|s| !s.is_empty())
        });
    Some(Ok(tok.map(|s| s.to_string())))
}

pub fn parse_ollama_ndjson_line(line: &str) -> Option<Result<(Option<String>, bool), String>> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(e) => return Some(Err(format!("NDJSON decode error: {e}"))),
    };
    if let Some(err) = val.get("error").and_then(|e| e.as_str()) {
        return Some(Err(err.to_string()));
    }
    let tok = val
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|s| s.as_str())
        .or_else(|| val.get("response").and_then(|s| s.as_str()))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let done = val.get("done").and_then(|d| d.as_bool()).unwrap_or(false);
    Some(Ok((tok, done)))
}

fn check_models_with_agent(agent: &ureq::Agent, base: &str) -> OllamaResponse {
    let base_norm = normalize_local_loopback(base);
    let base_trimmed = base_norm.trim_end_matches('/');
    let candidates: Vec<String> = if is_openai_compat_url(base_trimmed) {
        vec![format!("{base_trimmed}/models")]
    } else if prefers_openai_first(base_trimmed) {
        vec![
            format!("{base_trimmed}/v1/models"),
            format!("{base_trimmed}/api/tags"),
        ]
    } else {
        vec![
            format!("{base_trimmed}/api/tags"),
            format!("{base_trimmed}/v1/models"),
        ]
    };

    let mut last_err = None;
    let mut server_loading = false;
    for url in candidates {
        match agent.get(&url).call() {
            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
                .and_then(|b| parse_models_response(&b))
            {
                Ok(models) => {
                    return OllamaResponse::ModelsChecked {
                        connected: true,
                        models,
                        detected_host: Some(base_trimmed.to_string()),
                        error: None,
                    };
                }
                Err(err) => last_err = Some(err),
            },
            Err(ureq::Error::Status(503, _)) => {
                server_loading = true;
                last_err = Some("503 loading model".to_string());
            }
            Err(e) => last_err = Some(format!("{e}")),
        }
    }

    if !is_openai_compat_url(base_trimmed) {
        match agent.get(&format!("{base_trimmed}/health")).call() {
            Ok(resp) => {
                if let Ok(bytes) = read_bounded_bytes(resp.into_reader(), 16 * 1024) {
                    let s = String::from_utf8_lossy(&bytes);
                    if s.contains("loading model") {
                        server_loading = true;
                    }
                }
            }
            Err(ureq::Error::Status(503, _)) => {
                server_loading = true;
            }
            Err(_) => {}
        }
    }

    let err_msg = if server_loading {
        "llama.cpp server detected — model is still loading, click Check again in a few seconds.".to_string()
    } else {
        format!(
            "Local AI offline at {base_trimmed} ({}). Start llama.cpp server below or Ollama (:11434).",
            last_err.unwrap_or_else(|| "no response".to_string())
        )
    };

    OllamaResponse::ModelsChecked {
        connected: false,
        models: Vec::new(),
        detected_host: None,
        error: Some(err_msg),
    }
}

fn auto_detect_with_agent(
    probe_agent: &ureq::Agent,
    allow_remote: bool,
    preferred_port: u16,
) -> OllamaResponse {
    let mut raw_candidates = vec![
        format!("http://127.0.0.1:{preferred_port}"),
        "http://127.0.0.1:8081".to_string(),
        "http://127.0.0.1:8080".to_string(),
        "http://127.0.0.1:11434".to_string(),
        "http://127.0.0.1:1234/v1".to_string(),
    ];
    let mut seen = Vec::new();
    raw_candidates.retain(|c| {
        if seen.contains(c) {
            false
        } else {
            seen.push(c.clone());
            true
        }
    });

    for candidate in &raw_candidates {
        if let Ok(base) = validate_ollama_host(candidate, allow_remote) {
            let res = check_models_with_agent(probe_agent, &base);
            if let OllamaResponse::ModelsChecked {
                connected: true, ..
            } = res
            {
                return res;
            }
        }
    }

    OllamaResponse::ModelsChecked {
        connected: false,
        models: Vec::new(),
        detected_host: None,
        error: Some(format!(
            "No local AI server responded on :{preferred_port}, :8081, :8080, :11434, or :1234. Start llama.cpp GGUF server below or run Ollama."
        )),
    }
}

pub fn parse_openai_chat_reply(bytes: &[u8]) -> Result<String, String> {
    let parsed: OpenAiChatResponse =
        serde_json::from_slice(bytes).map_err(|e| format!("Decode error: {e}"))?;
    if let Some(err) = parsed.error {
        return Err(err.message);
    }
    let msg = parsed
        .choices
        .and_then(|mut c| c.pop())
        .and_then(|c| c.message);
    let text = match msg {
        Some(m) => {
            let primary = m.content.unwrap_or_default();
            if primary.trim().is_empty() {
                m.reasoning_content.unwrap_or_default()
            } else {
                primary
            }
        }
        None => String::new(),
    };
    Ok(text.trim().to_string())
}

#[allow(clippy::too_many_arguments)]
fn generate_streaming_with_agent(
    agent: &ureq::Agent,
    base: &str,
    model: String,
    prompt: &str,
    history: &[ChatMessage],
    image_base64: Option<String>,
    is_transcription: bool,
    cancel: &AtomicBool,
    tx_res: &Sender<OllamaResponse>,
) {
    let base_norm = normalize_local_loopback(base);
    let base_trimmed = base_norm.trim_end_matches('/');
    let use_openai = is_openai_compat_url(base_trimmed);
    let openai_first = prefers_openai_first(base_trimmed);

    if !openai_first {
        let url = format!("{base_trimmed}/api/chat");
        let mut messages: Vec<serde_json::Value> = Vec::new();
        let keep = history.len().saturating_sub(6);
        for msg in &history[keep..] {
            if msg.content.trim().is_empty() {
                continue;
            }
            messages.push(serde_json::json!({
                "role": if msg.is_user { "user" } else { "assistant" },
                "content": msg.content,
            }));
        }
        let mut user_msg = serde_json::json!({ "role": "user", "content": prompt });
        if let Some(ref img) = image_base64 {
            user_msg["images"] = serde_json::json!([img]);
        }
        messages.push(user_msg);
        let body = serde_json::json!({
            "model": &model,
            "messages": messages,
            "stream": true,
        });
        match agent.post(&url).send_json(body) {
            Ok(resp) => {
                let reader = BufReader::new(resp.into_reader());
                let mut total_bytes = 0usize;
                for line_res in reader.lines() {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = tx_res.send(OllamaResponse::StreamFinished {
                            model,
                            is_transcription,
                        });
                        return;
                    }
                    let Ok(line) = line_res else {
                        break;
                    };
                    if let Some(parsed) = parse_ollama_ndjson_line(&line) {
                        match parsed {
                            Ok((Some(tok), done)) => {
                                total_bytes += tok.len();
                                if total_bytes > MAX_OLLAMA_RESPONSE_BYTES {
                                    break;
                                }
                                let _ = tx_res.send(OllamaResponse::StreamToken { token: tok });
                                if done {
                                    break;
                                }
                            }
                            Ok((None, true)) => break,
                            Ok((None, false)) => {}
                            Err(err) => {
                                let _ = tx_res.send(OllamaResponse::Generated {
                                    model,
                                    reply: String::new(),
                                    is_transcription,
                                    error: Some(err),
                                });
                                return;
                            }
                        }
                    }
                }
                let _ = tx_res.send(OllamaResponse::StreamFinished {
                    model,
                    is_transcription,
                });
                return;
            }
            Err(ureq::Error::Status(404 | 405, _)) => {}
            Err(e) => {
                let _ = tx_res.send(OllamaResponse::Generated {
                    model,
                    reply: String::new(),
                    is_transcription,
                    error: Some(format!(
                        "Could not reach local AI at {base_trimmed} ({e}). Start llama.cpp server or Ollama."
                    )),
                });
                return;
            }
        }
    }

    let chat_url = if use_openai {
        format!("{base_trimmed}/chat/completions")
    } else {
        format!("{base_trimmed}/v1/chat/completions")
    };
    let send_openai = |img: Option<&str>| -> Result<OllamaResponse, Box<ureq::Error>> {
        let chat_body = build_openai_chat_body_with_history(&model, prompt, history, img, true);
        let resp = agent.post(&chat_url).send_json(chat_body).map_err(Box::new)?;
        let content_type = resp.content_type().to_ascii_lowercase();
        if content_type.contains("application/json") {
            return match read_bounded_bytes(resp.into_reader(), MAX_OLLAMA_RESPONSE_BYTES)
                .and_then(|b| parse_openai_chat_reply(&b))
            {
                Ok(reply) => Ok(OllamaResponse::Generated {
                    model: model.clone(),
                    reply,
                    is_transcription,
                    error: None,
                }),
                Err(err) => Ok(OllamaResponse::Generated {
                    model: model.clone(),
                    reply: String::new(),
                    is_transcription,
                    error: Some(err),
                }),
            };
        }
        let reader = BufReader::new(resp.into_reader());
        let mut total_bytes = 0usize;
        for line_res in reader.lines() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let Ok(line) = line_res else {
                break;
            };
            if let Some(parsed) = parse_sse_delta_line(&line) {
                match parsed {
                    Ok(Some(tok)) => {
                        total_bytes += tok.len();
                        if total_bytes > MAX_OLLAMA_RESPONSE_BYTES {
                            break;
                        }
                        let _ = tx_res.send(OllamaResponse::StreamToken { token: tok });
                    }
                    Ok(None) => break,
                    Err(err) => {
                        return Ok(OllamaResponse::Generated {
                            model: model.clone(),
                            reply: String::new(),
                            is_transcription,
                            error: Some(err),
                        });
                    }
                }
            }
        }
        Ok(OllamaResponse::StreamFinished {
            model: model.clone(),
            is_transcription,
        })
    };

    let outcome = match send_openai(image_base64.as_deref()) {
        Ok(res) => res,
        Err(err_box) if matches!(*err_box, ureq::Error::Status(400 | 422 | 500, _)) && image_base64.is_some() => {
            match send_openai(None) {
                Ok(res) => res,
                Err(e) => OllamaResponse::Generated {
                    model,
                    reply: String::new(),
                    is_transcription,
                    error: Some(format!(
                        "Local AI error at {chat_url} ({e}). Check loaded model and server logs."
                    )),
                },
            }
        }
        Err(e) => OllamaResponse::Generated {
            model,
            reply: String::new(),
            is_transcription,
            error: Some(format!(
                "Could not reach local AI at {chat_url} ({e}). Check the server URL and loaded model name."
            )),
        },
    };
    let _ = tx_res.send(outcome);
}

pub struct OllamaClient {
    tx_req: Sender<OllamaRequest>,
    rx_res: Receiver<OllamaResponse>,
    cancel_flag: Arc<AtomicBool>,
}

impl OllamaClient {
    pub fn spawn() -> Self {
        let (tx_req, rx_req) = mpsc::channel::<OllamaRequest>();
        let (tx_res, rx_res) = mpsc::channel::<OllamaResponse>();
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let worker_cancel = Arc::clone(&cancel_flag);

        std::thread::spawn(move || {
            let probe_agent = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_millis(1500))
                .timeout_read(Duration::from_millis(4000))
                .build();
            let gen_agent = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(4))
                .timeout_read(Duration::from_secs(180))
                .build();

            while let Ok(req) = rx_req.recv() {
                match req {
                    OllamaRequest::CheckModels { host, allow_remote } => {
                        let norm = normalize_local_loopback(&host);
                        let res = match validate_ollama_host(&norm, allow_remote) {
                            Ok(base) => check_models_with_agent(&probe_agent, &base),
                            Err(err) => OllamaResponse::ModelsChecked {
                                connected: false,
                                models: Vec::new(),
                                detected_host: None,
                                error: Some(err),
                            },
                        };
                        let _ = tx_res.send(res);
                    }
                    OllamaRequest::AutoDetect {
                        allow_remote,
                        preferred_port,
                    } => {
                        let res = auto_detect_with_agent(&probe_agent, allow_remote, preferred_port);
                        let _ = tx_res.send(res);
                    }
                    OllamaRequest::Generate {
                        host,
                        allow_remote,
                        model,
                        prompt,
                        history,
                        image_base64,
                        is_transcription,
                    } => {
                        let norm = normalize_local_loopback(&host);
                        match validate_ollama_host(&norm, allow_remote) {
                            Ok(base) => generate_streaming_with_agent(
                                &gen_agent,
                                &base,
                                model,
                                &prompt,
                                &history,
                                image_base64,
                                is_transcription,
                                &worker_cancel,
                                &tx_res,
                            ),
                            Err(err) => {
                                let _ = tx_res.send(OllamaResponse::Generated {
                                    model,
                                    reply: String::new(),
                                    is_transcription,
                                    error: Some(err),
                                });
                            }
                        }
                    }
                }
            }
        });

        Self {
            tx_req,
            rx_res,
            cancel_flag,
        }
    }

    pub fn cancel_active(&self) {
        self.cancel_flag.store(true, Ordering::Relaxed);
    }

    pub fn check_models(&self, host: &str, allow_remote: bool) {
        let _ = self.tx_req.send(OllamaRequest::CheckModels {
            host: host.to_string(),
            allow_remote,
        });
    }

    pub fn auto_detect(&self, allow_remote: bool, preferred_port: u16) {
        let _ = self.tx_req.send(OllamaRequest::AutoDetect {
            allow_remote,
            preferred_port,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate(
        &self,
        host: &str,
        allow_remote: bool,
        model: &str,
        prompt: String,
        history: Vec<ChatMessage>,
        image_base64: Option<String>,
        is_transcription: bool,
    ) {
        self.cancel_flag.store(false, Ordering::Relaxed);
        let _ = self.tx_req.send(OllamaRequest::Generate {
            host: host.to_string(),
            allow_remote,
            model: model.to_string(),
            prompt,
            history,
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
    for kw in ["nanbeige", "llama3.2", "llama3", "qwen", "mistral", "gemma"] {
        if let Some(found) = available.iter().find(|m| m.to_lowercase().contains(kw)) {
            return found.clone();
        }
    }
    available
        .first()
        .cloned()
        .unwrap_or_else(|| preferred.to_string())
}

/// Manages a local `llama.cpp` (`llama-server`) child process so GGUF models like Nanbeige 4.3
/// can be started/stopped directly from Omninotes without needing Ollama.
#[derive(Default)]
pub struct LlamaServerManager {
    child: Option<Child>,
    pub active_port: Option<u16>,
    pub active_model: Option<String>,
}

impl LlamaServerManager {
    pub fn is_running(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => true,
            _ => {
                self.child = None;
                self.active_port = None;
                self.active_model = None;
                false
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.active_port = None;
        self.active_model = None;
    }

    pub fn start(
        &mut self,
        server_exe: &Path,
        model_gguf: &Path,
        port: u16,
    ) -> Result<String, String> {
        if !server_exe.is_file() {
            return Err(format!(
                "llama-server executable not found at {}",
                server_exe.display()
            ));
        }
        if !model_gguf.is_file() {
            return Err(format!(
                "GGUF model file not found at {}",
                model_gguf.display()
            ));
        }
        let port = if port == 0 { 8081 } else { port };
        self.stop();

        let mut cmd = Command::new(server_exe);
        cmd.arg("-m")
            .arg(model_gguf)
            .arg("--host")
            .arg("127.0.0.1")
            .arg("--port")
            .arg(port.to_string())
            .arg("-ngl")
            .arg("99")
            .arg("-fa")
            .arg("on")
            .arg("-ctk")
            .arg("q4_0")
            .arg("-ctv")
            .arg("q4_0")
            .arg("-np")
            .arg("1")
            .arg("-c")
            .arg("16384")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed starting llama-server: {e}"))?;

        let stderr_tail: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(20)));
        if let Some(stderr) = child.stderr.take() {
            let tail = Arc::clone(&stderr_tail);
            std::thread::spawn(move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        if let Ok(mut guard) = tail.lock() {
                            if guard.len() >= 20 {
                                guard.pop_front();
                            }
                            guard.push_back(trimmed.to_string());
                        }
                    }
                }
            });
        }

        std::thread::sleep(Duration::from_millis(250));
        if let Ok(Some(status)) = child.try_wait() {
            let last_err = stderr_tail
                .lock()
                .ok()
                .and_then(|g| g.back().cloned())
                .unwrap_or_default();
            return if last_err.is_empty() {
                Err(format!(
                    "llama-server exited immediately with status {status}. Verify GPU/GGUF compatibility."
                ))
            } else {
                Err(format!(
                    "llama-server exited ({status}): {last_err}"
                ))
            };
        }

        let model_label = model_gguf
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("local-gguf")
            .to_string();
        self.child = Some(child);
        self.active_port = Some(port);
        self.active_model = Some(model_label);
        Ok(format!("http://127.0.0.1:{port}"))
    }
}

impl Drop for LlamaServerManager {
    fn drop(&mut self) {
        self.stop();
    }
}

fn find_in_dir_recursive(dir: &Path, depth: usize, matcher: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    if depth == 0 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            find_in_dir_recursive(&path, depth - 1, matcher, out);
        } else if matcher(&path) {
            out.push(path);
        }
    }
}

/// Discover `llama-server` executable in `PATH` or standard WinGet / local install folders.
pub fn auto_discover_llama_server() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    };

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    #[cfg(windows)]
    {
        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            let winget_root = PathBuf::from(&local_app).join("Microsoft\\WinGet\\Packages");
            if let Ok(entries) = std::fs::read_dir(&winget_root) {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if name.to_string_lossy().to_ascii_lowercase().contains("llamacpp") {
                        let cand = entry.path().join(exe_name);
                        if cand.is_file() {
                            return Some(cand);
                        }
                    }
                }
            }
        }
    }

    None
}

/// Discover downloaded `.gguf` models on disk, prioritizing `nanbeige` first.
pub fn auto_discover_gguf_models() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from);
    if let Some(h) = home {
        let is_gguf = |p: &Path| {
            p.extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
        };
        find_in_dir_recursive(&h.join("models"), 3, &is_gguf, &mut found);
        find_in_dir_recursive(&h.join("Downloads"), 2, &is_gguf, &mut found);
    }
    found.sort_by_key(|p| {
        let lower = p.to_string_lossy().to_ascii_lowercase();
        let priority = if lower.contains("nanbeige") { 0u8 } else { 1u8 };
        (priority, lower)
    });
    found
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
    fn normalizes_localhost_to_ipv4_loopback() {
        assert_eq!(
            normalize_local_loopback("http://localhost:11434"),
            "http://127.0.0.1:11434"
        );
        assert_eq!(
            normalize_local_loopback("HTTP://LOCALHOST:8081/v1"),
            "http://127.0.0.1:8081/v1"
        );
        assert_eq!(
            normalize_local_loopback("http://127.0.0.1:8081"),
            "http://127.0.0.1:8081"
        );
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
    fn parses_openai_chat_completion_reply_and_reasoning_fallback() {
        let raw = br#"{"choices":[{"message":{"content":"  Hello from local LLM!  "}}]}"#;
        assert_eq!(parse_openai_chat_reply(raw).unwrap(), "Hello from local LLM!");

        let reasoning = br#"{"choices":[{"message":{"content":"","reasoning_content":"  Step-by-step Nanbeige answer.  "}}]}"#;
        assert_eq!(
            parse_openai_chat_reply(reasoning).unwrap(),
            "Step-by-step Nanbeige answer."
        );
    }

    #[test]
    fn pick_chat_model_prefers_nanbeige() {
        let avail = vec![
            "llama3.2:1b".to_string(),
            "Nanbeige4.3-3B-Uncensored-Q4_K_M.gguf".to_string(),
        ];
        assert_eq!(
            pick_chat_model(&avail, ""),
            "Nanbeige4.3-3B-Uncensored-Q4_K_M.gguf"
        );
    }

    #[test]
    fn parses_sse_and_ndjson_streaming_chunks_and_history_body() {
        let sse = r#"data: {"choices":[{"delta":{"content":"Hi"}}]}"#;
        assert_eq!(parse_sse_delta_line(sse), Some(Ok(Some("Hi".to_string()))));
        assert_eq!(parse_sse_delta_line("data: [DONE]"), Some(Ok(None)));

        let nd = r#"{"message":{"content":" there"},"done":false}"#;
        assert_eq!(
            parse_ollama_ndjson_line(nd),
            Some(Ok((Some(" there".to_string()), false)))
        );
        let nd_done = r#"{"done":true}"#;
        assert_eq!(parse_ollama_ndjson_line(nd_done), Some(Ok((None, true))));

        let hist = vec![
            ChatMessage { is_user: true, content: "Q1".into(), model: None, timestamp: 1 },
            ChatMessage { is_user: false, content: "A1".into(), model: Some("m".into()), timestamp: 2 },
        ];
        let body = build_openai_chat_body_with_history("m", "Q2", &hist, None, true);
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"].as_array().unwrap().len(), 3);
    }
}
