use anyhow::{anyhow, Result};
use futures_util::StreamExt;
use osd_core::{ActionTarget, AgentAction, DiscoveredEndpoint, ModelEntry, ModelPreset};
use osd_safety::check_egress_allowed;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RegistryFile {
    #[serde(default)]
    pub preset: Vec<ModelPreset>,
    #[serde(default)]
    pub model: Vec<ModelEntry>,
}

pub fn load_registry(path: &Path) -> Result<RegistryFile> {
    let raw = std::fs::read_to_string(path)?;
    load_registry_str(&raw)
}

pub fn load_registry_str(raw: &str) -> Result<RegistryFile> {
    let parsed: RegistryFile = toml::from_str(raw)?;
    Ok(parsed)
}

/// Incremental streaming JSONL / fenced-JSON action parser.
/// Emits each `AgentAction` the millisecond its closing `}` arrives during token streaming!
#[derive(Default)]
pub struct StreamingActionParser {
    buf: String,
    depth: i32,
    in_string: bool,
    escape: bool,
    capturing: bool,
    current_obj: String,
}

impl StreamingActionParser {
    pub fn push_chunk(&mut self, chunk: &str) -> Vec<AgentAction> {
        let mut out = Vec::new();
        self.buf.push_str(chunk);

        for ch in chunk.chars() {
            if !self.capturing {
                if ch == '{' {
                    self.capturing = true;
                    self.depth = 1;
                    self.in_string = false;
                    self.escape = false;
                    self.current_obj.clear();
                    self.current_obj.push('{');
                }
                continue;
            }

            self.current_obj.push(ch);
            if self.escape {
                self.escape = false;
                continue;
            }
            if ch == '\\' && self.in_string {
                self.escape = true;
                continue;
            }
            if ch == '"' {
                self.in_string = !self.in_string;
                continue;
            }
            if !self.in_string {
                if ch == '{' {
                    self.depth += 1;
                } else if ch == '}' {
                    self.depth -= 1;
                    if self.depth == 0 {
                        self.capturing = false;
                        if let Some(action) = parse_action_object(&self.current_obj) {
                            out.push(action);
                        }
                        self.current_obj.clear();
                    }
                }
            }
        }
        out
    }
}

/// Normalize JSON action objects (native OpenSkyDive JSONL schema + OpenAI/Anthropic/Qwen/UI-TARS tool shapes).
pub fn parse_action_object(json_str: &str) -> Option<AgentAction> {
    if let Ok(act) = serde_json::from_str::<AgentAction>(json_str) {
        return Some(act);
    }
    let val: Value = serde_json::from_str(json_str).ok()?;
    let obj = val.as_object()?;
    let kind = obj
        .get("a")
        .or_else(|| obj.get("action"))
        .or_else(|| obj.get("type"))
        .and_then(|v| v.as_str())?
        .to_lowercase();

    match kind.as_str() {
        "click" | "left_click" | "double_click" | "right_click" => {
            let target = extract_target(obj)?;
            let button = if kind == "right_click" { "right" } else { "left" }.into();
            let count = if kind == "double_click" { 2 } else { 1 };
            Some(AgentAction::Click {
                target,
                button,
                count,
                expect: obj.get("expect").and_then(|v| v.as_str()).map(Into::into),
            })
        }
        "type" | "type_text" => Some(AgentAction::Type {
            target: extract_target(obj),
            text: obj.get("text").and_then(|v| v.as_str())?.into(),
            submit: obj.get("submit").and_then(|v| v.as_bool()).unwrap_or(false),
            expect: None,
        }),
        "key" | "hotkey" | "key_combo" => Some(AgentAction::Key {
            combo: obj
                .get("combo")
                .or_else(|| obj.get("keys"))
                .and_then(|v| v.as_str())?
                .into(),
            expect: None,
        }),
        "scroll" => Some(AgentAction::Scroll {
            target: extract_target(obj),
            dx: obj.get("dx").and_then(|v| v.as_i64()).unwrap_or(0) as i32,
            dy: obj.get("dy").and_then(|v| v.as_i64()).unwrap_or(-360) as i32,
        }),
        "say" | "speak" => Some(AgentAction::Say {
            text: obj.get("text").and_then(|v| v.as_str())?.into(),
        }),
        "done" | "finish" => Some(AgentAction::Done {
            summary: obj
                .get("summary")
                .or_else(|| obj.get("text"))
                .and_then(|v| v.as_str())
                .unwrap_or("Completed.")
                .into(),
        }),
        _ => None,
    }
}

fn extract_target(obj: &serde_json::Map<String, Value>) -> Option<ActionTarget> {
    if let Some(t) = obj.get("target") {
        if let Ok(parsed) = serde_json::from_value::<ActionTarget>(t.clone()) {
            return Some(parsed);
        }
    }
    if let (Some(x), Some(y)) = (
        obj.get("x").and_then(|v| v.as_f64()),
        obj.get("y").and_then(|v| v.as_f64()),
    ) {
        return Some(ActionTarget::Coords([x, y]));
    }
    if let Some(arr) = obj.get("coordinate").and_then(|v| v.as_array()) {
        if arr.len() == 2 {
            if let (Some(x), Some(y)) = (arr[0].as_f64(), arr[1].as_f64()) {
                return Some(ActionTarget::Coords([x, y]));
            }
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct InferenceMessage {
    pub role: String,
    pub text: String,
    pub image_jpeg_b64: Option<String>,
}

#[derive(Debug, Clone)]
pub struct InferenceRequest {
    pub provider: String,
    pub base_url: String,
    pub api_key: Option<String>,
    pub model: String,
    pub system_prompt: String,
    pub messages: Vec<InferenceMessage>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub local_only: bool,
}

#[derive(Debug, Clone)]
pub enum StreamDelta {
    Text(String),
    Thinking(String),
    Done,
}

/// Auto-discover running local inference engines (llama.cpp sidecar, LM Studio, Ollama, vLLM).
pub async fn discover_local_endpoints() -> Vec<DiscoveredEndpoint> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(900))
        .build()
        .unwrap_or_default();

    let probes = [
        ("llama_sidecar", "http://127.0.0.1:8080/v1", "http://127.0.0.1:8080/v1/models"),
        ("lmstudio", "http://127.0.0.1:1234/v1", "http://127.0.0.1:1234/v1/models"),
        ("ollama", "http://127.0.0.1:11434/v1", "http://127.0.0.1:11434/api/tags"),
        ("vllm", "http://127.0.0.1:8000/v1", "http://127.0.0.1:8000/v1/models"),
    ];

    let mut results = Vec::new();
    for (name, base, probe_url) in probes {
        let mut ep = DiscoveredEndpoint {
            provider: name.into(),
            base_url: base.into(),
            online: false,
            models: Vec::new(),
        };
        if let Ok(resp) = client.get(probe_url).send().await {
            if resp.status().is_success() {
                ep.online = true;
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(arr) = val.get("data").and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                                ep.models.push(id.to_string());
                            }
                        }
                    } else if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
                        for item in arr {
                            if let Some(id) = item.get("name").and_then(|v| v.as_str()) {
                                ep.models.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
        results.push(ep);
    }
    results
}

/// Stream a multimodal chat completion from any supported provider (Local llama.cpp/LM Studio/Ollama/vLLM,
/// OpenAI, OpenRouter, Groq, Cerebras, Anthropic Claude, or Google Gemini).
pub async fn stream_completion(
    req: InferenceRequest,
    tx: mpsc::UnboundedSender<StreamDelta>,
) -> Result<String> {
    check_egress_allowed(&req.base_url, req.local_only).map_err(|e| anyhow!(e))?;

    match req.provider.as_str() {
        "anthropic" => stream_anthropic(req, tx).await,
        "gemini" | "gemini_live" => stream_gemini(req, tx).await,
        _ => stream_openai_compat(req, tx).await,
    }
}

async fn stream_openai_compat(
    req: InferenceRequest,
    tx: mpsc::UnboundedSender<StreamDelta>,
) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()?;
    let endpoint = format!("{}/chat/completions", req.base_url.trim_end_matches('/'));
    check_egress_allowed(&endpoint, req.local_only).map_err(|e| anyhow!(e))?;

    let mut msgs = vec![json!({
        "role": "system",
        "content": req.system_prompt
    })];

    for m in &req.messages {
        if let Some(img) = &m.image_jpeg_b64 {
            msgs.push(json!({
                "role": m.role,
                "content": [
                    { "type": "text", "text": m.text },
                    { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{}", img) } }
                ]
            }));
        } else {
            msgs.push(json!({
                "role": m.role,
                "content": m.text
            }));
        }
    }

    let body = json!({
        "model": req.model,
        "messages": msgs,
        "max_tokens": req.max_tokens,
        "temperature": req.temperature,
        "stream": true
    });

    let mut builder = client.post(&endpoint).json(&body);
    if let Some(key) = &req.api_key {
        if !key.trim().is_empty() {
            builder = builder.bearer_auth(key.trim());
        }
    }
    if req.provider == "openrouter" {
        builder = builder
            .header("HTTP-Referer", "https://openskydive.local")
            .header("X-Title", "OpenSkyDive");
    }

    let resp = builder.send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Provider {} returned {}: {}", req.provider, status, text));
    }

    let mut full = String::new();
    let mut sse_buf = String::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        sse_buf.push_str(&String::from_utf8_lossy(&bytes));
        while let Some(nl) = sse_buf.find('\n') {
            let line = sse_buf[..nl].trim().to_string();
            sse_buf.drain(..=nl);
            if !line.starts_with("data:") {
                continue;
            }
            let payload = line.trim_start_matches("data:").trim();
            if payload == "[DONE]" {
                let _ = tx.send(StreamDelta::Done);
                return Ok(full);
            }
            if let Ok(val) = serde_json::from_str::<Value>(payload) {
                if let Some(delta) = val.pointer("/choices/0/delta") {
                    if let Some(r) = delta.get("reasoning_content").and_then(|v| v.as_str()) {
                        let _ = tx.send(StreamDelta::Thinking(r.to_string()));
                    }
                    if let Some(c) = delta.get("content").and_then(|v| v.as_str()) {
                        full.push_str(c);
                        let _ = tx.send(StreamDelta::Text(c.to_string()));
                    }
                }
            }
        }
    }
    let _ = tx.send(StreamDelta::Done);
    Ok(full)
}

async fn stream_anthropic(
    req: InferenceRequest,
    tx: mpsc::UnboundedSender<StreamDelta>,
) -> Result<String> {
    let client = reqwest::Client::new();
    let endpoint = format!("{}/messages", req.base_url.trim_end_matches('/'));
    check_egress_allowed(&endpoint, req.local_only).map_err(|e| anyhow!(e))?;
    let key = req
        .api_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| anyhow!("Anthropic API key is missing"))?;

    let mut msgs = Vec::new();
    for m in &req.messages {
        let role = if m.role == "assistant" { "assistant" } else { "user" };
        if let Some(img) = &m.image_jpeg_b64 {
            msgs.push(json!({
                "role": role,
                "content": [
                    { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": img } },
                    { "type": "text", "text": m.text }
                ]
            }));
        } else {
            msgs.push(json!({ "role": role, "content": m.text }));
        }
    }

    let body = json!({
        "model": req.model,
        "system": req.system_prompt,
        "max_tokens": req.max_tokens,
        "temperature": req.temperature,
        "stream": true,
        "messages": msgs
    });

    let resp = client
        .post(&endpoint)
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Anthropic returned {}: {}", status, text));
    }

    let mut full = String::new();
    let mut buf = String::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        buf.push_str(&String::from_utf8_lossy(&chunk?));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if !line.starts_with("data:") {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(line.trim_start_matches("data:").trim()) {
                if val.get("type").and_then(|v| v.as_str()) == Some("content_block_delta") {
                    if let Some(t) = val.pointer("/delta/thinking").and_then(|v| v.as_str()) {
                        let _ = tx.send(StreamDelta::Thinking(t.to_string()));
                    }
                    if let Some(t) = val.pointer("/delta/text").and_then(|v| v.as_str()) {
                        full.push_str(t);
                        let _ = tx.send(StreamDelta::Text(t.to_string()));
                    }
                }
            }
        }
    }
    let _ = tx.send(StreamDelta::Done);
    Ok(full)
}

async fn stream_gemini(
    req: InferenceRequest,
    tx: mpsc::UnboundedSender<StreamDelta>,
) -> Result<String> {
    let client = reqwest::Client::new();
    let key = req
        .api_key
        .as_deref()
        .filter(|k| !k.trim().is_empty())
        .ok_or_else(|| anyhow!("Gemini API key is missing"))?;

    let model = if req.model == "gemini-3.8-live" {
        // REST fallback when not on Live WS
        "gemini-2.5-flash"
    } else {
        req.model.as_str()
    };

    let endpoint = format!(
        "{}/models/{}:streamGenerateContent?alt=sse&key={}",
        req.base_url.trim_end_matches('/'),
        model,
        key
    );
    check_egress_allowed(&endpoint, req.local_only).map_err(|e| anyhow!(e))?;

    let mut contents = Vec::new();
    for m in &req.messages {
        let role = if m.role == "assistant" { "model" } else { "user" };
        let mut parts = vec![json!({ "text": m.text })];
        if let Some(img) = &m.image_jpeg_b64 {
            parts.push(json!({
                "inline_data": { "mime_type": "image/jpeg", "data": img }
            }));
        }
        contents.push(json!({ "role": role, "parts": parts }));
    }

    let body = json!({
        "system_instruction": { "parts": [{ "text": req.system_prompt }] },
        "contents": contents,
        "generationConfig": {
            "maxOutputTokens": req.max_tokens,
            "temperature": req.temperature
        }
    });

    let resp = client.post(&endpoint).json(&body).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Gemini returned {}: {}", status, text));
    }

    let mut full = String::new();
    let mut buf = String::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        buf.push_str(&String::from_utf8_lossy(&chunk?));
        while let Some(nl) = buf.find('\n') {
            let line = buf[..nl].trim().to_string();
            buf.drain(..=nl);
            if !line.starts_with("data:") {
                continue;
            }
            if let Ok(val) = serde_json::from_str::<Value>(line.trim_start_matches("data:").trim()) {
                if let Some(parts) = val.pointer("/candidates/0/content/parts").and_then(|v| v.as_array()) {
                    for p in parts {
                        if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                            full.push_str(t);
                            let _ = tx.send(StreamDelta::Text(t.to_string()));
                        }
                    }
                }
            }
        }
    }
    let _ = tx.send(StreamDelta::Done);
    Ok(full)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_parser_emits_actions_incrementally() {
        let mut p = StreamingActionParser::default();
        let a1 = p.push_chunk("Sure! {\"a\":\"say\",\"text\":\"Opening ");
        assert!(a1.is_empty());
        let a2 = p.push_chunk("Notepad\"}\n{\"a\":\"open_app\",");
        assert_eq!(a2.len(), 1);
        assert!(matches!(&a2[0], AgentAction::Say { text } if text == "Opening Notepad"));
        let a3 = p.push_chunk("\"name\":\"notepad.exe\"}");
        assert_eq!(a3.len(), 1);
        assert!(matches!(&a3[0], AgentAction::OpenApp { name } if name == "notepad.exe"));
    }

    #[test]
    fn normalizes_vendor_click_shapes() {
        let act = parse_action_object(r#"{"action":"double_click","coordinate":[500,300]}"#).unwrap();
        match act {
            AgentAction::Click { target, count, .. } => {
                assert_eq!(count, 2);
                assert_eq!(target, ActionTarget::Coords([500.0, 300.0]));
            }
            _ => panic!("expected click"),
        }
    }
}
