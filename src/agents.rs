//! Multi-agent session channels (v0.3).
//!
//! Named agents share one LumenShell session. Each channel tracks identity,
//! last intent, and message count — the collaboration layer for humans + AIs.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::theme::LumenTheme;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentChannel {
    pub name: String,
    pub last_intent: Option<String>,
    pub last_action: Option<String>,
    pub messages: u64,
    pub created_at: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    /// Free-form notes / system context for this agent.
    pub context: String,
}

impl AgentChannel {
    pub fn new(name: impl Into<String>) -> Self {
        let now = Utc::now();
        Self {
            name: name.into(),
            last_intent: None,
            last_action: None,
            messages: 0,
            created_at: now,
            last_seen: now,
            context: String::new(),
        }
    }

    pub fn touch(&mut self, intent: Option<String>, action: Option<String>) {
        self.messages += 1;
        self.last_seen = Utc::now();
        if intent.is_some() {
            self.last_intent = intent;
        }
        if action.is_some() {
            self.last_action = action;
        }
    }
}

/// All agent channels for a session.
#[derive(Debug, Default)]
pub struct AgentHub {
    pub channels: HashMap<String, AgentChannel>,
    /// Currently focused agent (for prompt / status).
    pub active: Option<String>,
}

impl AgentHub {
    pub fn new() -> Self {
        Self {
            channels: HashMap::new(),
            active: None,
        }
    }

    pub fn ensure(&mut self, name: &str) -> &mut AgentChannel {
        if !self.channels.contains_key(name) {
            self.channels
                .insert(name.to_string(), AgentChannel::new(name));
        }
        self.channels.get_mut(name).expect("just inserted")
    }

    pub fn record(&mut self, name: &str, intent: Option<String>, action: Option<String>) {
        let ch = self.ensure(name);
        ch.touch(intent, action);
        self.active = Some(name.to_string());
    }

    pub fn set_active(&mut self, name: &str) -> bool {
        if self.channels.contains_key(name) || name == "human" {
            if name != "human" {
                self.ensure(name);
            }
            self.active = if name == "human" {
                None
            } else {
                Some(name.to_string())
            };
            true
        } else {
            self.ensure(name);
            self.active = Some(name.to_string());
            true
        }
    }

    pub fn set_context(&mut self, name: &str, ctx: &str) {
        self.ensure(name).context = ctx.to_string();
    }

    pub fn list_sorted(&self) -> Vec<&AgentChannel> {
        let mut v: Vec<_> = self.channels.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }

    pub fn print_list(&self) {
        println!("{}", LumenTheme::heading().paint("Agent channels"));
        if self.channels.is_empty() {
            println!(
                "{}",
                LumenTheme::muted()
                    .paint("(none yet — paste an [AGENT:name] block or use: agent open <name>)")
            );
            return;
        }
        for ch in self.list_sorted() {
            let active = self.active.as_deref() == Some(ch.name.as_str());
            let mark = if active { "*" } else { " " };
            println!(
                "  {} {}  msgs:{}  {}",
                LumenTheme::agent_style().paint(mark),
                LumenTheme::agent_style().paint(ch.name.as_str()),
                LumenTheme::muted().paint(ch.messages.to_string()),
                LumenTheme::body().paint(ch.last_intent.clone().unwrap_or_else(|| "—".into()))
            );
            if !ch.context.is_empty() {
                println!(
                    "      {} {}",
                    LumenTheme::muted().paint("ctx:"),
                    LumenTheme::body().paint(ch.context.as_str())
                );
            }
        }
        match &self.active {
            Some(a) => println!(
                "  {} {}",
                LumenTheme::muted().paint("active:"),
                LumenTheme::agent_style().paint(a.as_str())
            ),
            None => println!(
                "  {} {}",
                LumenTheme::muted().paint("active:"),
                LumenTheme::body().paint("human")
            ),
        }
    }
}
