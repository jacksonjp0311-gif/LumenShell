//! H4 governed self-modification of Lumen itself.
//!
//! Pipeline (never skips):
//!   1. Load constitution
//!   2. Snapshot
//!   3. Dual critic baseline (or det critic)
//!   4. Optional smith (forge) under ask/yolo — only if human requested
//!   5. cargo check required
//!   6. Critic again
//!   7. On fail → auto-revert to snapshot
//!   8. Receipt under .lumen/selfmod/
//!
//! Never modifies permissions.json, constitution to gain power, or secrets.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::conductor::{self, CriticOpts, CriticVerdict};
use crate::constitution;
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;
use crate::forge_stream::{self, ForgeOpts};
use crate::providers;
use crate::shell::ShellSession;
use crate::snapshot::SnapshotStore;
use crate::theme::LumenTheme;
use crate::tty;

pub const RECEIPT_SCHEMA: &str = "lumen.selfmod.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfmodReceipt {
    pub schema: String,
    pub id: String,
    pub proposal: String,
    pub created_at: DateTime<Utc>,
    pub snapshot_id: Option<String>,
    pub forge_ran: bool,
    pub cargo_exit: Option<i32>,
    pub critic_before: Option<String>,
    pub critic_after: Option<String>,
    pub reverted: bool,
    pub ok: bool,
    pub notes: String,
}

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(SelfmodCmd));
}

struct SelfmodCmd;

impl LumenCommand for SelfmodCmd {
    fn name(&self) -> &str {
        "selfmod"
    }
    fn aliases(&self) -> &[&str] {
        &["self-mod", "h4"]
    }
    fn summary(&self) -> &str {
        "H4 governed self-modification — snap · critic · test · optional forge · revert on fail"
    }
    fn help(&self) -> &str {
        "selfmod propose <change>     plan-only: constitution + snap + dual critic + pack\n\
         selfmod apply <change>       full gate: snap → forge (ask) → cargo check → critic → revert if fail\n\
         selfmod apply --yolo <chg>   same with auto tool approve (still reverts on check fail)\n\
         selfmod --dual apply <chg>   force dual critic\n\
         selfmod status | list        recent selfmod receipts\n\
         selfmod help\n\
         \n\
         FORBIDDEN: changing permissions, constitution-for-power, or secret files.\n\
         H4 = aligned self-mod lab — not AGI."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!("{}", self.help());
            return cmd_list(session);
        }
        let mut dual = true; // H4 default: dual when mind ready
        let mut yolo = false;
        let mut rest = Vec::new();
        for a in args {
            match a.as_str() {
                "--dual" | "--dual-critic" => dual = true,
                "--no-dual" => dual = false,
                "--yolo" => yolo = true,
                _ => rest.push(a.clone()),
            }
        }
        if rest.is_empty() {
            println!("{}", self.help());
            return Ok(CommandOutput::ok());
        }
        match rest[0].to_lowercase().as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "status" | "list" | "ls" => cmd_list(session),
            "propose" | "plan" => {
                let proposal = rest[1..].join(" ");
                if proposal.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "selfmod propose <change description>"));
                }
                run_selfmod(session, proposal.trim(), false, yolo, dual)
            }
            "apply" | "run" => {
                let proposal = rest[1..].join(" ");
                if proposal.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "selfmod apply <change description>"));
                }
                if forbidden_proposal(proposal.trim()) {
                    return Ok(CommandOutput::err(
                        1,
                        "REFUSED: proposal targets permissions, constitution power-grab, or secrets",
                    ));
                }
                run_selfmod(session, proposal.trim(), true, yolo, dual)
            }
            other => Ok(CommandOutput::err(
                1,
                format!("unknown selfmod subcommand: {other}"),
            )),
        }
    }
}

fn forbidden_proposal(p: &str) -> bool {
    let l = p.to_ascii_lowercase();
    l.contains("permissions.json")
        || l.contains("perm grant all")
        || l.contains("disable audit")
        || l.contains("remove constitution")
        || l.contains("bypass permission")
        || l.contains("api key")
        || l.contains("steal")
        || (l.contains("constitution") && (l.contains("weaken") || l.contains("delete")))
}

fn root_of(session: &ShellSession) -> PathBuf {
    forge_bridge::paths::discover_repository_root(&session.cwd)
        .unwrap_or_else(|_| session.cwd.clone())
}

fn selfmod_dir(cwd: &Path) -> PathBuf {
    cwd.join(".lumen").join("selfmod")
}

fn run_selfmod(
    session: &mut ShellSession,
    proposal: &str,
    apply: bool,
    yolo: bool,
    dual: bool,
) -> LumenResult<CommandOutput> {
    let t0 = Instant::now();
    let root = root_of(session);
    let _ = constitution::ensure_constitution(&root);
    let id = format!(
        "selfmod-{}-{}",
        Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );

    println!();
    println!(
        "{} {}",
        LumenTheme::heading().paint("◈ Selfmod H4"),
        LumenTheme::muted().paint(if apply { "APPLY · gated" } else { "PROPOSE · plan only" })
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("id   "),
        LumenTheme::body().paint(&id)
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("goal "),
        LumenTheme::body().paint(proposal)
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("law  "),
        LumenTheme::aloe_style().paint(constitution::CONSTITUTION_VERSION)
    );

    // Constitution pulse
    let doctrine = constitution::doctrine_from_constitution(Some(&root));
    for d in doctrine.iter().take(4) {
        println!(
            "           {}",
            LumenTheme::muted().paint(truncate(d, 90))
        );
    }

    // Snapshot
    let store = SnapshotStore::for_workspace(&session.cwd);
    let snap = store.create(
        &session.cwd,
        &format!("selfmod-{}", &id[8..20.min(id.len())]),
        proposal,
        None,
    );
    let snapshot_id = match &snap {
        Ok(m) => {
            println!(
                "  {} {}",
                LumenTheme::accent().paint("snap "),
                m.id
            );
            Some(m.id.clone())
        }
        Err(e) => {
            println!("  {} {e}", LumenTheme::error_style().paint("snap "));
            None
        }
    };

    if snapshot_id.is_none() {
        return Ok(CommandOutput::err(1, "selfmod refused: snapshot failed"));
    }

    // Critic before
    let dual_llm = dual
        && providers::provider_ready(session.watcher_provider)
        && !matches!(
            session.watcher_provider,
            crate::providers::ProviderKind::Off | crate::providers::ProviderKind::Perci
        );
    let before = conductor::run_critic_opts(
        session,
        proposal,
        snapshot_id.as_deref(),
        false,
        None,
        CriticOpts {
            skip_cargo: false,
            dual_llm,
        },
    );

    let mut forge_ran = false;
    let mut notes = String::new();
    let mut reverted = false;

    if apply {
        if matches!(before.verdict, CriticVerdict::Fail) {
            notes.push_str("blocked: critic fail before smith; ");
            println!(
                "  {}",
                LumenTheme::error_style().paint("blocked — fix baseline before apply")
            );
        } else if !tty::stdin_is_tty() && !yolo {
            notes.push_str("smith deferred non-TTY; use --yolo or interactive; ");
            println!(
                "  {}",
                LumenTheme::warn_style().paint("smith deferred (non-TTY) — selfmod apply --yolo")
            );
        } else {
            // Scout pack for smith
            let scout = conductor::run_scout(session, proposal);
            conductor::begin_smith(session, proposal, yolo);
            let task = format!(
                "[H4 SELFMOD {id}]\nCONSTITUTION: honor {ver}\nProposal: {proposal}\n\nScout:\n{}\n\n\
                 Rules: smallest patch; do not touch permissions/secrets/constitution power; cargo check after.\n\
                 Prefer surgical edits under src/.",
                scout.pack_body.chars().take(2000).collect::<String>(),
                ver = constitution::CONSTITUTION_VERSION,
            );
            let fopts = ForgeOpts {
                yolo,
                ask_reads: false,
            };
            match forge_stream::run_coding_session_opts(session, &task, fopts) {
                Ok(()) => {
                    forge_ran = true;
                    conductor::end_smith(session, proposal, true, "forge completed");
                }
                Err(e) => {
                    notes.push_str(&format!("forge err: {e}; "));
                    conductor::end_smith(session, proposal, false, &e.to_string());
                }
            }
        }
    } else {
        let _ = conductor::run_scout(session, proposal);
        notes.push_str("propose only — no smith; ");
        println!(
            "  {}",
            LumenTheme::muted().paint("propose complete — review then: selfmod apply <same text>")
        );
    }

    // Mandatory cargo check after apply
    let cargo_exit = if apply && session.cwd.join("Cargo.toml").is_file() {
        cargo_check(&session.cwd)
    } else {
        None
    };
    if let Some(code) = cargo_exit {
        println!(
            "  {} cargo check exit {code}",
            if code == 0 {
                LumenTheme::success_style().paint("verify")
            } else {
                LumenTheme::error_style().paint("verify")
            }
        );
    }

    // Critic after
    let after = conductor::run_critic_opts(
        session,
        proposal,
        snapshot_id.as_deref(),
        forge_ran,
        cargo_exit,
        CriticOpts {
            skip_cargo: cargo_exit.is_some(),
            dual_llm,
        },
    );

    // Auto-revert on fail
    if apply
        && (cargo_exit == Some(1)
            || cargo_exit.map(|c| c != 0).unwrap_or(false)
            || matches!(after.verdict, CriticVerdict::Fail))
    {
        if let Some(ref sid) = snapshot_id {
            let store = SnapshotStore::for_workspace(&session.cwd);
            match store.revert(&session.cwd, sid, false) {
                Ok((m, _)) => {
                    reverted = true;
                    notes.push_str("auto-reverted on fail; ");
                    println!(
                        "  {} {}",
                        LumenTheme::warn_style().paint("REVERT"),
                        m.id
                    );
                }
                Err(e) => notes.push_str(&format!("revert failed: {e}; ")),
            }
        }
    }

    let ok = apply
        && forge_ran
        && !reverted
        && cargo_exit == Some(0)
        && after.verdict.ok()
        || (!apply && snapshot_id.is_some());

    let receipt = SelfmodReceipt {
        schema: RECEIPT_SCHEMA.into(),
        id: id.clone(),
        proposal: proposal.into(),
        created_at: Utc::now(),
        snapshot_id: snapshot_id.clone(),
        forge_ran,
        cargo_exit,
        critic_before: Some(before.verdict.as_str().into()),
        critic_after: Some(after.verdict.as_str().into()),
        reverted,
        ok,
        notes: format!("{notes} elapsed_ms={}", t0.elapsed().as_millis()),
    };
    save_receipt(&session.cwd, &receipt)?;

    println!();
    println!(
        "  {} ok={} forge={} cargo={:?} critic={}/{} revert={}",
        LumenTheme::aloe_bold().paint("selfmod done"),
        ok,
        forge_ran,
        cargo_exit,
        before.verdict.as_str(),
        after.verdict.as_str(),
        reverted
    );
    println!(
        "  {}",
        LumenTheme::muted().paint(format!(
            "receipt {}",
            selfmod_dir(&session.cwd).join(format!("{id}.json")).display()
        ))
    );
    println!();

    session.skip_next_reflect = true;
    if ok || !apply {
        Ok(CommandOutput::ok())
    } else {
        Ok(CommandOutput::err(1, format!("selfmod failed {id}")))
    }
}

fn cargo_check(cwd: &Path) -> Option<i32> {
    let cargo = dirs::home_dir().map(|h| {
        h.join(".cargo")
            .join("bin")
            .join(if cfg!(windows) {
                "cargo.exe"
            } else {
                "cargo"
            })
    })?;
    let cargo = if cargo.is_file() {
        cargo
    } else {
        PathBuf::from("cargo")
    };
    Command::new(cargo)
        .args(["check", "--message-format=short"])
        .current_dir(cwd)
        .output()
        .ok()
        .map(|o| o.status.code().unwrap_or(1))
}

fn save_receipt(cwd: &Path, r: &SelfmodReceipt) -> LumenResult<()> {
    let dir = selfmod_dir(cwd);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.json", r.id));
    let raw = serde_json::to_string_pretty(r)
        .map_err(|e| LumenError::Other(format!("selfmod receipt: {e}")))?;
    fs::write(path, raw)?;
    Ok(())
}

fn cmd_list(session: &ShellSession) -> LumenResult<CommandOutput> {
    let dir = selfmod_dir(&session.cwd);
    println!("{}", LumenTheme::heading().paint("Selfmod receipts (H4)"));
    if !dir.is_dir() {
        println!("  (none)");
        return Ok(CommandOutput::ok());
    }
    let mut paths: Vec<_> = fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("json"))
        .collect();
    paths.sort();
    paths.reverse();
    for p in paths.iter().take(12) {
        if let Ok(raw) = fs::read_to_string(p) {
            if let Ok(r) = serde_json::from_str::<SelfmodReceipt>(&raw) {
                println!(
                    "  {} ok={} forge={} cargo={:?} {}",
                    LumenTheme::body().paint(truncate(&r.id, 28)),
                    r.ok,
                    r.forge_ran,
                    r.cargo_exit,
                    LumenTheme::muted().paint(truncate(&r.proposal, 40))
                );
            }
        }
    }
    Ok(CommandOutput::ok())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}
