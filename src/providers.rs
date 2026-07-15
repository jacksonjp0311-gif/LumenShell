//! AI provider registry — Ollama first; OpenRouter / xAI selectable later.

use serde::{Deserialize, Serialize};
use std::env;
use std::sync::{OnceLock, RwLock};

static OPENROUTER_SESSION_KEY: OnceLock<RwLock<Option<String>>> = OnceLock::new();

fn openrouter_key_slot() -> &'static RwLock<Option<String>> {
    OPENROUTER_SESSION_KEY.get_or_init(|| RwLock::new(None))
}

pub fn has_openrouter_key() -> bool {
    env::var("OPENROUTER_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
        || openrouter_key_slot()
            .read()
            .map(|v| v.as_ref().map(|k| !k.trim().is_empty()).unwrap_or(false))
            .unwrap_or(false)
}

pub fn set_openrouter_session_key(key: String) {
    if let Ok(mut slot) = openrouter_key_slot().write() {
        *slot = Some(key);
    }
}

pub fn clear_openrouter_session_key() {
    if let Ok(mut slot) = openrouter_key_slot().write() {
        *slot = None;
    }
}

fn openrouter_key() -> Option<String> {
    env::var("OPENROUTER_API_KEY")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| openrouter_key_slot().read().ok().and_then(|v| v.clone()))
}

/// Named backend for the shell mind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    #[default]
    Ollama,
    OpenRouter,
    Xai,
    Off,
}

impl ProviderKind {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "ollama" | "local" | "phi" | "phi4" | "phi4-mini" => Some(Self::Ollama),
            "openrouter" | "or" | "router" => Some(Self::OpenRouter),
            "xai" | "spacexai" | "grok" => Some(Self::Xai),
            "off" | "none" | "disable" => Some(Self::Off),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenRouter => "openrouter",
            Self::Xai => "xai",
            Self::Off => "off",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (local GPU)",
            Self::OpenRouter => "OpenRouter (cloud)",
            Self::Xai => "xAI / SpaceXAI (cloud)",
            Self::Off => "Off",
        }
    }
}

/// One selectable endpoint in the future API menu.
#[derive(Debug, Clone)]
pub struct ProviderChoice {
    pub kind: ProviderKind,
    pub id: &'static str,
    pub model_hint: &'static str,
    pub ready: bool,
    pub note: &'static str,
}

/// Top choices shown by `api` (expand later).
pub fn catalog() -> Vec<ProviderChoice> {
    let ollama_up = probe_ollama();
    let or_key = has_openrouter_key();
    let xai_key = env::var("XAI_API_KEY").is_ok();

    vec![
        ProviderChoice {
            kind: ProviderKind::Ollama,
            id: "ollama",
            model_hint: "phi4-mini",
            ready: ollama_up,
            note: if ollama_up {
                "local · ready"
            } else {
                "start: ollama serve"
            },
        },
        ProviderChoice {
            kind: ProviderKind::OpenRouter,
            id: "openrouter",
            model_hint: "top models via openrouter.ai",
            ready: or_key,
            note: if or_key {
                "OPENROUTER_API_KEY set"
            } else {
                "set OPENROUTER_API_KEY"
            },
        },
        ProviderChoice {
            kind: ProviderKind::Xai,
            id: "xai",
            model_hint: "grok-4.5",
            ready: xai_key,
            note: if xai_key {
                "XAI_API_KEY set"
            } else {
                "set XAI_API_KEY"
            },
        },
        ProviderChoice {
            kind: ProviderKind::Off,
            id: "off",
            model_hint: "—",
            ready: true,
            note: "mind watch disabled",
        },
    ]
}

fn probe_ollama() -> bool {
    ureq::get("http://127.0.0.1:11434/api/tags")
        .timeout(std::time::Duration::from_secs(1))
        .call()
        .is_ok()
}

/// Default model id for a provider.
pub fn default_model(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Ollama => "phi4-mini",
        ProviderKind::OpenRouter => "nvidia/nemotron-3-ultra-550b-a55b:free",
        ProviderKind::Xai => "grok-4.5",
        ProviderKind::Off => "",
    }
}

/// Display name in shell output (changes with API / model).
pub fn mind_display_name(kind: ProviderKind, model: &str) -> String {
    let m = model.to_lowercase();
    match kind {
        ProviderKind::Off => "—".into(),
        ProviderKind::Ollama => {
            if m.contains("phi") {
                "PHI".into()
            } else if m.contains("mistral") {
                "MISTRAL".into()
            } else if m.contains("llama") {
                "LLAMA".into()
            } else if m.contains("gemma") {
                "GEMMA".into()
            } else {
                "LOCAL".into()
            }
        }
        ProviderKind::OpenRouter => {
            if m.contains("nemotron") || m.contains("nemo") {
                "NEMO".into()
            } else if m.contains("claude") {
                "CLAUDE".into()
            } else if m.contains("gpt") {
                "GPT".into()
            } else if m.contains("gemini") {
                "GEMINI".into()
            } else {
                "ORBIT".into()
            }
        }
        ProviderKind::Xai => "GROK".into(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GenOpts {
    pub temperature: f32,
    pub num_ctx: u32,
    pub num_predict: u32,
    pub max_tokens: u32,
}

impl GenOpts {
    pub fn chat() -> Self {
        Self {
            temperature: 0.3,
            num_ctx: 2048,
            num_predict: 160,
            max_tokens: 220,
        }
    }
    pub fn act() -> Self {
        Self {
            temperature: 0.1,
            num_ctx: 16384,
            num_predict: 4096,
            max_tokens: 6144,
        }
    }
}

/// Chat completion — returns assistant text or error string.
pub fn complete(
    kind: ProviderKind,
    model: &str,
    system: &str,
    user: &str,
    endpoint: &str,
) -> Result<String, String> {
    complete_opts(kind, model, system, user, endpoint, GenOpts::chat())
}

pub fn complete_opts(
    kind: ProviderKind,
    model: &str,
    system: &str,
    user: &str,
    endpoint: &str,
    opts: GenOpts,
) -> Result<String, String> {
    match kind {
        ProviderKind::Off => Err("mind watch is off".into()),
        ProviderKind::Ollama => complete_ollama(endpoint, model, system, user, opts),
        ProviderKind::OpenRouter => complete_openai_compat(
            "https://openrouter.ai/api/v1/chat/completions",
            openrouter_key(),
            model,
            system,
            user,
            "LumenShell",
            opts,
        ),
        ProviderKind::Xai => complete_openai_compat(
            "https://api.x.ai/v1/chat/completions",
            env::var("XAI_API_KEY").ok(),
            model,
            system,
            user,
            "LumenShell",
            opts,
        ),
    }
}

fn complete_ollama(
    endpoint: &str,
    model: &str,
    system: &str,
    user: &str,
    opts: GenOpts,
) -> Result<String, String> {
    let base = endpoint.trim_end_matches('/');
    // Support both base URL and full /api/generate
    let url = if base.contains("/api/") {
        base.to_string()
    } else {
        format!("{base}/api/generate")
    };

    let body = serde_json::json!({
        "model": model,
        "system": system,
        "prompt": user,
        "stream": false,
        "options": {
            "temperature": opts.temperature,
            "num_ctx": opts.num_ctx,
            "num_predict": opts.num_predict
        }
    });

    let resp = ureq::post(&url)
        .timeout(std::time::Duration::from_secs(120))
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("ollama unreachable ({e}). Is `ollama serve` running?"))?;

    let v: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("ollama bad json: {e}"))?;

    v.get("response")
        .and_then(|r| r.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "ollama returned empty response".into())
}

fn complete_openai_compat(
    url: &str,
    key: Option<String>,
    model: &str,
    system: &str,
    user: &str,
    app: &str,
    opts: GenOpts,
) -> Result<String, String> {
    let key = key.ok_or_else(|| "API key not set for this provider".to_string())?;
    let is_agent_request = opts.max_tokens >= 4096;
    let first_effort = if is_agent_request { "low" } else { "minimal" };

    let first = send_openai_compat_request(
        url,
        &key,
        model,
        system,
        user,
        app,
        opts.temperature,
        opts.max_tokens,
        first_effort,
    )?;

    match extract_openai_message(&first) {
        Ok(text) => Ok(text),
        Err(first_error) if first_error.starts_with("empty model response") => {
            let retry_system = format!(
                "{system}\n\nFINAL OUTPUT REQUIREMENT: Return a complete final answer in message.content. \
                 In Lumen act mode, output only valid JSON tool lines. Do not consume the entire output \
                 budget with internal reasoning."
            );
            let retry_tokens = if is_agent_request {
                opts.max_tokens.max(8192)
            } else {
                opts.max_tokens.max(1024)
            };

            let second = send_openai_compat_request(
                url,
                &key,
                model,
                &retry_system,
                user,
                app,
                opts.temperature,
                retry_tokens,
                "minimal",
            )?;

            extract_openai_message(&second)
                .map_err(|second_error| format!("{second_error}; first attempt: {first_error}"))
        }
        Err(error) => Err(error),
    }
}

#[allow(clippy::too_many_arguments)]
fn send_openai_compat_request(
    url: &str,
    key: &str,
    model: &str,
    system: &str,
    user: &str,
    app: &str,
    temperature: f32,
    max_tokens: u32,
    reasoning_effort: &str,
) -> Result<serde_json::Value, String> {
    let is_openrouter = url.contains("openrouter.ai");
    let is_nemotron = model.to_lowercase().contains("nemotron");

    let mut body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": temperature,
        "max_tokens": max_tokens
    });

    if is_openrouter {
        if let Some(object) = body.as_object_mut() {
            object.remove("max_tokens");
            object.insert(
                "max_completion_tokens".into(),
                serde_json::json!(max_tokens),
            );
        }
    }

    if is_openrouter && is_nemotron {
        body["reasoning"] = serde_json::json!({
            "effort": reasoning_effort,
            "exclude": true
        });
    }

    let request = ureq::post(url)
        .timeout(std::time::Duration::from_secs(180))
        .set("Content-Type", "application/json")
        .set("Authorization", &format!("Bearer {key}"))
        .set("HTTP-Referer", "https://github.com/lumenshell")
        .set("X-Title", app);

    let response = match request.send_json(body) {
        Ok(response) => response,
        Err(ureq::Error::Status(code, response)) => {
            let response_body = response.into_string().unwrap_or_default();
            return Err(format!(
                "provider HTTP {code}: {}",
                compact_provider_body(&response_body)
            ));
        }
        Err(error) => {
            return Err(format!("provider transport error: {error}"));
        }
    };

    response
        .into_json()
        .map_err(|error| format!("provider returned invalid JSON: {error}"))
}

fn extract_openai_message(value: &serde_json::Value) -> Result<String, String> {
    if let Some(message) = value
        .pointer("/error/message")
        .and_then(|item| item.as_str())
    {
        return Err(format!("provider error: {message}"));
    }

    if let Some(message) = value
        .pointer("/choices/0/error/message")
        .and_then(|item| item.as_str())
    {
        return Err(format!("provider choice error: {message}"));
    }

    let text = match value.pointer("/choices/0/message/content") {
        Some(serde_json::Value::String(text)) => text.trim().to_string(),
        Some(serde_json::Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| {
                part.get("text")
                    .and_then(|item| item.as_str())
                    .or_else(|| part.get("content").and_then(|item| item.as_str()))
            })
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    };

    if !text.is_empty() {
        return Ok(text);
    }

    let finish_reason = value
        .pointer("/choices/0/finish_reason")
        .and_then(|item| item.as_str())
        .unwrap_or("null");
    let native_finish_reason = value
        .pointer("/choices/0/native_finish_reason")
        .and_then(|item| item.as_str())
        .unwrap_or("null");
    let completion_tokens = value
        .pointer("/usage/completion_tokens")
        .and_then(|item| item.as_u64())
        .unwrap_or(0);
    let reasoning_tokens = value
        .pointer("/usage/completion_tokens_details/reasoning_tokens")
        .and_then(|item| item.as_u64())
        .unwrap_or(0);

    Err(format!(
        "empty model response (finish_reason={finish_reason}, \
         native_finish_reason={native_finish_reason}, \
         completion_tokens={completion_tokens}, reasoning_tokens={reasoning_tokens})"
    ))
}

fn compact_provider_body(body: &str) -> String {
    let compact = body.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        return "no response body".into();
    }
    compact.chars().take(600).collect()
}

#[cfg(test)]
mod openai_compat_tests {
    use super::extract_openai_message;

    #[test]
    fn extracts_string_content() {
        let value = serde_json::json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {"content": "NEMO ONLINE"}
            }]
        });
        assert_eq!(extract_openai_message(&value).unwrap(), "NEMO ONLINE");
    }

    #[test]
    fn extracts_array_content() {
        let value = serde_json::json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "content": [
                        {"type": "text", "text": "{\"op\":\"done\",\"summary\":\"ok\"}"}
                    ]
                }
            }]
        });
        assert_eq!(
            extract_openai_message(&value).unwrap(),
            "{\"op\":\"done\",\"summary\":\"ok\"}"
        );
    }

    #[test]
    fn reports_reasoning_budget_exhaustion() {
        let value = serde_json::json!({
            "choices": [{
                "finish_reason": "length",
                "native_finish_reason": "max_tokens",
                "message": {"content": null}
            }],
            "usage": {
                "completion_tokens": 1200,
                "completion_tokens_details": {
                    "reasoning_tokens": 1200
                }
            }
        });
        let error = extract_openai_message(&value).unwrap_err();
        assert!(error.contains("finish_reason=length"));
        assert!(error.contains("reasoning_tokens=1200"));
    }
}
