//! Cortex-inspired selective memory for Lumen.
//!
//! Ported concepts from Desktop/Cortex (hippocampus / episodic / durable facts):
//! - local-first persistence across sessions
//! - recommend-only (never executes code)
//! - selective: no errors, no code dumps, no ballooning
//!
//! Storage: `~/.lumenshell/cortex/events.jsonl` + `durable.json`

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;
use crate::value::Value;

/// Event kinds allowed into durable memory (Cortex-style).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Decision,
    Insight,
    Discovery,
    Preference,
    Note,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Decision => "decision",
            Self::Insight => "insight",
            Self::Discovery => "discovery",
            Self::Preference => "preference",
            Self::Note => "note",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "decision" | "dec" => Some(Self::Decision),
            "insight" | "idea" => Some(Self::Insight),
            "discovery" | "find" => Some(Self::Discovery),
            "preference" | "pref" => Some(Self::Preference),
            "note" => Some(Self::Note),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CortexEvent {
    pub id: String,
    pub kind: EventKind,
    pub text: String,
    pub source: String,
    pub created: DateTime<Utc>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Living cortex memory organ.
#[derive(Debug, Clone, Default)]
pub struct CortexMemory {
    pub events: Vec<CortexEvent>,
    /// Cap total events retained on disk (oldest pruned).
    pub max_events: usize,
}

impl CortexMemory {
    pub fn home() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("cortex"))
    }

    fn events_path() -> LumenResult<PathBuf> {
        Ok(Self::home()?.join("events.jsonl"))
    }

    pub fn load() -> LumenResult<Self> {
        Config::ensure_dirs()?;
        let home = Self::home()?;
        fs::create_dir_all(&home)?;
        let path = Self::events_path()?;
        let mut events = Vec::new();
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            for line in raw.lines() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                if let Ok(ev) = serde_json::from_str::<CortexEvent>(line) {
                    // never reload obvious code dumps
                    if !looks_like_code_dump(&ev.text) {
                        events.push(ev);
                    }
                }
            }
        }
        let mut mem = Self {
            events,
            max_events: 400,
        };
        mem.prune();
        Ok(mem)
    }

    pub fn save_all(&self) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let home = Self::home()?;
        fs::create_dir_all(&home)?;
        let path = Self::events_path()?;
        let mut f = fs::File::create(&path)?;
        for ev in &self.events {
            let line = serde_json::to_string(ev).map_err(|e| LumenError::Other(e.to_string()))?;
            writeln!(f, "{line}")?;
        }
        Ok(())
    }

    fn append_disk(ev: &CortexEvent) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let home = Self::home()?;
        fs::create_dir_all(&home)?;
        let path = Self::events_path()?;
        let mut f = OpenOptions::new().create(true).append(true).open(path)?;
        let line = serde_json::to_string(ev).map_err(|e| LumenError::Other(e.to_string()))?;
        writeln!(f, "{line}")?;
        Ok(())
    }

    pub fn prune(&mut self) {
        if self.events.len() > self.max_events {
            let drop_n = self.events.len() - self.max_events;
            self.events.drain(0..drop_n);
        }
    }

    /// Record a selective memory. Rejects errors / code dumps / empty / huge text.
    pub fn remember(
        &mut self,
        kind: EventKind,
        text: &str,
        source: &str,
        tags: Vec<String>,
    ) -> LumenResult<bool> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(false);
        }
        if text.chars().count() > 400 {
            return Ok(false); // no balloon
        }
        if looks_like_code_dump(text) {
            return Ok(false);
        }
        if looks_like_error_text(text) {
            return Ok(false);
        }
        // Dedup exact recent text
        if self
            .events
            .iter()
            .rev()
            .take(30)
            .any(|e| e.text == text && e.kind == kind)
        {
            return Ok(false);
        }

        let ev = CortexEvent {
            id: uuid::Uuid::new_v4().to_string(),
            kind,
            text: text.to_string(),
            source: source.to_string(),
            created: Utc::now(),
            tags,
        };
        Self::append_disk(&ev)?;
        self.events.push(ev);
        self.prune();
        // rewrite periodically when over size
        if self.events.len() % 50 == 0 {
            let _ = self.save_all();
        }
        Ok(true)
    }

    /// Only store successful mind insights (exit==0 path, short, no code).
    pub fn maybe_store_insight(&mut self, mind_name: &str, text: &str, ok: bool) -> bool {
        if !ok {
            return false;
        }
        let compact = compress_insight(text);
        if compact.is_empty() {
            return false;
        }
        self.remember(
            EventKind::Insight,
            &compact,
            mind_name,
            vec!["auto".into(), "mind".into()],
        )
        .unwrap_or(false)
    }

    pub fn query(&self, q: &str, limit: usize) -> Vec<&CortexEvent> {
        let terms = terms(q);
        let mut hits: Vec<(usize, usize, &CortexEvent)> = self
            .events
            .iter()
            .enumerate()
            .filter_map(|(index, e)| {
                let haystack = format!(
                    "{} {} {} {}",
                    e.text,
                    e.kind.as_str(),
                    e.tags.join(" "),
                    e.source
                )
                .to_lowercase();
                let score = terms.iter().filter(|term| haystack.contains(*term)).count();
                (score > 0).then_some((score, index, e))
            })
            .collect();
        hits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        hits.truncate(limit);
        hits.into_iter().map(|(_, _, event)| event).collect()
    }

    pub fn recent(&self, limit: usize) -> Vec<&CortexEvent> {
        self.events.iter().rev().take(limit).collect()
    }

    /// Compact block for mind prompts (token-light).
    pub fn compress_for_prompt(&self, limit: usize) -> String {
        let mut lines = Vec::new();
        for e in self.events.iter().rev().take(limit) {
            lines.push(format!(
                "- [{}] {}",
                e.kind.as_str(),
                truncate(&e.text, 140)
            ));
        }
        if lines.is_empty() {
            "(cortex empty)".into()
        } else {
            lines.join("\n")
        }
    }

    /// Token-light relevance retrieval. Preferences are kept visible while
    /// topical memories are ranked by simple local term overlap (no model call).
    pub fn compress_relevant(&self, query: &str, limit: usize) -> String {
        let mut selected: Vec<&CortexEvent> = self
            .events
            .iter()
            .rev()
            .filter(|e| e.kind == EventKind::Preference)
            .take(2)
            .collect();
        for hit in self.query(query, limit) {
            if !selected.iter().any(|e| e.id == hit.id) {
                selected.push(hit);
            }
            if selected.len() >= limit {
                break;
            }
        }
        if selected.is_empty() {
            return "(no relevant cortex memory)".into();
        }
        selected
            .into_iter()
            .map(|e| format!("- [{}] {}", e.kind.as_str(), truncate(&e.text, 140)))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn as_table(&self, limit: usize) -> Value {
        let rows: Vec<Vec<String>> = self
            .events
            .iter()
            .rev()
            .take(limit)
            .map(|e| {
                vec![
                    e.kind.as_str().into(),
                    truncate(&e.text, 48),
                    e.source.clone(),
                    e.created.format("%m-%d %H:%M").to_string(),
                ]
            })
            .collect();
        Value::table(
            vec!["kind".into(), "text".into(), "source".into(), "when".into()],
            rows,
        )
    }

    pub fn print_recent(&self, limit: usize) {
        let hits = self.recent(limit);
        if hits.is_empty() {
            println!("{}", LumenTheme::muted().paint("(cortex memory empty)"));
            return;
        }
        println!("{}", LumenTheme::heading().paint("Cortex memory"));
        for e in hits {
            println!(
                "  {}  {}",
                LumenTheme::accent().paint(format!("{:<10}", e.kind.as_str())),
                LumenTheme::aloe_style().paint(truncate(&e.text, 90))
            );
        }
    }
}

/// Reject code-like blobs so memory does not balloon.
pub fn looks_like_code_dump(text: &str) -> bool {
    let t = text.trim();
    if t.contains("```") {
        return true;
    }
    let braces = t
        .chars()
        .filter(|c| matches!(c, '{' | '}' | ';' | '#'))
        .count();
    if braces >= 8 {
        return true;
    }
    if t.lines().count() > 8 {
        return true;
    }
    // long path-looking dumps
    if t.matches('\\').count() + t.matches('/').count() > 12 {
        return true;
    }
    false
}

fn looks_like_error_text(text: &str) -> bool {
    let l = text.to_lowercase();
    l.contains("error:")
        || l.contains("failed")
        || l.contains("panic")
        || l.contains("traceback")
        || l.contains("exception")
        || l.contains("command not found")
}

fn compress_insight(text: &str) -> String {
    // First non-empty line, short
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if looks_like_code_dump(t) || looks_like_error_text(t) {
            continue;
        }
        return truncate(t, 220);
    }
    String::new()
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

fn terms(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| !c.is_alphanumeric()) {
        let word = raw.to_lowercase();
        if word.len() >= 3 && !out.contains(&word) {
            out.push(word);
        }
    }
    out
}

#[cfg(test)]
mod relevance_tests {
    use super::*;

    #[test]
    fn query_ranks_multiple_term_matches_first() {
        let now = Utc::now();
        let make = |id: &str, text: &str| CortexEvent {
            id: id.into(),
            kind: EventKind::Insight,
            text: text.into(),
            source: "test".into(),
            created: now,
            tags: vec![],
        };
        let mem = CortexMemory {
            events: vec![
                make("one", "rust compile"),
                make("two", "rust compile release quickly"),
            ],
            max_events: 10,
        };
        assert_eq!(mem.query("rust release", 1)[0].id, "two");
    }
}
