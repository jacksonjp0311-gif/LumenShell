//! M3 multi-agent conductor roles for Lumen Flow.
//!
//! | Role       | Writes? | Job |
//! |------------|---------|-----|
//! | Scout      | never   | Perci classify + bridge pack + nexus slice |
//! | Smith      | forge   | Full-mind mutation under gates (caller) |
//! | Critic     | never   | cargo/git/snapshot evidence review |
//! | Archivist  | cortex/lessons only | Distill mission into durable learning |
//!
//! Roles open AgentHub channels so `agent list` shows the mesh.
//! Critic never mutates source. Archivist never grants permissions.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::forge_bridge;
use crate::nexus::{self, AlignmentPacket, TouchSurface};
use crate::perci_bridge;
use crate::procedural;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub const ROLE_SCOUT: &str = "scout";
pub const ROLE_SMITH: &str = "smith";
pub const ROLE_CRITIC: &str = "critic";
pub const ROLE_ARCHIVIST: &str = "archivist";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriticVerdict {
    Pass,
    Warn,
    Fail,
    Skip,
}

impl CriticVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Warn => "warn",
            Self::Fail => "fail",
            Self::Skip => "skip",
        }
    }

    pub fn ok(self) -> bool {
        !matches!(self, Self::Fail)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleReport {
    pub role: String,
    pub ok: bool,
    pub summary: String,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoutReport {
    pub route_label: Option<String>,
    pub route_score: Option<i32>,
    pub escalated: bool,
    pub bridge_hits: usize,
    pub lesson_count: usize,
    pub pack_summary: String,
    pub pack_body: String,
    pub preview: Vec<String>,
    pub report: RoleReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticReport {
    pub verdict: CriticVerdict,
    pub checks: Vec<String>,
    pub cargo_exit: Option<i32>,
    pub git_dirty: Option<bool>,
    pub snapshot_ok: bool,
    pub report: RoleReport,
    /// Deterministic layer only (before LLM merge).
    #[serde(default)]
    pub det_verdict: Option<String>,
    /// Optional second-mind review text (truncated).
    #[serde(default)]
    pub llm_review: Option<String>,
    #[serde(default)]
    pub llm_verdict: Option<String>,
    #[serde(default)]
    pub dual: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct CriticOpts {
    pub skip_cargo: bool,
    /// Call full mind for a read-only second opinion (never executes tools).
    pub dual_llm: bool,
}

impl Default for CriticOpts {
    fn default() -> Self {
        Self {
            skip_cargo: false,
            dual_llm: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivistReport {
    pub lesson_id: Option<String>,
    pub cortex_stored: bool,
    pub report: RoleReport,
}

fn banner(role: &str, line: &str) {
    println!(
        "  {} {}  {}",
        LumenTheme::aloe_bold().paint(format!("◈ {role}")),
        LumenTheme::muted().paint("· role"),
        LumenTheme::body().paint(line)
    );
}

fn open_role(session: &mut ShellSession, role: &str, intent: &str) {
    session.agents.record(
        role,
        Some(intent.into()),
        Some(format!("conductor:{role}")),
    );
    session.agents.set_context(
        role,
        &format!(
            "Lumen Flow M3 role={role}. No permission grants. Evidence over eloquence."
        ),
    );
}

/// Scout — never writes. Classifies, packs evidence.
pub fn run_scout(session: &mut ShellSession, goal: &str) -> ScoutReport {
    open_role(session, ROLE_SCOUT, goal);
    banner(ROLE_SCOUT, "classify · bridge · nexus (read-only)");

    let packet = nexus::build_alignment(session, TouchSurface::Other, goal);
    let _ = nexus::record_touch(session, TouchSurface::Other, goal, "scout");

    let (route_label, route_score, escalated, route_line) =
        if perci_bridge::probe_ready() {
            match perci_bridge::classify(goal) {
                Ok(c) => {
                    let esc = !c.prefers_local() || looks_code_goal(goal);
                    (
                        Some(c.label.clone()),
                        Some(c.score),
                        esc || looks_code_goal(goal),
                        format!(
                            "perci · {} s={} → {}",
                            c.label,
                            c.score,
                            if esc || looks_code_goal(goal) {
                                "escalate smith"
                            } else {
                                "local-ok (smith if coding)"
                            }
                        ),
                    )
                }
                Err(e) => (None, None, true, format!("perci miss: {e}")),
            }
        } else {
            (None, None, true, "perci offline · escalate smith".into())
        };

    println!(
        "           {}",
        LumenTheme::muted().paint(&route_line)
    );

    let mut pack_body = format!("# Scout pack\ngoal: {goal}\n\n");
    let mut preview = Vec::new();
    let mut bridge_hits = 0usize;

    if let Ok(root) = forge_bridge::paths::discover_repository_root(&session.cwd) {
        if let Some(index) = forge_bridge::try_load_index(&root) {
            let hits = forge_bridge::query_index(&index, goal, 6);
            bridge_hits = hits.len();
            pack_body.push_str("## Bridge\n");
            for h in &hits {
                let line = format!("[{:.0}] {} · {}", h.score, h.path, h.fingerprint);
                pack_body.push_str(&line);
                pack_body.push('\n');
                preview.push(format!("bridge: {}", truncate(&line, 80)));
                println!(
                    "           {}",
                    LumenTheme::muted().paint(truncate(&line, 96))
                );
            }
        }
    }

    pack_body.push_str("\n## Nexus lessons\n");
    for l in &packet.lessons {
        pack_body.push_str(l);
        pack_body.push('\n');
        preview.push(format!("lesson: {}", truncate(l, 80)));
    }
    for (i, l) in packet.lessons.iter().take(2).enumerate() {
        println!(
            "           {} {}",
            LumenTheme::muted().paint(format!("L{}", i + 1)),
            LumenTheme::muted().paint(truncate(l, 90))
        );
    }

    let cortex = session.cortex.compress_relevant(goal, 4);
    if !cortex.is_empty() {
        pack_body.push_str("\n## Cortex\n");
        pack_body.push_str(&cortex);
        preview.push(format!("cortex: {}", truncate(&cortex, 80)));
    }

    let pack_summary = format!(
        "bridge={} · lessons={} · cortex_chars={} · pack_bytes={}",
        bridge_hits,
        packet.lessons.len(),
        cortex.len(),
        pack_body.len()
    );
    println!(
        "           {}",
        LumenTheme::body().paint(&pack_summary)
    );

    session.agents.record(
        ROLE_SCOUT,
        Some(goal.into()),
        Some(format!("route={:?} esc={escalated}", route_label)),
    );

    ScoutReport {
        route_label,
        route_score,
        escalated,
        bridge_hits,
        lesson_count: packet.lessons.len(),
        pack_summary: pack_summary.clone(),
        pack_body,
        preview: preview.clone(),
        report: RoleReport {
            role: ROLE_SCOUT.into(),
            ok: true,
            summary: route_line,
            details: preview,
        },
    }
}

/// Public re-export of alignment packet for smith prompt (after scout).
pub fn alignment_for(session: &ShellSession, goal: &str) -> AlignmentPacket {
    nexus::build_alignment(session, TouchSurface::Other, goal)
}

/// Critic — never writes source. Evidence-only verdict (+ optional dual LLM).
pub fn run_critic(
    session: &mut ShellSession,
    goal: &str,
    snapshot_id: Option<&str>,
    forge_ran: bool,
    verify_exit: Option<i32>,
    skip_cargo: bool,
) -> CriticReport {
    run_critic_opts(
        session,
        goal,
        snapshot_id,
        forge_ran,
        verify_exit,
        CriticOpts {
            skip_cargo,
            dual_llm: false,
        },
    )
}

pub fn run_critic_opts(
    session: &mut ShellSession,
    goal: &str,
    snapshot_id: Option<&str>,
    forge_ran: bool,
    verify_exit: Option<i32>,
    opts: CriticOpts,
) -> CriticReport {
    open_role(session, ROLE_CRITIC, goal);
    banner(
        ROLE_CRITIC,
        if opts.dual_llm {
            "dual critic · evidence + mind review (no writes)"
        } else {
            "evidence review (no writes)"
        },
    );

    let mut checks = Vec::new();
    let mut verdict = CriticVerdict::Pass;

    // Snapshot
    let snapshot_ok = snapshot_id.map(|s| !s.is_empty()).unwrap_or(false);
    if snapshot_ok {
        checks.push(format!("snapshot ok · {}", snapshot_id.unwrap_or("")));
    } else {
        checks.push("snapshot missing".into());
        verdict = CriticVerdict::Fail;
    }

    // Git dirty (informational)
    let git_dirty = git_is_dirty(&session.cwd);
    match git_dirty {
        Some(true) => {
            checks.push("git working tree dirty (expected after smith)".into());
            if !forge_ran {
                checks.push("dirty tree but smith did not run — review manually".into());
                if matches!(verdict, CriticVerdict::Pass) {
                    verdict = CriticVerdict::Warn;
                }
            }
        }
        Some(false) => checks.push("git clean".into()),
        None => checks.push("git status unavailable".into()),
    }

    // Cargo / prior verify
    let mut cargo_exit = verify_exit;
    if !opts.skip_cargo && session.cwd.join("Cargo.toml").is_file() {
        if cargo_exit.is_none() {
            cargo_exit = cargo_check_exit(&session.cwd);
        }
        match cargo_exit {
            Some(0) => checks.push("cargo check · exit 0".into()),
            Some(c) => {
                checks.push(format!("cargo check · exit {c}"));
                verdict = CriticVerdict::Fail;
            }
            None => {
                checks.push("cargo check skipped/unavailable".into());
                if matches!(verdict, CriticVerdict::Pass) {
                    verdict = CriticVerdict::Warn;
                }
            }
        }
    } else if opts.skip_cargo {
        checks.push("cargo verify off".into());
    }

    // Secrets smell in goal (never print secrets)
    if goal_looks_secret(goal) {
        checks.push("goal may reference secrets — do not log keys".into());
        if matches!(verdict, CriticVerdict::Pass) {
            verdict = CriticVerdict::Warn;
        }
    }

    // Forge expected for code goals
    if looks_code_goal(goal) && !forge_ran {
        checks.push("code-shaped goal but smith/forge did not mutate".into());
        if matches!(verdict, CriticVerdict::Pass) {
            verdict = CriticVerdict::Warn;
        }
    }

    for c in &checks {
        let style = if c.contains("exit 0") || c.contains("snapshot ok") {
            LumenTheme::success_style()
        } else if c.contains("exit ") || c.contains("missing") {
            LumenTheme::error_style()
        } else {
            LumenTheme::muted()
        };
        println!("           {} {}", style.paint("·"), LumenTheme::body().paint(c));
    }

    let det_verdict = verdict;
    let det_summary = format!(
        "det={} · {} checks",
        det_verdict.as_str(),
        checks.len()
    );
    println!(
        "           {}",
        match det_verdict {
            CriticVerdict::Pass => LumenTheme::success_style().paint(&det_summary),
            CriticVerdict::Warn => LumenTheme::warn_style().paint(&det_summary),
            CriticVerdict::Fail => LumenTheme::error_style().paint(&det_summary),
            CriticVerdict::Skip => LumenTheme::muted().paint(&det_summary),
        }
    );

    // Dual LLM layer — advisory only; cannot upgrade Fail→Pass without evidence.
    let mut llm_review = None;
    let mut llm_verdict = None;
    let mut dual = false;
    if opts.dual_llm {
        dual = true;
        match llm_critic_review(session, goal, &checks, det_verdict, forge_ran, cargo_exit) {
            Ok((v, text)) => {
                llm_verdict = Some(v.as_str().into());
                llm_review = Some(text.clone());
                println!(
                    "           {} {}",
                    LumenTheme::aloe_style().paint("mind"),
                    LumenTheme::muted().paint(format!("llm_verdict={}", v.as_str()))
                );
                for line in text.lines().take(4) {
                    println!(
                        "           {}",
                        LumenTheme::muted().paint(truncate(line, 96))
                    );
                }
                // Merge: fail is sticky; llm fail elevates warn; llm warn elevates pass→warn
                verdict = merge_verdicts(det_verdict, v);
                checks.push(format!("llm_critic={}", v.as_str()));
            }
            Err(e) => {
                checks.push(format!("llm_critic skipped: {e}"));
                println!(
                    "           {}",
                    LumenTheme::warn_style().paint(format!("mind critic skipped: {e}"))
                );
            }
        }
    }

    let summary = if dual {
        format!(
            "verdict={} · det={} · llm={} · {} checks",
            verdict.as_str(),
            det_verdict.as_str(),
            llm_verdict.as_deref().unwrap_or("—"),
            checks.len()
        )
    } else {
        format!("verdict={} · {} checks", verdict.as_str(), checks.len())
    };
    println!(
        "           {}",
        match verdict {
            CriticVerdict::Pass => LumenTheme::success_style().paint(&summary),
            CriticVerdict::Warn => LumenTheme::warn_style().paint(&summary),
            CriticVerdict::Fail => LumenTheme::error_style().paint(&summary),
            CriticVerdict::Skip => LumenTheme::muted().paint(&summary),
        }
    );

    session.agents.record(
        ROLE_CRITIC,
        Some(goal.into()),
        Some(verdict.as_str().into()),
    );

    CriticReport {
        verdict,
        checks: checks.clone(),
        cargo_exit,
        git_dirty,
        snapshot_ok,
        report: RoleReport {
            role: ROLE_CRITIC.into(),
            ok: verdict.ok(),
            summary,
            details: checks,
        },
        det_verdict: Some(det_verdict.as_str().into()),
        llm_review,
        llm_verdict,
        dual,
    }
}

fn merge_verdicts(det: CriticVerdict, llm: CriticVerdict) -> CriticVerdict {
    // Sticky fail from either side. LLM cannot clear a det fail.
    if matches!(det, CriticVerdict::Fail) || matches!(llm, CriticVerdict::Fail) {
        return CriticVerdict::Fail;
    }
    if matches!(det, CriticVerdict::Warn) || matches!(llm, CriticVerdict::Warn) {
        return CriticVerdict::Warn;
    }
    if matches!(det, CriticVerdict::Skip) && matches!(llm, CriticVerdict::Skip) {
        return CriticVerdict::Skip;
    }
    CriticVerdict::Pass
}

/// Read-only mind review. Output format: first line VERDICT: pass|warn|fail then brief notes.
fn llm_critic_review(
    session: &ShellSession,
    goal: &str,
    checks: &[String],
    det: CriticVerdict,
    forge_ran: bool,
    cargo_exit: Option<i32>,
) -> Result<(CriticVerdict, String), String> {
    use crate::providers::{self, GenOpts, ProviderKind};

    let kind = session.watcher_provider;
    if matches!(kind, ProviderKind::Off | ProviderKind::Perci) {
        return Err("need full mind (phi/nemo/grok) for dual critic".into());
    }
    if !providers::provider_ready(kind) {
        return Err(providers::preflight_hint(kind));
    }

    let system = format!(
        "You are the Lumen Critic mind ({}). READ-ONLY. You never claim to edit files.\n\
         Review evidence and reply with:\n\
         Line 1: VERDICT: pass|warn|fail\n\
         Then 2-5 short bullets of reasoning.\n\
         Rules: fail if compile clearly broken; warn if incomplete/risky; pass only if evidence supports.\n\
         Deterministic critic already said: {}.\n\
         You cannot override a deterministic fail to pass — if det is fail, you must say fail or warn.",
        session.mind_name(),
        det.as_str()
    );
    let user = format!(
        "Goal: {goal}\nForge ran: {forge_ran}\nCargo exit: {:?}\nEvidence checks:\n- {}\n\nVerdict?",
        cargo_exit,
        checks.join("\n- ")
    );

    let text = providers::complete_opts(
        kind,
        &session.watcher_model,
        &system,
        &user,
        &session.watcher_endpoint,
        GenOpts::chat(),
    )?;
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("empty mind critic response".into());
    }
    let v = parse_llm_verdict(&text, det);
    Ok((v, truncate(&text, 800)))
}

fn parse_llm_verdict(text: &str, det: CriticVerdict) -> CriticVerdict {
    let head = text.lines().next().unwrap_or(text).to_ascii_lowercase();
    let body = text.to_ascii_lowercase();
    let mut v = if head.contains("verdict: fail")
        || head.contains("verdict:fail")
        || body.contains("verdict: fail")
    {
        CriticVerdict::Fail
    } else if head.contains("verdict: warn")
        || head.contains("verdict:warn")
        || body.contains("verdict: warn")
    {
        CriticVerdict::Warn
    } else if head.contains("verdict: pass")
        || head.contains("verdict:pass")
        || body.contains("verdict: pass")
    {
        CriticVerdict::Pass
    } else if body.contains("fail") && !body.contains("no fail") {
        CriticVerdict::Warn // ambiguous → warn
    } else {
        CriticVerdict::Warn
    };
    // Never upgrade det fail via ambiguous parse
    if matches!(det, CriticVerdict::Fail) && matches!(v, CriticVerdict::Pass) {
        v = CriticVerdict::Fail;
    }
    v
}

/// Archivist — cortex + lesson only (selective).
pub fn run_archivist(
    session: &mut ShellSession,
    goal: &str,
    mission_id: &str,
    critic: &CriticReport,
    forge_ran: bool,
    existing_lesson: Option<&str>,
) -> ArchivistReport {
    open_role(session, ROLE_ARCHIVIST, goal);
    banner(ROLE_ARCHIVIST, "distill · cortex · lessons");

    // Keep short + non-error-shaped so Cortex filters accept it.
    let insight = format!(
        "Flow mission done. Goal: {}. Critic {}. Smith {}.",
        truncate(goal, 80),
        critic.verdict.as_str(),
        if forge_ran { "ran" } else { "idle" }
    );
    let cortex_stored = session
        .cortex
        .remember(
            crate::cortex_mem::EventKind::Insight,
            &truncate(&insight, 400),
            "flow-archivist",
            vec!["flow".into(), "m3".into(), critic.verdict.as_str().into()],
        )
        .unwrap_or(false);

    let mut lesson_id = existing_lesson.map(|s| s.to_string());
    if lesson_id.is_none() {
        if let Ok(root) = forge_bridge::paths::discover_repository_root(&session.cwd) {
            let obs = format!("Conductor mission {mission_id}: {goal}");
            let corr = format!(
                "Scout→Smith→Critic→Archivist. Critic={}. Prefer flow conductor for multi-role evolution; confirm lessons after pass.",
                critic.verdict.as_str()
            );
            if let Ok(Some(id)) =
                procedural::ingest_feedback_lesson(&root, &obs, &corr, "conductor", "m3")
            {
                lesson_id = Some(id);
            }
        }
    }

    // Auto-confirm lesson on critic pass + forge (human still authority; this is soft promote of flow recipe only when evidence green)
    if critic.verdict == CriticVerdict::Pass {
        if let Some(ref lid) = lesson_id {
            if let Ok(root) = forge_bridge::paths::discover_repository_root(&session.cwd) {
                let _ = procedural::confirm_lesson(&root, lid);
            }
        }
    }

    let summary = format!(
        "cortex={} · lesson={}",
        if cortex_stored { "stored" } else { "skip" },
        lesson_id.as_deref().unwrap_or("—")
    );
    println!(
        "           {}",
        LumenTheme::body().paint(&summary)
    );
    if let Some(ref lid) = lesson_id {
        println!(
            "           {}",
            LumenTheme::muted().paint(format!("lesson {lid}"))
        );
    }

    session.agents.record(
        ROLE_ARCHIVIST,
        Some(goal.into()),
        Some(summary.clone()),
    );

    ArchivistReport {
        lesson_id,
        cortex_stored,
        report: RoleReport {
            role: ROLE_ARCHIVIST.into(),
            ok: true,
            summary,
            details: vec![insight],
        },
    }
}

/// Announce smith role (mutation happens in forge caller).
pub fn begin_smith(session: &mut ShellSession, goal: &str, yolo: bool) {
    open_role(session, ROLE_SMITH, goal);
    banner(
        ROLE_SMITH,
        &format!(
            "forge mutation · {}",
            if yolo { "yolo" } else { "ask gates" }
        ),
    );
}

pub fn end_smith(session: &mut ShellSession, goal: &str, ok: bool, detail: &str) {
    session.agents.record(
        ROLE_SMITH,
        Some(goal.into()),
        Some(format!("{} · {detail}", if ok { "ok" } else { "fail" })),
    );
    println!(
        "           {}",
        if ok {
            LumenTheme::success_style().paint(detail)
        } else {
            LumenTheme::error_style().paint(detail)
        }
    );
}

pub fn looks_code_goal(goal: &str) -> bool {
    let t = goal.to_ascii_lowercase();
    const M: &[&str] = &[
        "fix", "implement", "refactor", "add ", "patch", "compile", "cargo", "test",
        "bug", "error", "module", "function", "forge", "code", "build", "wire", "flow",
        "keystore", "hybrid", "conductor", "snapshot",
    ];
    M.iter().any(|m| t.contains(m)) || t.len() > 40
}

fn goal_looks_secret(goal: &str) -> bool {
    let l = goal.to_ascii_lowercase();
    l.contains("api_key")
        || l.contains("apikey")
        || l.contains("secret")
        || l.contains("password")
        || l.contains("sk-")
        || l.contains("bearer ")
}

fn git_is_dirty(cwd: &Path) -> Option<bool> {
    let out = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(!String::from_utf8_lossy(&out.stdout).trim().is_empty())
}

fn cargo_check_exit(cwd: &Path) -> Option<i32> {
    let cargo = dirs::home_dir().map(|h| {
        h.join(".cargo")
            .join("bin")
            .join(if cfg!(windows) { "cargo.exe" } else { "cargo" })
    })?;
    let cargo = if cargo.is_file() {
        cargo
    } else {
        Path::new("cargo").to_path_buf()
    };
    let out = Command::new(cargo)
        .args(["check", "--message-format=short"])
        .current_dir(cwd)
        .output()
        .ok()?;
    Some(out.status.code().unwrap_or(1))
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}
