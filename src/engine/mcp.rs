use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::security::{
    read_bounded_bytes, validate_mcp_endpoint, validate_public_url, MAX_MATH_DEPTH,
    MAX_MATH_EXPR_LEN, MAX_MCP_RESPONSE_BYTES, MAX_WEB_FETCH_BYTES,
};
use crate::engine::storage::{atomic_write_bytes, mcp_servers_file_path};
use crate::model::{Notebook, Page, PaperPattern, PaperTheme};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub server_name: String,
    pub sample_args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub endpoint: String,
    pub enabled: bool,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone)]
pub struct McpExecutionRecord {
    pub tool_name: String,
    pub server_name: String,
    pub success: bool,
    pub output: String,
    pub elapsed_ms: u128,
}

pub enum McpAsyncRequest {
    PingServer {
        server_id: String,
        endpoint: String,
    },
    CallRemoteTool {
        endpoint: String,
        server_name: String,
        tool_name: String,
        args_json: String,
    },
    WebFetch {
        url: String,
    },
}

pub enum McpAsyncResult {
    ServerPinged {
        server_id: String,
        online: bool,
        discovered_tools: Vec<McpToolInfo>,
        message: String,
    },
    ToolExecuted(McpExecutionRecord),
}

pub struct McpAsyncWorker {
    tx_req: Sender<McpAsyncRequest>,
    rx_res: Receiver<McpAsyncResult>,
}

impl McpAsyncWorker {
    pub fn spawn() -> Self {
        let (tx_req, rx_req) = mpsc::channel::<McpAsyncRequest>();
        let (tx_res, rx_res) = mpsc::channel::<McpAsyncResult>();

        std::thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .redirects(0)
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(20))
                .build();

            while let Ok(req) = rx_req.recv() {
                match req {
                    McpAsyncRequest::PingServer {
                        server_id,
                        endpoint,
                    } => {
                        let valid_endpoint = match validate_mcp_endpoint(&endpoint) {
                            Ok(u) => u,
                            Err(err) => {
                                let _ = tx_res.send(McpAsyncResult::ServerPinged {
                                    server_id,
                                    online: false,
                                    discovered_tools: Vec::new(),
                                    message: err,
                                });
                                continue;
                            }
                        };
                        let payload = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/list",
                            "params": {}
                        });
                        let res = match agent.post(&valid_endpoint).send_json(payload) {
                            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_MCP_RESPONSE_BYTES)
                                .and_then(|b| {
                                    serde_json::from_slice::<serde_json::Value>(&b)
                                        .map_err(|e| format!("Invalid JSON-RPC response: {e}"))
                                }) {
                                Ok(val) => {
                                    let mut tools = Vec::new();
                                    if let Some(arr) = val
                                        .get("result")
                                        .and_then(|r| r.get("tools"))
                                        .and_then(|t| t.as_array())
                                    {
                                        for t in arr {
                                            if let Some(name) = t.get("name").and_then(|n| n.as_str()) {
                                                tools.push(McpToolInfo {
                                                    name: name.to_string(),
                                                    description: t
                                                        .get("description")
                                                        .and_then(|d| d.as_str())
                                                        .unwrap_or("External MCP tool")
                                                        .to_string(),
                                                    server_name: valid_endpoint.clone(),
                                                    sample_args: "{}".to_string(),
                                                });
                                            }
                                        }
                                    }
                                    McpAsyncResult::ServerPinged {
                                        server_id,
                                        online: true,
                                        message: format!("Connected ({} tools)", tools.len()),
                                        discovered_tools: tools,
                                    }
                                }
                                Err(err) => McpAsyncResult::ServerPinged {
                                    server_id,
                                    online: false,
                                    discovered_tools: Vec::new(),
                                    message: err,
                                },
                            },
                            Err(e) => McpAsyncResult::ServerPinged {
                                server_id,
                                online: false,
                                discovered_tools: Vec::new(),
                                message: format!("Unreachable: {e}"),
                            },
                        };
                        let _ = tx_res.send(res);
                    }
                    McpAsyncRequest::CallRemoteTool {
                        endpoint,
                        server_name,
                        tool_name,
                        args_json,
                    } => {
                        let start = Instant::now();
                        let valid_endpoint = match validate_mcp_endpoint(&endpoint) {
                            Ok(u) => u,
                            Err(err) => {
                                let _ = tx_res.send(McpAsyncResult::ToolExecuted(McpExecutionRecord {
                                    tool_name,
                                    server_name,
                                    success: false,
                                    output: err,
                                    elapsed_ms: start.elapsed().as_millis(),
                                }));
                                continue;
                            }
                        };
                        let args: serde_json::Value = serde_json::from_str(&args_json)
                            .unwrap_or_else(|_| serde_json::json!({}));
                        let payload = serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/call",
                            "params": {
                                "name": tool_name,
                                "arguments": args
                            }
                        });
                        let rec = match agent.post(&valid_endpoint).send_json(payload) {
                            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_MCP_RESPONSE_BYTES)
                                .and_then(|b| {
                                    serde_json::from_slice::<serde_json::Value>(&b)
                                        .map_err(|e| format!("JSON decode error: {e}"))
                                }) {
                                Ok(v) => McpExecutionRecord {
                                    tool_name,
                                    server_name,
                                    success: v.get("error").is_none(),
                                    output: serde_json::to_string_pretty(&v)
                                        .unwrap_or_else(|_| v.to_string()),
                                    elapsed_ms: start.elapsed().as_millis(),
                                },
                                Err(err) => McpExecutionRecord {
                                    tool_name,
                                    server_name,
                                    success: false,
                                    output: err,
                                    elapsed_ms: start.elapsed().as_millis(),
                                },
                            },
                            Err(e) => McpExecutionRecord {
                                tool_name,
                                server_name,
                                success: false,
                                output: format!("HTTP call failed: {e}"),
                                elapsed_ms: start.elapsed().as_millis(),
                            },
                        };
                        let _ = tx_res.send(McpAsyncResult::ToolExecuted(rec));
                    }
                    McpAsyncRequest::WebFetch { url } => {
                        let start = Instant::now();
                        let validated = match validate_public_url(&url) {
                            Ok(u) => u,
                            Err(err) => {
                                let _ = tx_res.send(McpAsyncResult::ToolExecuted(McpExecutionRecord {
                                    tool_name: "web_fetch".to_string(),
                                    server_name: "Omninotes Core".to_string(),
                                    success: false,
                                    output: format!("Security block: {err}"),
                                    elapsed_ms: start.elapsed().as_millis(),
                                }));
                                continue;
                            }
                        };
                        let rec = match agent.get(validated.as_str()).call() {
                            Ok(resp) => match read_bounded_bytes(resp.into_reader(), MAX_WEB_FETCH_BYTES) {
                                Ok(bytes) => {
                                    let body = String::from_utf8_lossy(&bytes);
                                    let stripped = strip_html_tags(&body);
                                    let truncated: String = stripped.chars().take(4000).collect();
                                    McpExecutionRecord {
                                        tool_name: "web_fetch".to_string(),
                                        server_name: "Omninotes Core".to_string(),
                                        success: true,
                                        output: truncated,
                                        elapsed_ms: start.elapsed().as_millis(),
                                    }
                                }
                                Err(err) => McpExecutionRecord {
                                    tool_name: "web_fetch".to_string(),
                                    server_name: "Omninotes Core".to_string(),
                                    success: false,
                                    output: err,
                                    elapsed_ms: start.elapsed().as_millis(),
                                },
                            },
                            Err(e) => McpExecutionRecord {
                                tool_name: "web_fetch".to_string(),
                                server_name: "Omninotes Core".to_string(),
                                success: false,
                                output: format!("Fetch failed: {e}"),
                                elapsed_ms: start.elapsed().as_millis(),
                            },
                        };
                        let _ = tx_res.send(McpAsyncResult::ToolExecuted(rec));
                    }
                }
            }
        });

        Self { tx_req, rx_res }
    }

    pub fn ping_server(&self, server_id: &str, endpoint: &str) {
        let _ = self.tx_req.send(McpAsyncRequest::PingServer {
            server_id: server_id.to_string(),
            endpoint: endpoint.to_string(),
        });
    }

    pub fn call_remote_tool(
        &self,
        endpoint: &str,
        server_name: &str,
        tool_name: &str,
        args_json: &str,
    ) {
        let _ = self.tx_req.send(McpAsyncRequest::CallRemoteTool {
            endpoint: endpoint.to_string(),
            server_name: server_name.to_string(),
            tool_name: tool_name.to_string(),
            args_json: args_json.to_string(),
        });
    }

    pub fn fetch_url(&self, url: &str) {
        let _ = self.tx_req.send(McpAsyncRequest::WebFetch {
            url: url.to_string(),
        });
    }

    pub fn try_recv(&self) -> Option<McpAsyncResult> {
        self.rx_res.try_recv().ok()
    }
}

pub fn built_in_tools() -> Vec<McpToolInfo> {
    vec![
        McpToolInfo {
            name: "notes_search".into(),
            description: "Search across all notebooks, page titles, tags, typed text, code blocks, AI transcriptions, and PDF text.".into(),
            server_name: "Omninotes Core".into(),
            sample_args: r#"{"query": "notes"}"#.into(),
        },
        McpToolInfo {
            name: "notes_read_page".into(),
            description: "Read metadata, stroke count, transcription, text blocks, and code blocks for a page by title or ID.".into(),
            server_name: "Omninotes Core".into(),
            sample_args: r#"{"query": ""}"#.into(),
        },
        McpToolInfo {
            name: "notes_create_page".into(),
            description: "Create a new page in the active notebook section with optional title and template.".into(),
            server_name: "Omninotes Core".into(),
            sample_args: r#"{"title": "MCP Generated Note", "pattern": "cornell"}"#.into(),
        },
        McpToolInfo {
            name: "calculator".into(),
            description: "Evaluate mathematical expressions safely (+, -, *, /, ^, %, parentheses, sqrt, sin, cos, abs, ln, log10, pi, e).".into(),
            server_name: "Omninotes Core".into(),
            sample_args: r#"{"expression": "(12 * 8 + sqrt(144)) / 3"}"#.into(),
        },
        McpToolInfo {
            name: "web_fetch".into(),
            description: "Fetch a URL over HTTP/HTTPS and extract readable plain text.".into(),
            server_name: "Omninotes Core".into(),
            sample_args: r#"{"url": "https://example.com"}"#.into(),
        },
    ]
}

pub fn load_mcp_servers() -> Vec<McpServerConfig> {
    load_mcp_servers_from(&mcp_servers_file_path())
}

pub fn load_mcp_servers_from(path: &Path) -> Vec<McpServerConfig> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub fn save_mcp_servers(servers: &[McpServerConfig]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(servers).map_err(|e| e.to_string())?;
    atomic_write_bytes(&mcp_servers_file_path(), &bytes)
}

pub fn create_server_config(name: &str, endpoint: &str) -> McpServerConfig {
    McpServerConfig {
        id: Uuid::new_v4().to_string(),
        name: name.trim().to_string(),
        endpoint: endpoint.trim().to_string(),
        enabled: true,
        status: "disconnected".to_string(),
    }
}

pub enum BuiltInOutcome {
    Immediate(McpExecutionRecord),
    CreatePage {
        page: Box<Page>,
        record: McpExecutionRecord,
    },
    AsyncWebFetch(String),
}

pub fn execute_builtin_tool(
    tool_name: &str,
    args_json: &str,
    notebooks: &[Notebook],
    active_notebook_id: &str,
) -> BuiltInOutcome {
    let start = Instant::now();
    let args: serde_json::Value =
        serde_json::from_str(args_json).unwrap_or_else(|_| serde_json::json!({}));

    match tool_name {
        "calculator" => {
            let expr = args
                .get("expression")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match eval_math(expr) {
                Ok(val) => BuiltInOutcome::Immediate(McpExecutionRecord {
                    tool_name: "calculator".into(),
                    server_name: "Omninotes Core".into(),
                    success: true,
                    output: format!("{expr} = {val}"),
                    elapsed_ms: start.elapsed().as_millis(),
                }),
                Err(err) => BuiltInOutcome::Immediate(McpExecutionRecord {
                    tool_name: "calculator".into(),
                    server_name: "Omninotes Core".into(),
                    success: false,
                    output: err,
                    elapsed_ms: start.elapsed().as_millis(),
                }),
            }
        }
        "notes_search" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let mut hits = Vec::new();
            for nb in notebooks {
                for sec in &nb.sections {
                    for (idx, page) in sec.pages.iter().enumerate() {
                        let hay = format!(
                            "{} {} {} {} {} {}",
                            page.title,
                            page.tags.join(" "),
                            page.ai_transcription.as_deref().unwrap_or(""),
                            page.text_blocks
                                .iter()
                                .map(|t| t.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" "),
                            page.code_blocks
                                .iter()
                                .map(|c| c.code.as_str())
                                .collect::<Vec<_>>()
                                .join(" "),
                            page.pdf_backing
                                .as_ref()
                                .map(|p| p.extracted_text.as_str())
                                .unwrap_or("")
                        )
                        .to_lowercase();
                        if q.is_empty() || hay.contains(&q) {
                            hits.push(serde_json::json!({
                                "notebook": nb.title,
                                "section": sec.title,
                                "page_index": idx + 1,
                                "page_id": page.id,
                                "title": page.title,
                                "strokes": page.strokes.len(),
                                "pattern": page.pattern.label(),
                            }));
                        }
                    }
                }
            }
            BuiltInOutcome::Immediate(McpExecutionRecord {
                tool_name: "notes_search".into(),
                server_name: "Omninotes Core".into(),
                success: true,
                output: serde_json::to_string_pretty(&hits).unwrap_or_default(),
                elapsed_ms: start.elapsed().as_millis(),
            })
        }
        "notes_read_page" => {
            let q = args
                .get("query")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_lowercase();
            let active_nb = notebooks
                .iter()
                .find(|n| n.id == active_notebook_id)
                .or_else(|| notebooks.first());
            let mut found: Option<&Page> = None;
            if q.is_empty() {
                if let Some(nb) = active_nb {
                    let sec = nb.active_section();
                    found = sec.pages.get(sec.active_page_index);
                }
            } else {
                'outer: for nb in notebooks {
                    for sec in &nb.sections {
                        for p in &sec.pages {
                            if p.id.to_lowercase() == q || p.title.to_lowercase().contains(&q) {
                                found = Some(p);
                                break 'outer;
                            }
                        }
                    }
                }
            }
            match found {
                Some(p) => {
                    let summary = serde_json::json!({
                        "id": p.id,
                        "title": p.title,
                        "pattern": p.pattern.label(),
                        "theme": p.theme.label(),
                        "strokes": p.strokes.len(),
                        "text_blocks": p.text_blocks.iter().map(|t| &t.text).collect::<Vec<_>>(),
                        "code_blocks": p.code_blocks.iter().map(|c| serde_json::json!({"lang": c.language, "code": c.code})).collect::<Vec<_>>(),
                        "ai_transcription": p.ai_transcription,
                    });
                    BuiltInOutcome::Immediate(McpExecutionRecord {
                        tool_name: "notes_read_page".into(),
                        server_name: "Omninotes Core".into(),
                        success: true,
                        output: serde_json::to_string_pretty(&summary).unwrap_or_default(),
                        elapsed_ms: start.elapsed().as_millis(),
                    })
                }
                None => BuiltInOutcome::Immediate(McpExecutionRecord {
                    tool_name: "notes_read_page".into(),
                    server_name: "Omninotes Core".into(),
                    success: false,
                    output: "No matching page found".into(),
                    elapsed_ms: start.elapsed().as_millis(),
                }),
            }
        }
        "notes_create_page" => {
            let title = args
                .get("title")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("MCP Note");
            let pat_str = args
                .get("pattern")
                .and_then(|v| v.as_str())
                .unwrap_or("ruled")
                .to_lowercase();
            let pattern = match pat_str.as_str() {
                "blank" => PaperPattern::Blank,
                "grid" => PaperPattern::Grid,
                "dotted" => PaperPattern::Dotted,
                "cornell" => PaperPattern::Cornell,
                "isometric" => PaperPattern::Isometric,
                "music" => PaperPattern::Music,
                "daily-journal" | "daily" => PaperPattern::DailyJournal,
                "meeting-notes" | "meeting" => PaperPattern::MeetingNotes,
                "lecture-notes" | "lecture" => PaperPattern::LectureNotes,
                "code-split" | "code" => PaperPattern::CodeSplit,
                _ => PaperPattern::Ruled,
            };
            let page = Page::new(title, pattern, PaperTheme::White);
            let record = McpExecutionRecord {
                tool_name: "notes_create_page".into(),
                server_name: "Omninotes Core".into(),
                success: true,
                output: format!("Created page '{}' ({})", page.title, page.pattern.label()),
                elapsed_ms: start.elapsed().as_millis(),
            };
            BuiltInOutcome::CreatePage {
                page: Box::new(page),
                record,
            }
        }
        "web_fetch" => {
            let url = args
                .get("url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            match validate_public_url(&url) {
                Ok(validated) => BuiltInOutcome::AsyncWebFetch(validated.to_string()),
                Err(err) => BuiltInOutcome::Immediate(McpExecutionRecord {
                    tool_name: "web_fetch".into(),
                    server_name: "Omninotes Core".into(),
                    success: false,
                    output: format!("Blocked URL: {err}"),
                    elapsed_ms: start.elapsed().as_millis(),
                }),
            }
        }
        other => BuiltInOutcome::Immediate(McpExecutionRecord {
            tool_name: other.to_string(),
            server_name: "Omninotes Core".into(),
            success: false,
            output: format!("Unknown built-in tool: {other}"),
            elapsed_ms: start.elapsed().as_millis(),
        }),
    }
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Safe recursive-descent math expression evaluator with length & depth bounds.
pub fn eval_math(expr: &str) -> Result<f64, String> {
    if expr.len() > MAX_MATH_EXPR_LEN {
        return Err(format!(
            "Expression exceeds maximum length ({MAX_MATH_EXPR_LEN} chars)"
        ));
    }
    let tokens = tokenize_math(expr)?;
    let mut parser = MathParser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos < parser.tokens.len() {
        return Err(format!("Unexpected token at position {}", parser.pos));
    }
    Ok(val)
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize_math(input: &str) -> Result<Vec<Tok>, String> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let num_str: String = chars[start..i].iter().collect();
            let val: f64 = num_str
                .parse()
                .map_err(|_| format!("Invalid number '{num_str}'"))?;
            out.push(Tok::Num(val));
            continue;
        }
        if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            out.push(Tok::Ident(ident.to_lowercase()));
            continue;
        }
        let tok = match c {
            '+' => Tok::Plus,
            '-' => Tok::Minus,
            '*' => Tok::Star,
            '/' => Tok::Slash,
            '%' => Tok::Percent,
            '^' => Tok::Caret,
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            _ => return Err(format!("Unsupported character '{c}'")),
        };
        out.push(tok);
        i += 1;
    }
    if out.is_empty() {
        return Err("Empty mathematical expression".into());
    }
    Ok(out)
}

struct MathParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
    depth: usize,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.tokens.get(self.pos)
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_MATH_DEPTH {
            return Err(format!(
                "Expression nesting depth exceeded ({MAX_MATH_DEPTH})"
            ));
        }
        Ok(())
    }

    fn exit(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        self.enter()?;
        let res = (|| {
            let mut lhs = self.parse_term()?;
            while let Some(tok) = self.peek() {
                match tok {
                    Tok::Plus => {
                        self.pos += 1;
                        lhs += self.parse_term()?;
                    }
                    Tok::Minus => {
                        self.pos += 1;
                        lhs -= self.parse_term()?;
                    }
                    _ => break,
                }
            }
            Ok(lhs)
        })();
        self.exit();
        res
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                Tok::Star => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                Tok::Slash => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs.abs() < 1e-15 {
                        return Err("Division by zero".into());
                    }
                    lhs /= rhs;
                }
                Tok::Percent => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    lhs %= rhs;
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Tok::Caret)) {
            self.pos += 1;
            // Exponent may carry a unary sign (`2^-3`) and binds tighter than
            // unary minus on the base, so `-2^2 == -(2^2) == -4`.
            let exp = self.parse_unary()?;
            Ok(base.powf(exp))
        } else {
            Ok(base)
        }
    }

    fn parse_unary(&mut self) -> Result<f64, String> {
        self.enter()?;
        let res = match self.peek() {
            Some(Tok::Plus) => {
                self.pos += 1;
                self.parse_unary()
            }
            Some(Tok::Minus) => {
                self.pos += 1;
                Ok(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        };
        self.exit();
        res
    }

    fn parse_primary(&mut self) -> Result<f64, String> {
        let tok = self.peek().ok_or_else(|| "Unexpected end of expression".to_string())?.clone();
        self.pos += 1;
        match tok {
            Tok::Num(v) => Ok(v),
            Tok::LParen => {
                let inner = self.parse_expr()?;
                if !matches!(self.peek(), Some(Tok::RParen)) {
                    return Err("Missing closing ')'".into());
                }
                self.pos += 1;
                Ok(inner)
            }
            Tok::Ident(name) => {
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.pos += 1;
                    let arg = self.parse_expr()?;
                    if !matches!(self.peek(), Some(Tok::RParen)) {
                        return Err(format!("Missing ')' after {name}(...)"));
                    }
                    self.pos += 1;
                    match name.as_str() {
                        "sqrt" => Ok(arg.sqrt()),
                        "sin" => Ok(arg.sin()),
                        "cos" => Ok(arg.cos()),
                        "tan" => Ok(arg.tan()),
                        "abs" => Ok(arg.abs()),
                        "ln" => Ok(arg.ln()),
                        "log10" => Ok(arg.log10()),
                        _ => Err(format!("Unknown function '{name}'")),
                    }
                } else {
                    match name.as_str() {
                        "pi" => Ok(std::f64::consts::PI),
                        "e" => Ok(std::f64::consts::E),
                        _ => Err(format!("Unknown identifier '{name}'")),
                    }
                }
            }
            _ => Err("Expected number, constant, or '('".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::WorkspaceData;

    #[test]
    fn math_parser_evaluates_expressions_safely() {
        assert!((eval_math("(12 * 8 + sqrt(144)) / 3").unwrap() - 36.0).abs() < 1e-9);
        assert!((eval_math("2 ^ 10").unwrap() - 1024.0).abs() < 1e-9);
        assert!((eval_math("-2 ^ 2").unwrap() + 4.0).abs() < 1e-9);
        assert!((eval_math("(-2) ^ 2").unwrap() - 4.0).abs() < 1e-9);
        assert!((eval_math("2 ^ -2 ^ 2").unwrap() - 0.0625).abs() < 1e-9);
        assert!((eval_math("2 ^ 3 ^ 2").unwrap() - 512.0).abs() < 1e-9);
        assert!(eval_math("10 / 0").is_err());
        assert!(eval_math("unknown_fn(5)").is_err());

        // Deep nesting DoS protection
        let deep = format!("{}1{}", "(".repeat(90), ")".repeat(90));
        assert!(eval_math(&deep).is_err());
    }

    #[test]
    fn web_fetch_rejects_ssrf_targets() {
        let ws = WorkspaceData::default_initial();
        let active_id = ws.active_notebook_id.clone();
        match execute_builtin_tool(
            "web_fetch",
            r#"{"url": "http://169.254.169.254/latest/meta-data/"}"#,
            &ws.notebooks,
            &active_id,
        ) {
            BuiltInOutcome::Immediate(rec) => {
                assert!(!rec.success);
                assert!(rec.output.contains("Blocked"));
            }
            _ => panic!("expected blocked SSRF outcome"),
        }
    }

    #[test]
    fn builtin_notes_tools_work() {
        let ws = WorkspaceData::default_initial();
        let active_id = ws.active_notebook_id.clone();

        let search = execute_builtin_tool("notes_search", r#"{"query": "Untitled"}"#, &ws.notebooks, &active_id);
        match search {
            BuiltInOutcome::Immediate(rec) => {
                assert!(rec.success);
                assert!(rec.output.contains("Untitled Note"));
            }
            _ => panic!("expected immediate result"),
        }

        let created = execute_builtin_tool(
            "notes_create_page",
            r#"{"title": "Rust Roadmap", "pattern": "cornell"}"#,
            &ws.notebooks,
            &active_id,
        );
        match created {
            BuiltInOutcome::CreatePage { page, record } => {
                assert!(record.success);
                assert_eq!(page.title, "Rust Roadmap");
                assert_eq!(page.pattern, PaperPattern::Cornell);
            }
            _ => panic!("expected CreatePage"),
        }
    }
}
