//! Runtime capability registry — detect tools at startup, never invent them.

use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

/// Known tools Lumen may suggest or rewrite around.
pub const TRACKED: &[&str] = &[
    "git", "python3", "python", "py", "node", "npm", "npx", "php",
];

#[derive(Debug, Clone)]
pub struct ToolInfo {
    pub name: String,
    pub path: PathBuf,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CapabilityRegistry {
    tools: BTreeMap<String, ToolInfo>,
    probed_at: Option<Instant>,
}

impl CapabilityRegistry {
    pub fn probe() -> Self {
        let mut reg = Self::default();
        reg.refresh();
        reg
    }

    pub fn refresh(&mut self) {
        self.tools.clear();
        for name in TRACKED {
            if let Some(path) = which(name) {
                let version = probe_version(name, &path);
                self.tools.insert(
                    (*name).to_string(),
                    ToolInfo {
                        name: (*name).to_string(),
                        path,
                        version,
                    },
                );
            }
        }
        self.probed_at = Some(Instant::now());
    }

    pub fn has(&self, name: &str) -> bool {
        self.tools.contains_key(name)
    }

    pub fn get(&self, name: &str) -> Option<&ToolInfo> {
        self.tools.get(name)
    }

    pub fn path_of(&self, name: &str) -> Option<&PathBuf> {
        self.tools.get(name).map(|t| &t.path)
    }

    /// Prefer python3, then python, then Windows `py` launcher.
    pub fn python_equivalents(&self) -> Vec<String> {
        let order = ["python3", "python", "py"];
        order
            .iter()
            .filter(|n| self.has(n))
            .map(|s| (*s).to_string())
            .collect()
    }

    /// Equivalents for a missing executable (currently python family).
    pub fn equivalents_for(&self, missing: &str) -> Vec<String> {
        match missing {
            "python3" | "python" | "py" => self
                .python_equivalents()
                .into_iter()
                .filter(|e| e != missing)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Compact summary for PHI / status (only available tools).
    pub fn summary_lines(&self) -> Vec<String> {
        self.tools
            .values()
            .map(|t| {
                let ver = t.version.as_deref().unwrap_or("?");
                format!("{} @ {} ({ver})", t.name, t.path.display())
            })
            .collect()
    }

    pub fn available_names(&self) -> Vec<String> {
        self.tools.keys().cloned().collect()
    }

    pub fn age(&self) -> Option<Duration> {
        self.probed_at.map(|t| t.elapsed())
    }
}

/// Resolve an executable on PATH (Windows: .exe/.cmd/.bat/.com).
pub fn which(name: &str) -> Option<PathBuf> {
    // Absolute / relative path that exists
    let as_path = PathBuf::from(name);
    if as_path.components().count() > 1 || name.contains('/') || name.contains('\\') {
        if as_path.is_file() {
            return Some(as_path);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat", "com"] {
                let c = PathBuf::from(format!("{name}.{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }

    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat", "com"] {
                let c = dir.join(format!("{name}.{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

fn probe_version(name: &str, path: &PathBuf) -> Option<String> {
    let args: &[&str] = match name {
        "git" => &["--version"],
        "node" | "npm" | "npx" | "php" | "python" | "python3" => &["--version"],
        "py" => &["-V"],
        _ => &["--version"],
    };
    let output = Command::new(path)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    if text.trim().is_empty() {
        text = String::from_utf8_lossy(&output.stderr).to_string();
    }
    let line = text.lines().next()?.trim().to_string();
    if line.is_empty() {
        None
    } else {
        Some(truncate(&line, 80))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_finds_something_on_path() {
        // On Windows `cmd` always exists; on Unix `sh` or `ls` usually does.
        #[cfg(windows)]
        {
            assert!(which("cmd").is_some() || which("where").is_some());
        }
        #[cfg(not(windows))]
        {
            assert!(which("sh").is_some() || which("ls").is_some());
        }
    }

    #[test]
    fn probe_does_not_panic() {
        let reg = CapabilityRegistry::probe();
        let _ = reg.available_names();
        let _ = reg.python_equivalents();
    }
}
