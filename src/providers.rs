//! AI provider registry — Ollama first; OpenRouter / xAI selectable later.

use serde::{Deserialize, Serialize};
use std::env;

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
    let or_key = env::var("OPENROUTER_API_KEY").is_ok();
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
        ProviderKind::OpenRouter => "openai/gpt-4o-mini",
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
            if m.contains("claude") {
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
            num_ctx: 6144,
            num_predict: 900,
            max_tokens: 1200,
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
            env::var("OPENROUTER_API_KEY").ok(),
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
    let body = serde_json::json!({
        "model": model,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user}
        ],
        "temperature": opts.temperature,
        "max_tokens": opts.max_tokens
    });

    let resp = ureq::post(url)
        .timeout(std::time::Duration::from_secs(120))
        .set("Content-Type", "application/json")
        .set("Authorization", &format!("Bearer {key}"))
        .set("HTTP-Referer", "https://github.com/lumenshell")
        .set("X-Title", app)
        .send_json(body)
        .map_err(|e| format!("provider error: {e}"))?;

    let v: serde_json::Value = resp.into_json().map_err(|e| format!("bad json: {e}"))?;

    v.pointer("/choices/0/message/content")
        .and_then(|c| c.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "empty model response".into())
}
