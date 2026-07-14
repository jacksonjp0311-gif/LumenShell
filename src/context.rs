//! Context packs — compress workspace + session into agent-ready text.
//!
//! Goal: one `ctx snap` replaces dozens of exploratory commands (token savings).

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::LumenResult;
use crate::shell::ShellSession;
use crate::theme::{self, LumenTheme};

/// Build a dense context snapshot of the living system.
pub fn build_context_pack(session: &ShellSession) -> String {
    let mut out = String::new();
    out.push_str("# LumenShell Context Pack\n");
    out.push_str(&format!("version: {}\n", env!("CARGO_PKG_VERSION")));
    out.push_str(&format!("cwd: {}\n", session.cwd.display()));
    out.push_str(&format!(
        "active_agent: {}\n",
        session
            .agents
            .active
            .clone()
            .unwrap_or_else(|| "human".into())
    ));

    // Permissions (compact)
    out.push_str("\n## Permissions\n");
    for scope in crate::permissions::Scope::ALL {
        out.push_str(&format!(
            "- {}: {}\n",
            scope.as_str(),
            session.permissions.check(scope).as_str()
        ));
    }

    // Project detection
    out.push_str("\n## Project\n");
    out.push_str(&detect_project(&session.cwd));

    // Top-level listing (compressed)
    out.push_str("\n## Workspace (top)\n");
    out.push_str(&list_top(&session.cwd, 40));

    // Memory
    out.push_str("\n## Memory\n");
    out.push_str(&session.memory.compress(24));
    out.push('\n');

    // Agents
    out.push_str("\n## Agents\n");
    if session.agents.channels.is_empty() {
        out.push_str("(none)\n");
    } else {
        for ch in session.agents.list_sorted() {
            out.push_str(&format!(
                "- {} msgs={} intent={}\n",
                ch.name,
                ch.messages,
                ch.last_intent.clone().unwrap_or_else(|| "-".into())
            ));
        }
    }

    // Vars
    out.push_str("\n## Vars\n");
    if session.vars.is_empty() {
        out.push_str("(none)\n");
    } else {
        for (k, v) in &session.vars {
            out.push_str(&format!("${k}={}\n", truncate(v, 80)));
        }
    }

    // Pins
    out.push_str("\n## Pins\n");
    if session.pins.is_empty() {
        out.push_str("(none)\n");
    } else {
        for (name, path) in &session.pins {
            out.push_str(&format!("{name} -> {path}\n"));
        }
    }

    // Recipes
    out.push_str("\n## Recipes\n");
    let names = session.recipes.names();
    if names.is_empty() {
        out.push_str("(none)\n");
    } else {
        out.push_str(&names.join(", "));
        out.push('\n');
    }

    // Recent history (last 12)
    out.push_str("\n## Recent commands\n");
    let hist: Vec<_> = session.history.iter().rev().take(12).collect();
    for h in hist.into_iter().rev() {
        out.push_str(&format!("- {h}\n"));
    }

    out.push_str("\n## How to evolve\n");
    out.push_str(
        "Use recipes for multi-step work. remember facts. mesh for interconnect status.\n",
    );
    out.push_str("Prefer: ctx show | recipe run <name> | recall <q> | pulse\n");

    out
}

fn detect_project(cwd: &Path) -> String {
    let mut markers = Vec::new();
    let checks = [
        ("Cargo.toml", "rust/cargo"),
        ("package.json", "node"),
        ("pyproject.toml", "python"),
        ("requirements.txt", "python"),
        ("go.mod", "go"),
        (".git", "git"),
        ("README.md", "docs"),
        ("docker-compose.yml", "docker"),
        ("Dockerfile", "docker"),
    ];
    for (name, kind) in checks {
        if cwd.join(name).exists() {
            markers.push(format!("{kind} ({name})"));
        }
    }
    if markers.is_empty() {
        "type: unknown\n".into()
    } else {
        format!("type: {}\n", markers.join(", "))
    }
}

fn list_top(cwd: &Path, limit: usize) -> String {
    let mut lines = Vec::new();
    let rd = match fs::read_dir(cwd) {
        Ok(r) => r,
        Err(e) => return format!("(list error: {e})\n"),
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries.into_iter().take(limit) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && name != ".git" {
            continue;
        }
        let tag = if e.path().is_dir() { "/" } else { "" };
        lines.push(format!("  {name}{tag}"));
    }
    if lines.is_empty() {
        "(empty)\n".into()
    } else {
        lines.join("\n") + "\n"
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

/// Write context pack to a file (default: .lumen/context.md in cwd or data dir).
pub fn export_context(session: &ShellSession, path: Option<&str>) -> LumenResult<PathBuf> {
    let pack = build_context_pack(session);
    let dest = if let Some(p) = path {
        PathBuf::from(p)
    } else {
        let dir = session.cwd.join(".lumen");
        fs::create_dir_all(&dir)?;
        dir.join("context.md")
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&dest, pack)?;
    Ok(dest)
}

pub fn print_context(session: &ShellSession) {
    let pack = build_context_pack(session);
    // Show with a tight box header then raw markdown body
    theme::print_box(
        "Context pack",
        &[
            "Compressed living-system snapshot for humans + AIs.",
            "One pack replaces many exploratory commands (token saver).",
        ],
    );
    println!("{}", LumenTheme::body().paint(pack));
}
