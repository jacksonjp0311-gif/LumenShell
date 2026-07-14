//! Adaptive behavior — learns simple user preferences over time.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};

/// Lightweight preference model stored as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Preferences {
    /// Command name → usage count.
    pub command_counts: HashMap<String, u64>,
    /// Last working directories (most recent last).
    pub recent_dirs: Vec<String>,
    /// User-set aliases: alias → expansion.
    pub aliases: HashMap<String, String>,
    /// Preferred listing style, etc.
    pub flags: HashMap<String, String>,
}

impl Preferences {
    fn path() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("preferences.json"))
    }

    pub fn load() -> LumenResult<Self> {
        Config::ensure_dirs()?;
        let path = Self::path()?;
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            let prefs: Preferences = serde_json::from_str(&raw)
                .map_err(|e| LumenError::Other(format!("preferences parse: {e}")))?;
            Ok(prefs)
        } else {
            Ok(Preferences::default())
        }
    }

    pub fn save(&self) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let path = Self::path()?;
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| LumenError::Other(format!("preferences serialize: {e}")))?;
        fs::write(path, raw)?;
        Ok(())
    }

    /// Record a successful command invocation.
    pub fn record_command(&mut self, name: &str) {
        *self.command_counts.entry(name.to_string()).or_insert(0) += 1;
    }

    /// Track directory visits for suggestions.
    pub fn record_dir(&mut self, dir: &str) {
        self.recent_dirs.retain(|d| d != dir);
        self.recent_dirs.push(dir.to_string());
        const MAX: usize = 32;
        if self.recent_dirs.len() > MAX {
            let excess = self.recent_dirs.len() - MAX;
            self.recent_dirs.drain(0..excess);
        }
    }

    /// Top-N most used command names.
    pub fn top_commands(&self, n: usize) -> Vec<(String, u64)> {
        let mut items: Vec<_> = self
            .command_counts
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        items.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        items.truncate(n);
        items
    }

    /// Suggest command completions based on prefix + usage frequency.
    pub fn suggest(&self, prefix: &str, builtins: &[&str], limit: usize) -> Vec<String> {
        let prefix_l = prefix.to_lowercase();
        let mut scored: Vec<(u64, String)> = builtins
            .iter()
            .filter(|c| c.to_lowercase().starts_with(&prefix_l))
            .map(|c| {
                let score = self.command_counts.get(*c).copied().unwrap_or(0);
                (score, (*c).to_string())
            })
            .collect();

        // Also include aliases.
        for alias in self.aliases.keys() {
            if alias.to_lowercase().starts_with(&prefix_l) {
                let score = self.command_counts.get(alias).copied().unwrap_or(0);
                scored.push((score, alias.clone()));
            }
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        scored.dedup_by(|a, b| a.1 == b.1);
        scored.into_iter().take(limit).map(|(_, s)| s).collect()
    }

    pub fn set_alias(&mut self, name: &str, expansion: &str) {
        self.aliases.insert(name.to_string(), expansion.to_string());
    }

    pub fn expand_alias<'a>(&'a self, token: &str) -> Option<&'a str> {
        self.aliases.get(token).map(|s| s.as_str())
    }
}
