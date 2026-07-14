//! Lightweight structured text protocol for AI agents.
//!
//! Format (human-readable, not heavy JSON):
//!
//! ```text
//! [AGENT:name]
//! intent: ...
//! context: ...
//! action: ...
//! governance: dry_run=true
//! ```

use crate::error::{LumenError, LumenResult};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;

static AGENT_HEADER: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^\[AGENT:([^\]]+)\]\s*$").unwrap());

/// A parsed agent message block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMessage {
    /// Agent identifier (from `[AGENT:name]`).
    pub agent: String,
    /// High-level intent description.
    pub intent: Option<String>,
    /// Optional context string.
    pub context: Option<String>,
    /// Action to perform (usually a shell command or NL request).
    pub action: Option<String>,
    /// Governance key=value pairs (e.g. dry_run=true).
    pub governance: HashMap<String, String>,
    /// Any additional free-form fields.
    pub extra: HashMap<String, String>,
}

impl AgentMessage {
    pub fn dry_run(&self) -> Option<bool> {
        self.governance
            .get("dry_run")
            .map(|v| matches!(v.to_lowercase().as_str(), "true" | "1" | "yes"))
    }

    pub fn require_confirm(&self) -> Option<bool> {
        self.governance
            .get("confirm")
            .map(|v| matches!(v.to_lowercase().as_str(), "true" | "1" | "yes"))
    }
}

/// Detect whether input looks like an agent protocol block.
pub fn looks_like_agent_protocol(input: &str) -> bool {
    let trimmed = input.trim_start();
    trimmed
        .lines()
        .next()
        .is_some_and(|line| AGENT_HEADER.is_match(line.trim()))
}

/// Parse a multi-line agent protocol message.
pub fn parse_agent_message(input: &str) -> LumenResult<AgentMessage> {
    let mut lines = input.lines().map(str::trim).filter(|l| !l.is_empty());

    let header = lines
        .next()
        .ok_or_else(|| LumenError::Protocol("empty agent message".into()))?;

    let caps = AGENT_HEADER.captures(header).ok_or_else(|| {
        LumenError::Protocol(format!("expected [AGENT:name] header, got: {header}"))
    })?;

    let agent = caps
        .get(1)
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| LumenError::Protocol("empty agent name".into()))?;

    let mut intent = None;
    let mut context = None;
    let mut action = None;
    let mut governance = HashMap::new();
    let mut extra = HashMap::new();

    for line in lines {
        if let Some((key, value)) = split_kv(line) {
            let key_l = key.to_lowercase();
            match key_l.as_str() {
                "intent" => intent = Some(value.to_string()),
                "context" => context = Some(value.to_string()),
                "action" => action = Some(value.to_string()),
                "governance" => {
                    parse_governance(value, &mut governance);
                }
                _ => {
                    extra.insert(key_l, value.to_string());
                }
            }
        }
    }

    Ok(AgentMessage {
        agent,
        intent,
        context,
        action,
        governance,
        extra,
    })
}

fn split_kv(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split_once(':')?;
    Some((k.trim(), v.trim()))
}

fn parse_governance(value: &str, out: &mut HashMap<String, String>) {
    // Supports: dry_run=true confirm=false  OR  dry_run=true, confirm=false
    for part in value.split(|c: char| c == ',' || c.is_whitespace()) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((k, v)) = part.split_once('=') {
            out.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
}

/// Format an agent message back to the lightweight text protocol.
pub fn format_agent_message(msg: &AgentMessage) -> String {
    let mut out = format!("[AGENT:{}]\n", msg.agent);
    if let Some(ref i) = msg.intent {
        out.push_str(&format!("intent: {i}\n"));
    }
    if let Some(ref c) = msg.context {
        out.push_str(&format!("context: {c}\n"));
    }
    if let Some(ref a) = msg.action {
        out.push_str(&format!("action: {a}\n"));
    }
    if !msg.governance.is_empty() {
        let pairs: Vec<String> = msg
            .governance
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        out.push_str(&format!("governance: {}\n", pairs.join(" ")));
    }
    for (k, v) in &msg.extra {
        out.push_str(&format!("{k}: {v}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_agent_block() {
        let input = r#"[AGENT:codex]
intent: list project files
context: workspace root
action: ls
governance: dry_run=true confirm=false
"#;
        let msg = parse_agent_message(input).unwrap();
        assert_eq!(msg.agent, "codex");
        assert_eq!(msg.intent.as_deref(), Some("list project files"));
        assert_eq!(msg.action.as_deref(), Some("ls"));
        assert_eq!(msg.dry_run(), Some(true));
        assert_eq!(msg.require_confirm(), Some(false));
    }

    #[test]
    fn reject_missing_header() {
        let err = parse_agent_message("intent: x\naction: y").unwrap_err();
        assert!(matches!(err, LumenError::Protocol(_)));
    }

    #[test]
    fn roundtrip_format() {
        let input = "[AGENT:helper]\naction: pwd\ngovernance: dry_run=true\n";
        let msg = parse_agent_message(input).unwrap();
        let out = format_agent_message(&msg);
        let again = parse_agent_message(&out).unwrap();
        assert_eq!(msg.agent, again.agent);
        assert_eq!(msg.action, again.action);
        assert_eq!(msg.dry_run(), again.dry_run());
    }
}
