//! M4 Daily Driver — make Lumen the default evolution surface.
//!
//! `drive` / `daily` gives a one-screen morning board:
//! pulse · keys · preferred mind · next action · last flow metrics.
//!
//! `flow eval` (in flow.rs) measures conductor health.
//! This module is the human-facing daily loop.

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::flow;
use crate::keystore::{self, KeySlot};
use crate::perci_bridge;
use crate::providers::{self, ProviderKind};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DailyState {
    schema: String,
    last_drive_at: Option<DateTime<Utc>>,
    preferred_preset: String,
    tips_shown: u32,
}

impl Default for DailyState {
    fn default() -> Self {
        Self {
            schema: "lumen.daily.v1".into(),
            last_drive_at: None,
            preferred_preset: "auto".into(),
            tips_shown: 0,
        }
    }
}

fn state_path() -> LumenResult<PathBuf> {
    Ok(crate::config::Config::data_dir()?.join("daily.json"))
}

fn load_state() -> DailyState {
    let Ok(path) = state_path() else {
        return DailyState::default();
    };
    if !path.is_file() {
        return DailyState::default();
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default()
}

fn save_state(st: &DailyState) -> LumenResult<()> {
    let path = state_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_string_pretty(st)
        .map_err(|e| LumenError::Other(format!("daily state: {e}")))?;
    fs::write(path, raw)?;
    Ok(())
}

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(DriveCmd));
}

struct DriveCmd;

impl LumenCommand for DriveCmd {
    fn name(&self) -> &str {
        "drive"
    }
    fn aliases(&self) -> &[&str] {
        &["daily", "morning", "board"]
    }
    fn summary(&self) -> &str {
        "M4 daily driver board — ready path for evolving with Lumen"
    }
    fn help(&self) -> &str {
        "drive                 morning board (pulse · keys · mind · next)\n\
         drive prefer <preset> set preferred mind (auto|hybrid-nemo|hybrid-grok|hybrid-phi|nemo|grok|phi)\n\
         drive go [goal…]      apply preferred mind + run flow conductor\n\
         drive tip             one next action\n\
         drive help\n\
         \n\
         M4 = Lumen as daily evolution surface (not an external agent)."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            print_board(session)?;
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "prefer" | "preset" => {
                let p = args
                    .get(1)
                    .map(|s| s.as_str())
                    .unwrap_or("auto");
                set_prefer(p)?;
                println!(
                    "{} {}",
                    LumenTheme::success_style().paint("preferred mind ="),
                    LumenTheme::aloe_bold().paint(p)
                );
                Ok(CommandOutput::ok())
            }
            "go" | "run" | "evolve" => {
                let goal = if args.len() > 1 {
                    args[1..].join(" ")
                } else {
                    "evolve LumenShell safely with M4 daily driver".into()
                };
                cmd_go(session, goal.trim())
            }
            "tip" | "next" => {
                println!("{}", LumenTheme::heading().paint("Next"));
                println!("  {}", next_tip(session));
                Ok(CommandOutput::ok())
            }
            other => Ok(CommandOutput::err(
                1,
                format!("unknown drive subcommand: {other} — drive | prefer | go | tip"),
            )),
        }
    }
}

/// Best ready full-mind preset for smith work.
pub fn recommend_preset() -> &'static str {
    if providers::has_openrouter_key() && perci_bridge::probe_ready() {
        "hybrid-nemo"
    } else if providers::has_xai_key() && perci_bridge::probe_ready() {
        "hybrid-grok"
    } else if providers::provider_ready(ProviderKind::Ollama) && perci_bridge::probe_ready() {
        "hybrid-phi"
    } else if providers::has_openrouter_key() {
        "nemo"
    } else if providers::has_xai_key() {
        "grok"
    } else if providers::provider_ready(ProviderKind::Ollama) {
        "phi"
    } else if perci_bridge::probe_ready() {
        "perci"
    } else {
        "phi"
    }
}

fn resolve_preferred(st: &DailyState) -> String {
    if st.preferred_preset == "auto" || st.preferred_preset.is_empty() {
        recommend_preset().into()
    } else {
        st.preferred_preset.clone()
    }
}

fn set_prefer(p: &str) -> LumenResult<()> {
    let p = p.to_lowercase();
    let ok = matches!(
        p.as_str(),
        "auto"
            | "hybrid-nemo"
            | "hybrid-grok"
            | "hybrid-phi"
            | "nemo"
            | "grok"
            | "phi"
            | "perci"
            | "hybrid"
    ) || providers::find_preset(&p).is_some();
    if !ok {
        return Err(LumenError::InvalidArgs(
            "drive prefer auto|hybrid-nemo|hybrid-grok|hybrid-phi|nemo|grok|phi".into(),
        ));
    }
    let mut st = load_state();
    st.preferred_preset = p;
    save_state(&st)
}

fn print_board(session: &mut ShellSession) -> LumenResult<()> {
    let mut st = load_state();
    st.last_drive_at = Some(Utc::now());
    st.tips_shown = st.tips_shown.saturating_add(1);
    let preferred = resolve_preferred(&st);
    save_state(&st)?;

    let local = Local::now().format("%Y-%m-%d %H:%M");
    println!();
    println!(
        "{}  {}",
        LumenTheme::heading().paint("◈ Lumen Drive · M4"),
        LumenTheme::muted().paint(format!("{local} · daily evolution surface"))
    );
    println!();

    // Mind path
    let mind = session.mind_name();
    let hybrid = session.config.perci_hybrid;
    let ready = providers::provider_ready(session.watcher_provider);
    println!(
        "  {}  voice {} · {} · hybrid={} · {}",
        LumenTheme::accent().paint("mind   "),
        LumenTheme::aloe_bold().paint(mind),
        session.watcher_provider.as_str(),
        if hybrid { "on" } else { "off" },
        if ready {
            LumenTheme::success_style().paint("ready")
        } else {
            LumenTheme::warn_style().paint("setup")
        }
    );
    println!(
        "  {}  {}  (auto → {})",
        LumenTheme::accent().paint("prefer "),
        LumenTheme::body().paint(&st.preferred_preset),
        LumenTheme::aloe_style().paint(&preferred)
    );

    // Keys
    let (n_st, _) = keystore::status_for(KeySlot::OpenRouter);
    let (g_st, _) = keystore::status_for(KeySlot::Xai);
    println!(
        "  {}  NEMO {} · GROK {} · Perci {}",
        LumenTheme::accent().paint("keys   "),
        key_paint(n_st),
        key_paint(g_st),
        if perci_bridge::probe_ready() {
            LumenTheme::success_style().paint("ready")
        } else {
            LumenTheme::warn_style().paint("build")
        }
    );

    // Flow metrics
    let (f_sub, f_state, f_detail) = flow::pulse_line(&session.cwd);
    println!(
        "  {}  {} · {}",
        LumenTheme::accent().paint(format!("{f_sub:<7}")),
        f_state,
        LumenTheme::muted().paint(f_detail)
    );

    // Perms compact
    let scopes: Vec<_> = crate::permissions::Scope::ALL
        .iter()
        .filter(|s| session.permissions.store.is_allowed(**s))
        .map(|s| s.as_str())
        .collect();
    println!(
        "  {}  {}",
        LumenTheme::accent().paint("perms  "),
        LumenTheme::muted().paint(scopes.join(","))
    );

    println!();
    println!(
        "  {}  {}",
        LumenTheme::success_style().paint("next   "),
        LumenTheme::body().paint(next_tip(session))
    );
    println!(
        "  {}",
        LumenTheme::muted().paint(format!(
            "go:  drive go <goal>   ·   flow --mind {preferred} <goal>   ·   flow eval"
        ))
    );
    println!();
    Ok(())
}

fn key_paint(st: &str) -> impl std::fmt::Display + '_ {
    if st == "ready" {
        format!("{}", LumenTheme::success_style().paint("ready"))
    } else {
        format!("{}", LumenTheme::warn_style().paint("setup"))
    }
}

fn next_tip(session: &ShellSession) -> String {
    if !providers::has_openrouter_key() && !providers::has_xai_key() {
        return "api key openrouter save  (or api key xai save) — unlock cloud smith"
            .into();
    }
    if !perci_bridge::probe_ready() {
        return "cd perci; cargo build --release  — hybrid hop offline".into();
    }
    let (st, _, _) = flow::pulse_line(&session.cwd);
    let _ = st;
    // Prefer evolve if no verified missions yet
    let metrics_hint = session.cwd.join(".lumen").join("flow").join("metrics.json");
    if !metrics_hint.is_file() {
        return "flow eval  — measure conductor health, then drive go <goal>".into();
    }
    if !providers::provider_ready(session.watcher_provider) {
        return format!(
            "drive prefer {}  then  drive go <goal>",
            recommend_preset()
        );
    }
    "drive go <small goal>  — M3 conductor is the daily evolution path".into()
}

fn cmd_go(session: &mut ShellSession, goal: &str) -> LumenResult<CommandOutput> {
    let st = load_state();
    let preset = resolve_preferred(&st);
    println!(
        "{} {} · goal {}",
        LumenTheme::success_style().paint("drive go"),
        LumenTheme::aloe_bold().paint(&preset),
        LumenTheme::body().paint(goal)
    );
    // Re-enter flow with preferred mind
    let line = format!("flow --mind {preset} --skip-forge {goal}");
    // For drive go without interactive forge by default use skip if non-tty
    let line = if crate::tty::stdin_is_tty() {
        format!("flow --mind {preset} {goal}")
    } else {
        line
    };
    // Parse and run via registry would recurse; call flow internals through process_line
    let registry = crate::commands::CommandRegistry::default();
    crate::repl::process_line(&line, session, &registry)?;
    Ok(CommandOutput::ok())
}

/// Short tip after REPL banner (once per calendar day).
pub fn maybe_boot_tip(session: &ShellSession) {
    if !crate::tty::stdin_is_tty() {
        return;
    }
    let mut st = load_state();
    let today = Local::now().date_naive();
    let already = st
        .last_drive_at
        .map(|t| t.with_timezone(&Local).date_naive() == today)
        .unwrap_or(false);
    if already && st.tips_shown > 0 {
        // Still show a one-liner
        eprintln!(
            "  {}  {} · {}",
            LumenTheme::muted().paint("drive"),
            LumenTheme::aloe_style().paint(resolve_preferred(&st)),
            LumenTheme::muted().paint("board: drive  ·  evolve: drive go <goal>")
        );
        return;
    }
    st.last_drive_at = Some(Utc::now());
    st.tips_shown = st.tips_shown.saturating_add(1);
    let _ = save_state(&st);
    let tip = next_tip(session);
    eprintln!(
        "  {}  {}",
        LumenTheme::heading().paint("M4"),
        LumenTheme::muted().paint(tip)
    );
}
