//! Cybernetic mind output — compressed, dual-readable envelopes.
//!
//! Humans see luminous structure. AIs parse the LUMEN_MIND block without
//! re-tokenizing decorative noise. Every significant result can be compiled
//! into this format for cheap iteration.

use crate::shell::ShellSession;
use crate::theme::LumenTheme;
use crate::value::Value;

/// Global-ish preference: emit mind trailer after structured renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MindMode {
    /// Human luminous view only.
    Human,
    /// Human view + trailing LUMEN_MIND block (default for power).
    Dual,
    /// Mind block only (agent/token optimized).
    MindOnly,
}

impl MindMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "human" | "h" | "pretty" => Some(MindMode::Human),
            "dual" | "d" | "both" | "on" => Some(MindMode::Dual),
            "mind" | "m" | "ai" | "compact" | "only" => Some(MindMode::MindOnly),
            "off" => Some(MindMode::Human),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            MindMode::Human => "human",
            MindMode::Dual => "dual",
            MindMode::MindOnly => "mind",
        }
    }
}

/// Compile a Value into a dense cybernetic mind document.
pub fn compile_value(kind: &str, exit: i32, value: &Value) -> String {
    let mut out = String::new();
    out.push_str("```lumen-mind\n");
    out.push_str("LUMEN_MIND v1\n");
    out.push_str(&format!("kind: {kind}\n"));
    out.push_str(&format!("exit: {exit}\n"));
    out.push_str(&format!("type: {}\n", value_type_name(value)));
    out.push_str(&format!("n: {}\n", value.len()));
    out.push_str("---\n");
    out.push_str(&compact_body(value, 0, 48));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("---\n");
    out.push_str(&format!("summary: {}\n", summary_line(value)));
    out.push_str("```\n");
    out
}

/// Compile session pulse into mind form (no Value required).
pub fn compile_session_pulse(session: &ShellSession, exit: i32) -> String {
    let mut out = String::new();
    out.push_str("```lumen-mind\n");
    out.push_str("LUMEN_MIND v1\n");
    out.push_str("kind: session\n");
    out.push_str(&format!("exit: {exit}\n"));
    out.push_str(&format!("cwd: {}\n", session.short_cwd()));
    out.push_str(&format!(
        "agent: {}\n",
        session
            .agents
            .active
            .clone()
            .unwrap_or_else(|| "human".into())
    ));
    out.push_str("---\n");
    for scope in crate::permissions::Scope::ALL {
        out.push_str(&format!(
            "perm.{}={}\n",
            scope.as_str(),
            session.permissions.check(scope).as_str()
        ));
    }
    out.push_str(&format!("agents={}\n", session.agents.channels.len()));
    out.push_str(&format!("jobs={}\n", session.jobs.len()));
    out.push_str(&format!("memory={}\n", session.memory.entries.len()));
    out.push_str(&format!("recipes={}\n", session.recipes.recipes.len()));
    out.push_str(&format!("pins={}\n", session.pins.len()));
    if let Some(ref v) = session.last_value {
        out.push_str(&format!(
            "last_type={} last_n={}\n",
            value_type_name(v),
            v.len()
        ));
    }
    out.push_str("---\n");
    out.push_str("summary: living mesh status for human+AI\n");
    out.push_str("```\n");
    out
}

fn value_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::String(_) => "string",
        Value::List(_) => "list",
        Value::Record(_) => "record",
        Value::Table { .. } => "table",
    }
}

fn summary_line(v: &Value) -> String {
    match v {
        Value::Table { columns, rows } => {
            format!("table {} cols x {} rows", columns.len(), rows.len())
        }
        Value::Record(r) => format!("record {} keys", r.len()),
        Value::List(l) => format!("list {} items", l.len()),
        Value::String(s) => {
            let lines = s.lines().count();
            format!("string {} lines {} bytes", lines, s.len())
        }
        other => other.as_display().unwrap_or_else(|_| "?".into()),
    }
}

fn compact_body(v: &Value, depth: usize, max_lines: usize) -> String {
    if depth > 4 {
        return "…\n".into();
    }
    let mut lines = Vec::new();
    match v {
        Value::Null => lines.push("null".into()),
        Value::Bool(b) => lines.push(b.to_string()),
        Value::Int(i) => lines.push(i.to_string()),
        Value::Float(f) => lines.push(f.to_string()),
        Value::String(s) => {
            for (i, line) in s.lines().take(max_lines).enumerate() {
                lines.push(format!("L{i}|{}", truncate(line, 120)));
            }
            let total = s.lines().count();
            if total > max_lines {
                lines.push(format!("… +{} lines", total - max_lines));
            }
        }
        Value::List(items) => {
            for (i, item) in items.iter().take(max_lines).enumerate() {
                lines.push(format!("[{i}] {}", flatten_one(item)));
            }
            if items.len() > max_lines {
                lines.push(format!("… +{} items", items.len() - max_lines));
            }
        }
        Value::Record(r) => {
            for (k, val) in r.iter().take(max_lines) {
                lines.push(format!("{k}={}", flatten_one(val)));
            }
            if r.len() > max_lines {
                lines.push(format!("… +{} keys", r.len() - max_lines));
            }
        }
        Value::Table { columns, rows } => {
            lines.push(format!("cols:{}", columns.join(",")));
            for (ri, row) in rows.iter().take(max_lines.saturating_sub(1)).enumerate() {
                let cells: Vec<String> = columns
                    .iter()
                    .enumerate()
                    .map(|(ci, c)| {
                        let cell = row.get(ci).map(flatten_one).unwrap_or_default();
                        format!("{c}={}", truncate(&cell, 40))
                    })
                    .collect();
                lines.push(format!("r{ri}|{}", cells.join(";")));
            }
            if rows.len() + 1 > max_lines {
                lines.push(format!(
                    "… +{} rows",
                    rows.len().saturating_sub(max_lines.saturating_sub(1))
                ));
            }
        }
    }
    lines.join("\n") + "\n"
}

fn flatten_one(v: &Value) -> String {
    match v {
        Value::String(s) => truncate(s, 80).replace('\n', "⏎"),
        other => other.as_display().unwrap_or_else(|_| "?".into()),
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

/// Render value for human and/or mind based on mode.
pub fn render_cybernetic(session: &ShellSession, kind: &str, value: &Value) {
    match session.mind_mode {
        MindMode::Human => {
            value.render();
        }
        MindMode::Dual => {
            value.render();
            print_mind_divider();
            print!("{}", compile_value(kind, session.last_exit, value));
        }
        MindMode::MindOnly => {
            print!("{}", compile_value(kind, session.last_exit, value));
        }
    }
}

fn print_mind_divider() {
    println!(
        "{}",
        LumenTheme::muted().paint("─ mind ─ compressed for AI entry ─")
    );
}

/// Emit a small mind status line agents can grep.
pub fn emit_status_line(exit: i32, kind: &str, detail: &str) {
    println!(
        "{} exit={} kind={} {}",
        LumenTheme::muted().paint("◈"),
        exit,
        kind,
        LumenTheme::body().paint(truncate(detail, 80))
    );
}
