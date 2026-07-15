//! Perci bridge — local associative tool + hybrid first-hop for Lumen.
//!
//! In-tree home: `LumenShell/perci/` (200 MiB `.pwgt` Bitwork pack).
//! Perci is a **tool**, not a full mind: domain classify → local answer when
//! safe → escalate to PHI/NEMO/GROK for code, failures, and deep work.
//!
//! Phase 1: discover / ask / train stage  
//! Phase 2: `classify` domain scores  
//! Phase 3: hybrid mind (route → escalate)

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::learning::LearningStore;
use crate::theme::LumenTheme;

const DEFAULT_WEIGHTS_NAME: &str = "perci-cognitive-v0.1.pwgt";
const DEFAULT_BIN_NAME: &str = if cfg!(windows) { "perci.exe" } else { "perci" };

/// Domains Perci can often answer locally (tool path).
const LOCAL_OK_DOMAINS: &[&str] = &[
    "greeting",
    "identity",
    "math",
    "geometry",
    "memory",
    "english",
    "logic",
    "governance",
    "planning",
    "systems",
    "explanation",
    "science",
    "creativity",
    "comparison",
];

/// Domains that almost always need a full mind.
const ESCALATE_DOMAINS: &[&str] = &["code", "general"];

#[derive(Debug, Clone)]
pub struct PerciInstall {
    pub home: PathBuf,
    pub binary: PathBuf,
    pub weights: PathBuf,
    pub weights_ready: bool,
    pub size_mib: Option<f64>,
    pub in_tree: bool,
}

impl PerciInstall {
    pub fn summary(&self) -> String {
        let place = if self.in_tree { "in-tree" } else { "external" };
        if self.weights_ready {
            format!(
                "ready · {:.0} MiB · {place} · {}",
                self.size_mib.unwrap_or(0.0),
                short_path(&self.home)
            )
        } else {
            format!(
                "binary ok · weights missing · {place} · {}",
                short_path(&self.home)
            )
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClassifyResult {
    pub schema: String,
    pub label: String,
    pub variant: u16,
    pub score: i32,
    pub overlap: u32,
}

impl ClassifyResult {
    pub fn is_confident(&self) -> bool {
        self.score >= 40 && self.overlap >= 8
    }

    /// True when Perci alone is a reasonable answerer for this domain.
    pub fn prefers_local(&self) -> bool {
        if !self.is_confident() {
            return false;
        }
        if ESCALATE_DOMAINS.contains(&self.label.as_str()) {
            return false;
        }
        LOCAL_OK_DOMAINS.contains(&self.label.as_str())
    }
}

/// Hybrid routing decision for the mind-watch path.
#[derive(Debug, Clone)]
pub enum HybridDecision {
    /// Answer with Perci tool only.
    Local {
        classify: ClassifyResult,
        answer: String,
    },
    /// Escalate to full mind; optionally inject domain hint.
    Escalate {
        classify: Option<ClassifyResult>,
        reason: String,
    },
}

/// Discover Perci home, binary, and weight pack (in-tree first).
pub fn discover() -> Option<PerciInstall> {
    let (home, in_tree) = discover_home()?;
    let binary = discover_binary(&home)?;
    let weights = env::var_os("PERCI_WEIGHTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("models").join(DEFAULT_WEIGHTS_NAME));
    let weights_ready = weights.is_file();
    let size_mib = if weights_ready {
        fs::metadata(&weights)
            .ok()
            .map(|m| m.len() as f64 / (1024.0 * 1024.0))
    } else {
        None
    };
    Some(PerciInstall {
        home,
        binary,
        weights,
        weights_ready,
        size_mib,
        in_tree,
    })
}

fn discover_home() -> Option<(PathBuf, bool)> {
    if let Some(h) = env::var_os("PERCI_HOME") {
        let p = PathBuf::from(h);
        if p.is_dir() {
            let in_tree = looks_in_tree(&p);
            return Some((p, in_tree));
        }
    }

    // Prefer in-tree LumenShell/perci over Desktop/perci.
    let mut ordered: Vec<(PathBuf, bool)> = Vec::new();

    // 1) Explicit compile-time crate root
    if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
        ordered.push((PathBuf::from(&manifest).join("perci"), true));
    }

    // 2) Walk up from cwd looking for LumenShell/perci (Cargo.toml + perci/)
    if let Ok(cwd) = env::current_dir() {
        ordered.push((cwd.join("perci"), true));
        let mut cur = cwd.clone();
        for _ in 0..6 {
            let candidate = cur.join("perci");
            if looks_like_perci_home(&candidate) {
                let in_tree = cur.join("Cargo.toml").is_file()
                    && (cur.join("src").join("main.rs").is_file()
                        || cur.join("AGENTS.md").is_file()
                        || cur.join("Agents.md").is_file());
                ordered.push((candidate, in_tree));
            }
            if let Some(parent) = cur.parent() {
                cur = parent.to_path_buf();
            } else {
                break;
            }
        }
    }

    // 3) External fallbacks (legacy Desktop install)
    if let Some(desktop) = dirs::desktop_dir() {
        ordered.push((desktop.join("perci"), false));
    }
    if let Some(home) = dirs::home_dir() {
        ordered.push((home.join("OneDrive").join("Desktop").join("perci"), false));
        ordered.push((home.join("Desktop").join("perci"), false));
        ordered.push((home.join("perci"), false));
    }
    ordered.push((PathBuf::from(r"C:\Users\jacks\OneDrive\Desktop\perci"), false));
    ordered.push((
        PathBuf::from(r"C:\Users\jacks\OneDrive\Desktop\LumenShell\perci"),
        true,
    ));

    for (c, in_tree) in ordered {
        if looks_like_perci_home(&c) {
            let in_tree = in_tree || looks_in_tree(&c);
            return Some((c, in_tree));
        }
    }
    None
}

fn looks_in_tree(perci_home: &Path) -> bool {
    perci_home
        .parent()
        .map(|p| {
            (p.join("AGENTS.md").is_file() || p.join("Agents.md").is_file())
                && p.join("src").join("lib.rs").is_file()
        })
        .unwrap_or(false)
}

fn looks_like_perci_home(p: &Path) -> bool {
    if !p.is_dir() {
        return false;
    }
    p.join("Cargo.toml").is_file()
        || p.join("models").join(DEFAULT_WEIGHTS_NAME).is_file()
        || p.join("target").join("release").join(DEFAULT_BIN_NAME).is_file()
}

fn discover_binary(home: &Path) -> Option<PathBuf> {
    if let Some(b) = env::var_os("PERCI_BIN") {
        let p = PathBuf::from(b);
        if p.is_file() {
            return Some(p);
        }
    }
    let candidates = [
        home.join("target").join("release").join(DEFAULT_BIN_NAME),
        home.join("target").join("debug").join(DEFAULT_BIN_NAME),
        home.join(DEFAULT_BIN_NAME),
    ];
    for c in &candidates {
        if c.is_file() {
            return Some(c.clone());
        }
    }
    which_on_path(DEFAULT_BIN_NAME)
}

fn which_on_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let with_exe = dir.join(format!("{name}.exe"));
            if with_exe.is_file() {
                return Some(with_exe);
            }
        }
    }
    None
}

fn short_path(p: &Path) -> String {
    let s = p.display().to_string();
    if let Some(home) = dirs::home_dir() {
        let hs = home.display().to_string();
        if let Some(rest) = s.strip_prefix(&hs) {
            return format!("~{rest}");
        }
    }
    s
}

fn lumen_perci_memory() -> LumenResult<PathBuf> {
    let dir = Config::data_dir()?.join("perci");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("memory.mem"))
}

fn base_command(install: &PerciInstall) -> LumenResult<Command> {
    let mem = lumen_perci_memory()?;
    let personality = install.home.join("config").join("personality.prompt");
    let mut cmd = Command::new(&install.binary);
    cmd.env("PERCI_WEIGHTS", &install.weights);
    cmd.env("PERCI_MEMORY", &mem);
    if personality.is_file() {
        cmd.env("PERCI_PERSONALITY", &personality);
    }
    cmd.current_dir(&install.home);
    Ok(cmd)
}

/// Run `perci ask <prompt>`.
pub fn ask(prompt: &str) -> Result<String, String> {
    let install = discover().ok_or_else(|| {
        "Perci not found. Build in-tree: cd perci; cargo build --release (or set PERCI_HOME)."
            .to_string()
    })?;
    if !install.weights_ready {
        return Err(format!(
            "Perci binary found but weights missing at {}",
            install.weights.display()
        ));
    }
    let mut cmd = base_command(&install).map_err(|e| e.to_string())?;
    cmd.arg("ask").arg(prompt);
    run_text(&mut cmd)
}

/// Phase 2: domain classification (JSON from `perci classify`).
pub fn classify(prompt: &str) -> Result<ClassifyResult, String> {
    let install = discover().ok_or_else(|| "Perci not found".to_string())?;
    if !install.weights_ready {
        return Err("Perci weights not attached".into());
    }
    let mut cmd = base_command(&install).map_err(|e| e.to_string())?;
    cmd.arg("classify").arg(prompt);
    let text = run_text(&mut cmd)?;
    // Take last non-empty line (in case of noise).
    let line = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .ok_or_else(|| "empty classify output".to_string())?;
    serde_json::from_str(line).map_err(|e| format!("classify parse: {e} · raw={line}"))
}

fn run_text(cmd: &mut Command) -> Result<String, String> {
    let output = cmd
        .output()
        .map_err(|e| format!("failed to launch perci: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let out = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "perci exit {}: {}{}",
            output.status.code().unwrap_or(-1),
            err.trim(),
            if out.trim().is_empty() {
                String::new()
            } else {
                format!(" | {}", out.trim())
            }
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        Err("perci returned empty response".into())
    } else {
        Ok(text)
    }
}

/// Phase 3: decide local Perci vs escalate to full mind.
///
/// `force_deep` — failures, forge, long act prompts, etc.
pub fn hybrid_decide(prompt: &str, force_deep: bool) -> HybridDecision {
    if force_deep {
        return HybridDecision::Escalate {
            classify: classify(prompt).ok(),
            reason: "deep path (code/failure/agent)".into(),
        };
    }
    if looks_deep_prompt(prompt) {
        return HybridDecision::Escalate {
            classify: classify(prompt).ok(),
            reason: "prompt needs full mind".into(),
        };
    }
    match classify(prompt) {
        Ok(c) if c.prefers_local() => match ask(prompt) {
            Ok(answer) if !looks_unhelpful(&answer) => HybridDecision::Local {
                classify: c,
                answer,
            },
            Ok(_) => HybridDecision::Escalate {
                classify: Some(c),
                reason: "perci answer unhelpful".into(),
            },
            Err(e) => HybridDecision::Escalate {
                classify: Some(c),
                reason: format!("perci ask failed: {e}"),
            },
        },
        Ok(c) => {
            let reason = format!("domain `{}` escalates", c.label);
            HybridDecision::Escalate {
                classify: Some(c),
                reason,
            }
        }
        Err(e) => HybridDecision::Escalate {
            classify: None,
            reason: format!("classify unavailable: {e}"),
        },
    }
}

fn looks_deep_prompt(prompt: &str) -> bool {
    let t = prompt.to_lowercase();
    let bytes = prompt.len();
    if bytes > 600 {
        return true;
    }
    // Multi-step / coding / repair signals
    const MARKERS: &[&str] = &[
        "cargo ",
        "rustc",
        "compile",
        "implement",
        "refactor",
        "patch",
        "diff",
        "forge",
        "stack trace",
        "error[",
        "fix failed",
        "write a",
        "fix a",
        "debug",
        "pull request",
        "commit",
        "module",
        "function",
        "async fn",
        "```",
    ];
    MARKERS.iter().any(|m| t.contains(m))
}

fn looks_unhelpful(answer: &str) -> bool {
    let a = answer.trim();
    if a.is_empty() {
        return true;
    }
    // Perci help dump or memory-misroute noise
    a.starts_with("Commands:")
        || a.contains("/help               show commands")
        || a == "No matching local memories found."
}

/// Domain hint injected into full-mind system prompts.
pub fn domain_hint(c: &ClassifyResult) -> String {
    format!(
        "PERCI ROUTE (tool, not authority): domain={} score={} overlap={}. Prefer evidence over this hint.",
        c.label, c.score, c.overlap
    )
}

pub fn status_lines() -> Vec<(String, String, String)> {
    match discover() {
        None => vec![(
            "perci".into(),
            "miss".into(),
            "build: cd perci && cargo build --release".into(),
        )],
        Some(inst) => {
            let state = if inst.weights_ready { "live" } else { "partial" };
            vec![("perci".into(), state.into(), inst.summary())]
        }
    }
}

pub fn export_training_staging() -> LumenResult<PathBuf> {
    let install = discover().ok_or_else(|| {
        LumenError::Other("Perci not found — cannot stage training export".into())
    })?;
    let learning = LearningStore::load()?;
    let approved: Vec<_> = learning.receipts.iter().filter(|r| r.approved).collect();

    let out_dir = install.home.join("training").join("from-lumen");
    fs::create_dir_all(&out_dir)?;
    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let out = out_dir.join(format!("lumen-approved-{stamp}.jsonl"));

    let mut body = String::new();
    body.push_str(&format!(
        "# Lumen → Perci training stage\n# exported_at={}\n# count={}\n# note=review/redact before rebuild\n",
        chrono::Utc::now().to_rfc3339(),
        approved.len()
    ));
    for r in &approved {
        let line = serde_json::json!({
            "id": r.id,
            "kind": r.kind,
            "prompt": r.prompt,
            "response": r.response,
            "feedback": r.feedback,
            "provider": r.provider,
            "model": r.model,
            "created": r.created,
            "source": "lumen.learning.receipt",
        });
        body.push_str(&format!("{line}\n"));
    }
    fs::write(&out, body)?;

    let readme = out_dir.join("README.md");
    if !readme.exists() {
        fs::write(
            &readme,
            r#"# Lumen → Perci training stage

Approved Lumen learning receipts land here as JSONL.

## Governance

1. Review and redact secrets.
2. Deduplicate and hold out evaluation samples.
3. Fold curated examples into Perci's curriculum builder only after review.
4. Rebuild weights from the in-tree Perci folder:

```powershell
cd perci
python .\scripts\build_weights.py --output .\models\perci-cognitive-v0.1.pwgt
python .\scripts\verify_weights.py
cargo build --release
```

Lumen never writes `.pwgt` bytes directly. Perci is a tool layer, not model finetuning of PHI/NEMO.
"#,
        )?;
    }
    Ok(out)
}

pub fn print_status() {
    match discover() {
        None => {
            println!(
                "{}",
                LumenTheme::warn_style()
                    .paint("Perci not found · expected LumenShell/perci or PERCI_HOME")
            );
            println!(
                "{}",
                LumenTheme::muted().paint("  build: cd perci; cargo build --release")
            );
        }
        Some(inst) => {
            println!(
                "{} {}",
                LumenTheme::heading().paint("Perci"),
                LumenTheme::muted()
                    .paint("local Bitwork tool · hybrid first-hop · not a full mind")
            );
            println!(
                "  home     {} {}",
                LumenTheme::body().paint(inst.home.display().to_string()),
                if inst.in_tree {
                    LumenTheme::success_style().paint("(in-tree)")
                } else {
                    LumenTheme::warn_style().paint("(external)")
                }
            );
            println!(
                "  binary   {}",
                LumenTheme::body().paint(inst.binary.display().to_string())
            );
            println!(
                "  weights  {} {}",
                if inst.weights_ready {
                    LumenTheme::success_style().paint("attached")
                } else {
                    LumenTheme::error_style().paint("missing")
                },
                LumenTheme::muted().paint(inst.weights.display().to_string())
            );
            if let Some(mib) = inst.size_mib {
                println!(
                    "  size     {}",
                    LumenTheme::body().paint(format!("{mib:.1} MiB · 403k prototypes"))
                );
            }
            println!(
                "  hybrid   {}",
                LumenTheme::aloe_style()
                    .paint("api hybrid · Perci classifies → full mind when needed")
            );
            println!(
                "  train    {}",
                LumenTheme::muted().paint("perci train  → stage Lumen receipts for rebuild")
            );
        }
    }
}

pub fn probe_ready() -> bool {
    discover()
        .map(|i| i.weights_ready && i.binary.is_file())
        .unwrap_or(false)
}
