//! Plugin command API (v0.3).
//!
//! Plugins are JSON manifests in `~/.lumenshell/plugins/`:
//!
//! ```json
//! {
//!   "name": "hello",
//!   "summary": "Say hello from a plugin",
//!   "run": "echo",
//!   "args": ["Hello from plugin!"]
//! }
//! ```
//!
//! `run` is an external program (or a Lumen builtin name via the shell).
//! Optional `args` are prepended before user-supplied arguments.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub name: String,
    #[serde(default)]
    pub summary: String,
    /// Program or command to invoke.
    pub run: String,
    /// Fixed args prepended before user args.
    #[serde(default)]
    pub args: Vec<String>,
    /// Optional aliases for the plugin command.
    #[serde(default)]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct PluginRegistry {
    pub plugins: Vec<PluginManifest>,
}

impl PluginRegistry {
    pub fn plugins_dir() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("plugins"))
    }

    pub fn ensure_dir() -> LumenResult<PathBuf> {
        let dir = Self::plugins_dir()?;
        fs::create_dir_all(&dir)?;
        // Seed an example if empty.
        let example = dir.join("example-hello.json");
        if !example.exists() {
            let sample = PluginManifest {
                name: "hello-plugin".into(),
                summary: "Example plugin — prints a greeting".into(),
                run: "echo".into(),
                args: vec!["Hello from a LumenShell plugin.".into()],
                aliases: vec!["hp".into()],
            };
            let raw = serde_json::to_string_pretty(&sample)
                .map_err(|e| LumenError::Other(e.to_string()))?;
            fs::write(example, raw)?;
        }
        Ok(dir)
    }

    pub fn load() -> LumenResult<Self> {
        let dir = Self::ensure_dir()?;
        let mut plugins = Vec::new();
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                match fs::read_to_string(&path) {
                    Ok(raw) => match serde_json::from_str::<PluginManifest>(&raw) {
                        Ok(m) if !m.name.is_empty() && !m.run.is_empty() => {
                            plugins.push(m);
                        }
                        Ok(_) => {
                            eprintln!(
                                "{}",
                                LumenTheme::warn_style()
                                    .paint(format!("plugin skipped (invalid): {}", path.display()))
                            );
                        }
                        Err(e) => {
                            eprintln!(
                                "{}",
                                LumenTheme::warn_style()
                                    .paint(format!("plugin parse error {}: {e}", path.display()))
                            );
                        }
                    },
                    Err(e) => {
                        eprintln!(
                            "{}",
                            LumenTheme::warn_style()
                                .paint(format!("plugin read error {}: {e}", path.display()))
                        );
                    }
                }
            }
        }
        plugins.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Self { plugins })
    }

    pub fn find(&self, name: &str) -> Option<&PluginManifest> {
        self.plugins
            .iter()
            .find(|p| p.name == name || p.aliases.iter().any(|a| a == name))
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.plugins.iter().map(|p| p.name.clone()).collect();
        for p in &self.plugins {
            names.extend(p.aliases.clone());
        }
        names
    }

    /// Expand a plugin invocation into tokens to execute.
    pub fn expand(&self, name: &str, user_args: &[String]) -> Option<Vec<String>> {
        let p = self.find(name)?;
        let mut tokens = vec![p.run.clone()];
        tokens.extend(p.args.clone());
        tokens.extend(user_args.iter().cloned());
        Some(tokens)
    }

    pub fn print_list(&self) {
        if self.plugins.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no plugins loaded)"));
            println!(
                "{}",
                LumenTheme::muted().paint(format!(
                    "Drop JSON manifests into {}",
                    Self::plugins_dir()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|_| "~/.lumenshell/plugins".into())
                ))
            );
            return;
        }
        println!("{}", LumenTheme::heading().paint("Plugins"));
        for p in &self.plugins {
            let aliases = if p.aliases.is_empty() {
                String::new()
            } else {
                format!(" ({})", p.aliases.join(", "))
            };
            println!(
                "  {}{}  {}",
                LumenTheme::accent().paint(p.name.as_str()),
                LumenTheme::muted().paint(aliases),
                LumenTheme::body().paint(if p.summary.is_empty() {
                    p.run.as_str()
                } else {
                    p.summary.as_str()
                })
            );
        }
    }
}
