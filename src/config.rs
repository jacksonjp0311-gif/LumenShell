//! Configuration loading and persistence for LumenShell.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::error::{LumenError, LumenResult};

/// Runtime configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Shell display name in the prompt.
    pub shell_name: String,
    /// Whether governance dry-run is the default for agent actions.
    pub default_dry_run: bool,
    /// Require confirmation for potentially destructive commands.
    pub confirm_destructive: bool,
    /// Show rich / luminous prompt decorations.
    pub luminous_prompt: bool,
    /// Enable adaptive preference learning.
    pub adaptive_enabled: bool,
    /// Maximum history entries kept in memory.
    pub history_limit: usize,
    /// Path to audit log file (relative to data dir if not absolute).
    pub audit_log: String,
    /// Color theme preset: lumen | aurora | ember | mono
    #[serde(default = "default_theme")]
    pub theme_preset: String,
    /// Cybernetic mind output: dual | human | mind
    #[serde(default = "default_mind")]
    pub mind_mode: String,
    /// Use reedline fancy editor (false = reliable basic Enter mode).
    #[serde(default)]
    pub fancy_repl: bool,
    /// Phi mind-watch enabled.
    #[serde(default = "default_true")]
    pub watcher_enabled: bool,
    /// Provider: ollama | openrouter | xai | off
    #[serde(default = "default_provider")]
    pub watcher_provider: String,
    /// Model id (e.g. phi4-mini).
    #[serde(default = "default_watcher_model")]
    pub watcher_model: String,
    /// Ollama base URL.
    #[serde(default = "default_endpoint")]
    pub watcher_endpoint: String,
    /// Reflect after every command (true) or only unknown/errors/explicit asks (false).
    /// Default false = shell-first; use `phi <question>` when you want conversation.
    #[serde(default = "default_false")]
    pub watcher_reflect_always: bool,
    /// Animate mind output top→bottom (false = instant print).
    #[serde(default = "default_true")]
    pub mind_cascade: bool,
    /// Hybrid mind: Perci classifies/answers local domains; full mind escalates.
    /// Default true when Perci is available — safe no-op if Perci is missing.
    #[serde(default = "default_true")]
    pub perci_hybrid: bool,
}

fn default_theme() -> String {
    "lumen".into()
}

fn default_mind() -> String {
    "human".into()
}

fn default_true() -> bool {
    true
}

fn default_false() -> bool {
    false
}

fn default_provider() -> String {
    "ollama".into()
}

fn default_watcher_model() -> String {
    "phi4-mini".into()
}

fn default_endpoint() -> String {
    "http://127.0.0.1:11434".into()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            shell_name: "Lumen".into(),
            default_dry_run: true,
            confirm_destructive: true,
            luminous_prompt: true,
            adaptive_enabled: true,
            history_limit: 2000,
            audit_log: "audit.jsonl".into(),
            theme_preset: default_theme(),
            mind_mode: default_mind(),
            fancy_repl: false,
            watcher_enabled: true,
            watcher_provider: default_provider(),
            watcher_model: default_watcher_model(),
            watcher_endpoint: default_endpoint(),
            watcher_reflect_always: false,
            mind_cascade: true,
            perci_hybrid: true,
        }
    }
}

impl Config {
    /// Resolve the LumenShell config directory: `~/.lumenshell/`
    pub fn config_dir() -> LumenResult<PathBuf> {
        let base = dirs::home_dir()
            .ok_or_else(|| LumenError::Other("could not resolve home directory".into()))?;
        Ok(base.join(".lumenshell"))
    }

    /// Resolve the data directory (audit, adaptive prefs).
    pub fn data_dir() -> LumenResult<PathBuf> {
        Self::config_dir()
    }

    pub fn config_path() -> LumenResult<PathBuf> {
        Ok(Self::config_dir()?.join("config.json"))
    }

    /// Ensure config/data directories exist.
    pub fn ensure_dirs() -> LumenResult<()> {
        let dir = Self::config_dir()?;
        fs::create_dir_all(&dir)?;
        Ok(())
    }

    /// Load config from disk, or create defaults.
    pub fn load_or_default() -> LumenResult<Self> {
        Self::ensure_dirs()?;
        let path = Self::config_path()?;
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            let mut cfg: Config = serde_json::from_str(&raw)
                .map_err(|e| LumenError::Other(format!("config parse error: {e}")))?;
            // Brand lock: display name is "Lumen"
            if cfg.shell_name.eq_ignore_ascii_case("lumen") {
                cfg.shell_name = "Lumen".into();
            }
            Ok(cfg)
        } else {
            let cfg = Config::default();
            cfg.save()?;
            Ok(cfg)
        }
    }

    pub fn save(&self) -> LumenResult<()> {
        Self::ensure_dirs()?;
        let path = Self::config_path()?;
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| LumenError::Other(format!("config serialize error: {e}")))?;
        fs::write(path, raw)?;
        Ok(())
    }

    pub fn audit_log_path(&self) -> LumenResult<PathBuf> {
        let p = PathBuf::from(&self.audit_log);
        if p.is_absolute() {
            Ok(p)
        } else {
            Ok(Self::data_dir()?.join(p))
        }
    }
}
