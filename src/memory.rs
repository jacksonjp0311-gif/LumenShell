//! Persistent memory — facts and notes that survive sessions.
//!
//! Token-saving: agents `recall` compressed knowledge instead of re-discovering the system.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;
use crate::value::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntry {
    pub key: String,
    pub value: String,
    pub tags: Vec<String>,
    pub updated: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MemoryStore {
    pub entries: Vec<MemoryEntry>,
}

impl MemoryStore {
    fn path() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("memory.json"))
    }

    pub fn load() -> LumenResult<Self> {
        Config::ensure_dirs()?;
        let path = Self::path()?;
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            Ok(serde_json::from_str(&raw)
                .map_err(|e| LumenError::Other(format!("memory parse: {e}")))?)
        } else {
            Ok(Self::default())
        }
    }

    pub fn save(&self) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| LumenError::Other(format!("memory serialize: {e}")))?;
        fs::write(Self::path()?, raw)?;
        Ok(())
    }

    pub fn remember(&mut self, key: &str, value: &str, tags: Vec<String>) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.key == key) {
            e.value = value.to_string();
            e.tags = tags;
            e.updated = Utc::now();
        } else {
            self.entries.push(MemoryEntry {
                key: key.to_string(),
                value: value.to_string(),
                tags,
                updated: Utc::now(),
            });
        }
        self.entries.sort_by(|a, b| a.key.cmp(&b.key));
    }

    pub fn forget(&mut self, key: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.key != key);
        self.entries.len() < before
    }

    pub fn recall(&self, query: Option<&str>) -> Vec<&MemoryEntry> {
        match query {
            None => self.entries.iter().collect(),
            Some(q) => {
                let q = q.to_lowercase();
                self.entries
                    .iter()
                    .filter(|e| {
                        e.key.to_lowercase().contains(&q)
                            || e.value.to_lowercase().contains(&q)
                            || e.tags.iter().any(|t| t.to_lowercase().contains(&q))
                    })
                    .collect()
            }
        }
    }

    /// Compressed block for agent context (token-efficient).
    pub fn compress(&self, limit: usize) -> String {
        let mut lines = Vec::new();
        for e in self
            .entries
            .iter()
            .rev()
            .take(limit)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            lines.push(format!("{}: {}", e.key, truncate(&e.value, 120)));
        }
        if lines.is_empty() {
            "(no memories)".into()
        } else {
            lines.join("\n")
        }
    }

    pub fn as_table(&self, query: Option<&str>) -> Value {
        let rows: Vec<Vec<String>> = self
            .recall(query)
            .into_iter()
            .map(|e| {
                vec![
                    e.key.clone(),
                    truncate(&e.value, 60),
                    e.tags.join(","),
                    e.updated.format("%Y-%m-%d").to_string(),
                ]
            })
            .collect();
        Value::table(
            vec![
                "key".into(),
                "value".into(),
                "tags".into(),
                "updated".into(),
            ],
            rows,
        )
    }

    pub fn print_recall(&self, query: Option<&str>) {
        let hits = self.recall(query);
        if hits.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no memories match)"));
            return;
        }
        for e in hits {
            println!(
                "  {}  {}",
                LumenTheme::accent().paint(format!("{:<16}", e.key)),
                LumenTheme::body().paint(&e.value)
            );
        }
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}
