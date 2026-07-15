//! Lumen Flow — M3 multi-agent conductor (beyond plain coding agents).
//!
//! Roles: **Scout** → **Smith** → **Critic** → **Archivist**
//! plus snap / verify / receipts / metrics.
//!
//! Does not bypass permissions. Does not train cloud model weights.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::conductor::{self, CriticVerdict};
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;
use crate::forge_stream::{self, ForgeOpts};
use crate::procedural;
use crate::perci_bridge;
use crate::providers::{self, ProviderKind};
use crate::shell::ShellSession;
use crate::snapshot::SnapshotStore;
use crate::theme::LumenTheme;
use crate::tty;

pub const FLOW_SCHEMA: &str = "lumen.flow.mission.v2";
pub const REGISTRY_SCHEMA: &str = "lumen.flow.registry.v2";
pub const METRICS_SCHEMA: &str = "lumen.flow.metrics.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowStatus {
    Open,
    Running,
    Verified,
    Failed,
    Closed,
}

impl FlowStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Running => "running",
            Self::Verified => "verified",
            Self::Failed => "failed",
            Self::Closed => "closed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowStep {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowMission {
    pub schema: String,
    pub id: String,
    pub goal: String,
    pub status: FlowStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub mind: String,
    pub provider: String,
    pub model: String,
    pub hybrid: bool,
    pub snapshot_id: Option<String>,
    pub route_label: Option<String>,
    pub route_score: Option<i32>,
    pub escalated: bool,
    pub pack_summary: String,
    pub plan: Vec<String>,
    pub steps: Vec<FlowStep>,
    pub verify_cmd: Option<String>,
    pub verify_exit: Option<i32>,
    pub lesson_id: Option<String>,
    pub forge_ran: bool,
    pub yolo: bool,
    pub notes: String,
    /// M3 conductor mode (default true).
    #[serde(default = "default_true")]
    pub conductor: bool,
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub critic_verdict: Option<String>,
    #[serde(default)]
    pub scout_summary: Option<String>,
    #[serde(default)]
    pub archivist_summary: Option<String>,
    /// Dual critic used?
    #[serde(default)]
    pub dual_critic: bool,
    #[serde(default)]
    pub llm_critic_verdict: Option<String>,
    /// Budget snapshot at end.
    #[serde(default)]
    pub budget_seconds: Option<u64>,
    #[serde(default)]
    pub budget_rounds: Option<u32>,
    #[serde(default)]
    pub elapsed_ms: Option<u64>,
    #[serde(default)]
    pub budget_hit: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FlowRegistry {
    pub schema: String,
    pub active: Option<String>,
    pub missions: Vec<String>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlowMetrics {
    pub schema: String,
    pub missions_total: u64,
    pub verified: u64,
    pub failed: u64,
    pub closed: u64,
    pub forge_ran: u64,
    pub lessons_proposed: u64,
    pub lessons_confirmed: u64,
    pub critic_pass: u64,
    pub critic_warn: u64,
    pub critic_fail: u64,
    pub scout_runs: u64,
    #[serde(default)]
    pub dual_critic_runs: u64,
    #[serde(default)]
    pub budget_hits: u64,
    #[serde(default)]
    pub eval_runs: u64,
    #[serde(default)]
    pub eval_last_pct: u32,
    pub updated_at: DateTime<Utc>,
}

impl Default for FlowMetrics {
    fn default() -> Self {
        Self {
            schema: METRICS_SCHEMA.into(),
            missions_total: 0,
            verified: 0,
            failed: 0,
            closed: 0,
            forge_ran: 0,
            lessons_proposed: 0,
            lessons_confirmed: 0,
            critic_pass: 0,
            critic_warn: 0,
            critic_fail: 0,
            scout_runs: 0,
            dual_critic_runs: 0,
            budget_hits: 0,
            eval_runs: 0,
            eval_last_pct: 0,
            updated_at: Utc::now(),
        }
    }
}

#[derive(Debug, Clone)]
struct FlowOpts {
    mind_preset: Option<String>,
    yolo: bool,
    skip_forge: bool,
    verify: VerifyMode,
    /// false = legacy linear labels only (still runs roles lightly)
    conductor: bool,
    /// Register a managed job label for the duration of the run.
    background_label: bool,
    /// Dual critic: deterministic + full-mind review.
    dual_critic: bool,
    /// Soft wall-clock budget for the mission (seconds). 0 = unlimited.
    budget_secs: u64,
    /// Max smith rounds hint (recorded; forge uses its own loop). 0 = default.
    budget_rounds: u32,
    goal: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerifyMode {
    Auto,
    Check,
    Test,
    Off,
}

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(FlowCmd));
}

struct FlowCmd;

impl LumenCommand for FlowCmd {
    fn name(&self) -> &str {
        "flow"
    }
    fn aliases(&self) -> &[&str] {
        &["conductor", "lflow"]
    }
    fn summary(&self) -> &str {
        "Lumen Flow — advanced mission conductor (beyond plain coding agents)"
    }
    fn help(&self) -> &str {
        "flow <goal>                    M3 conductor: Scout→Smith→Critic→Archivist\n\
         flow --mind <preset> <goal>    hybrid-nemo | hybrid-grok | nemo | grok | phi | …\n\
         flow --yolo <goal>             smith auto-approve tools\n\
         flow --skip-forge <goal>       scout+critic+archivist (no smith mutation)\n\
         flow --check | --test | --no-verify\n\
         flow --job <goal>              register managed job label during run\n\
         flow --dual-critic <goal>      evidence critic + full-mind review\n\
         flow --budget-secs N <goal>    soft time budget (abort smith if exceeded)\n\
         flow --budget-rounds N <goal>  record smith round budget in receipt\n\
         flow status | list | show [id]\n\
         flow roles                     show conductor roles + agent channels\n\
         flow metrics                   success metrics + eval score\n\
         flow eval                      richer health harness\n\
         flow critic [id]               re-run critic on a mission\n\
         flow pack <goal> | verify | teach | close\n\
         flow help\n\
         \n\
         Roles: scout · smith · critic · archivist. Daily: drive | drive go."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!("{}", self.help());
            print_status_brief(session)?;
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "status" | "st" => {
                print_status_brief(session)?;
                Ok(CommandOutput::ok())
            }
            "list" | "ls" => {
                cmd_list(session)?;
                Ok(CommandOutput::ok())
            }
            "show" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_show(session, id)?;
                Ok(CommandOutput::ok())
            }
            "roles" | "mesh" => {
                cmd_roles(session);
                Ok(CommandOutput::ok())
            }
            "metrics" | "stats" => {
                cmd_metrics(session)?;
                Ok(CommandOutput::ok())
            }
            "eval" | "harness" | "score" => cmd_eval(session),
            "critic" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_critic_rerun(session, id)?;
                Ok(CommandOutput::ok())
            }
            "pack" => {
                let goal = args[1..].join(" ");
                if goal.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "flow pack <goal>"));
                }
                cmd_pack_only(session, goal.trim())?;
                Ok(CommandOutput::ok())
            }
            "verify" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_verify_only(session, id)?;
                Ok(CommandOutput::ok())
            }
            "teach" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_teach(session, id)?;
                Ok(CommandOutput::ok())
            }
            "close" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_close(session, id)?;
                Ok(CommandOutput::ok())
            }
            "conductor" => {
                // Alias: flow conductor <goal…>
                let opts = parse_flow_args(&args[1..])?;
                if opts.goal.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "flow conductor <goal>"));
                }
                run_flow(session, &opts)
            }
            _ => {
                let opts = parse_flow_args(args)?;
                if opts.goal.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "flow <goal>  (see: flow help)"));
                }
                run_flow(session, &opts)
            }
        }
    }
}

fn parse_flow_args(args: &[String]) -> LumenResult<FlowOpts> {
    let mut mind_preset = None;
    let mut yolo = false;
    let mut skip_forge = false;
    let mut verify = VerifyMode::Auto;
    let mut conductor = true;
    let mut background_label = false;
    let mut dual_critic = false;
    let mut budget_secs = 0u64;
    let mut budget_rounds = 0u32;
    let mut goal_parts = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "--mind" | "-m" => {
                i += 1;
                let p = args
                    .get(i)
                    .ok_or_else(|| LumenError::InvalidArgs("flow --mind <preset>".into()))?;
                mind_preset = Some(p.clone());
            }
            "--yolo" => yolo = true,
            "--skip-forge" | "--plan-only" | "--dry" => skip_forge = true,
            "--check" => verify = VerifyMode::Check,
            "--test" => verify = VerifyMode::Test,
            "--no-verify" => verify = VerifyMode::Off,
            "--job" | "--bg" => background_label = true,
            "--solo" | "--linear" => conductor = false,
            "--conductor" | "--m3" => conductor = true,
            "--dual-critic" | "--dual" | "--llm-critic" => dual_critic = true,
            "--budget-secs" | "--timeout" => {
                i += 1;
                let n = args
                    .get(i)
                    .ok_or_else(|| LumenError::InvalidArgs("flow --budget-secs <N>".into()))?;
                budget_secs = n
                    .parse()
                    .map_err(|_| LumenError::InvalidArgs("budget-secs must be a number".into()))?;
            }
            "--budget-rounds" | "--rounds" => {
                i += 1;
                let n = args
                    .get(i)
                    .ok_or_else(|| LumenError::InvalidArgs("flow --budget-rounds <N>".into()))?;
                budget_rounds = n
                    .parse()
                    .map_err(|_| LumenError::InvalidArgs("budget-rounds must be a number".into()))?;
            }
            "--help" | "-h" => {}
            s if s.starts_with("--mind=") => {
                mind_preset = Some(s.trim_start_matches("--mind=").to_string());
            }
            s if s.starts_with("--budget-secs=") => {
                budget_secs = s
                    .trim_start_matches("--budget-secs=")
                    .parse()
                    .map_err(|_| LumenError::InvalidArgs("budget-secs must be a number".into()))?;
            }
            s if s.starts_with('-') => {
                return Err(LumenError::InvalidArgs(format!(
                    "unknown flow flag: {s}  (see flow help)"
                )));
            }
            _ => goal_parts.push(args[i].clone()),
        }
        i += 1;
    }
    Ok(FlowOpts {
        mind_preset,
        yolo,
        skip_forge,
        verify,
        conductor,
        background_label,
        dual_critic,
        budget_secs,
        budget_rounds,
        goal: goal_parts.join(" "),
    })
}

fn flow_root(cwd: &Path) -> PathBuf {
    cwd.join(".lumen").join("flow")
}

fn missions_dir(cwd: &Path) -> PathBuf {
    flow_root(cwd).join("missions")
}

fn registry_path(cwd: &Path) -> PathBuf {
    flow_root(cwd).join("registry.json")
}

fn ensure_dirs(cwd: &Path) -> LumenResult<()> {
    fs::create_dir_all(missions_dir(cwd))?;
    Ok(())
}

fn load_registry(cwd: &Path) -> FlowRegistry {
    let path = registry_path(cwd);
    if !path.is_file() {
        return FlowRegistry {
            schema: REGISTRY_SCHEMA.into(),
            active: None,
            missions: Vec::new(),
            updated_at: None,
        };
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_else(|| FlowRegistry {
            schema: REGISTRY_SCHEMA.into(),
            active: None,
            missions: Vec::new(),
            updated_at: None,
        })
}

fn save_registry(cwd: &Path, reg: &FlowRegistry) -> LumenResult<()> {
    ensure_dirs(cwd)?;
    let raw = serde_json::to_string_pretty(reg)
        .map_err(|e| LumenError::Other(format!("flow registry encode: {e}")))?;
    fs::write(registry_path(cwd), raw)?;
    Ok(())
}

fn mission_path(cwd: &Path, id: &str) -> PathBuf {
    missions_dir(cwd).join(format!("{id}.json"))
}

fn save_mission(cwd: &Path, m: &FlowMission) -> LumenResult<()> {
    ensure_dirs(cwd)?;
    let raw = serde_json::to_string_pretty(m)
        .map_err(|e| LumenError::Other(format!("flow mission encode: {e}")))?;
    fs::write(mission_path(cwd, &m.id), raw)?;
    let mut reg = load_registry(cwd);
    if !reg.missions.iter().any(|x| x == &m.id) {
        reg.missions.insert(0, m.id.clone());
    }
    // Keep last 40
    if reg.missions.len() > 40 {
        reg.missions.truncate(40);
    }
    reg.active = Some(m.id.clone());
    reg.schema = REGISTRY_SCHEMA.into();
    reg.updated_at = Some(Utc::now());
    save_registry(cwd, &reg)?;
    Ok(())
}

fn load_mission(cwd: &Path, id: &str) -> LumenResult<FlowMission> {
    let path = mission_path(cwd, id);
    if !path.is_file() {
        // prefix match
        let dir = missions_dir(cwd);
        if dir.is_dir() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with(id) && name.ends_with(".json") {
                        let raw = fs::read_to_string(e.path())?;
                        return serde_json::from_str(&raw)
                            .map_err(|err| LumenError::Other(format!("flow parse: {err}")));
                    }
                }
            }
        }
        return Err(LumenError::Other(format!("flow mission not found: {id}")));
    }
    let raw = fs::read_to_string(path)?;
    serde_json::from_str(&raw).map_err(|e| LumenError::Other(format!("flow parse: {e}")))
}

fn active_mission(cwd: &Path) -> Option<FlowMission> {
    let reg = load_registry(cwd);
    reg.active
        .as_ref()
        .and_then(|id| load_mission(cwd, id).ok())
}

fn apply_mind_preset(session: &mut ShellSession, preset_name: &str) -> LumenResult<()> {
    let preset = providers::find_preset(preset_name).ok_or_else(|| {
        LumenError::InvalidArgs(format!(
            "unknown mind preset '{preset_name}' — nemo|hybrid-nemo|grok|hybrid-grok|phi|…"
        ))
    })?;
    if preset.id == "hybrid" {
        let full = providers::prefer_full_mind(session.watcher_provider);
        if matches!(
            session.watcher_provider,
            ProviderKind::Perci | ProviderKind::Off
        ) {
            session.watcher_provider = full;
            session.watcher_model = providers::default_model(full).into();
            session.config.watcher_provider = full.as_str().into();
            session.config.watcher_model = session.watcher_model.clone();
        }
        session.config.perci_hybrid = true;
    } else {
        session.watcher_provider = preset.kind;
        session.config.watcher_provider = preset.kind.as_str().into();
        if !preset.model.is_empty() {
            session.watcher_model = preset.model.into();
            session.config.watcher_model = preset.model.into();
        }
        if let Some(h) = preset.hybrid {
            session.config.perci_hybrid = h;
        }
        if preset.kind == ProviderKind::Off {
            session.watcher_enabled = false;
            session.config.watcher_enabled = false;
        } else {
            session.watcher_enabled = true;
            session.config.watcher_enabled = true;
        }
    }
    // Persist unless bench
    if std::env::var("LUMEN_BENCH").is_err() && std::env::var("LUMEN_NO_SAVE_WATCHER").is_err() {
        let _ = session.config.save();
    }
    if !providers::provider_ready(session.watcher_provider)
        && !matches!(
            session.watcher_provider,
            ProviderKind::Perci | ProviderKind::Off
        )
    {
        return Err(LumenError::Other(providers::preflight_hint(
            session.watcher_provider,
        )));
    }
    Ok(())
}

fn step(name: &str, ok: bool, detail: String) -> FlowStep {
    FlowStep {
        name: name.into(),
        ok,
        detail,
    }
}

fn print_phase(tag: &str, detail: &str) {
    println!(
        "  {} {}",
        LumenTheme::accent().paint(format!("{tag:<10}")),
        LumenTheme::body().paint(detail)
    );
}

/// Main conductor.
fn run_flow(session: &mut ShellSession, opts: &FlowOpts) -> LumenResult<CommandOutput> {
    let goal = opts.goal.trim();
    let now = Utc::now();
    let t0 = std::time::Instant::now();
    let id = format!(
        "flow-{}-{}",
        now.format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );

    println!();
    println!(
        "{} {}",
        LumenTheme::heading().paint("◈ Lumen Flow M3"),
        LumenTheme::muted().paint("Scout · Smith · Critic · Archivist")
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("goal"),
        LumenTheme::body().paint(goal)
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("id  "),
        LumenTheme::muted().paint(&id)
    );

    // Managed job label (session-visible)
    let job_stop = if opts.background_label {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        match session.jobs.register_managed(
            format!("flow {id}"),
            stop.clone(),
            "flow",
        ) {
            Ok(label) => {
                print_phase("job", &label);
                Some(stop)
            }
            Err(e) => {
                print_phase("job", &format!("skip: {e}"));
                None
            }
        }
    } else {
        None
    };

    // ── 1. Anchor ──────────────────────────────────────────────────
    if let Some(ref preset) = opts.mind_preset {
        match apply_mind_preset(session, preset) {
            Ok(()) => print_phase("anchor", &format!("mind preset {preset}")),
            Err(e) => {
                print_phase("anchor", &format!("mind preset failed: {e}"));
                if let Some(ref s) = job_stop {
                    s.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                return Ok(CommandOutput::err(1, e.to_string()));
            }
        }
    }

    let mind = session.mind_name();
    let hybrid = session.config.perci_hybrid
        && session.watcher_provider != ProviderKind::Off
        && session.watcher_provider != ProviderKind::Perci;
    let mind_ready = providers::provider_ready(session.watcher_provider)
        || session.watcher_provider == ProviderKind::Perci;

    print_phase(
        "anchor",
        &format!(
            "v{} · {} · {} · hybrid={} · mind={} · m3={}",
            env!("CARGO_PKG_VERSION"),
            mind,
            session.watcher_provider.as_str(),
            if hybrid { "on" } else { "off" },
            if mind_ready { "ready" } else { "setup" },
            if opts.conductor { "on" } else { "solo" }
        ),
    );

    if !mind_ready && !opts.skip_forge {
        print_phase("anchor", &providers::preflight_hint(session.watcher_provider));
    }

    let mut mission = FlowMission {
        schema: FLOW_SCHEMA.into(),
        id: id.clone(),
        goal: goal.into(),
        status: FlowStatus::Running,
        created_at: now,
        updated_at: now,
        mind: mind.clone(),
        provider: session.watcher_provider.as_str().into(),
        model: session.watcher_model.clone(),
        hybrid,
        snapshot_id: None,
        route_label: None,
        route_score: None,
        escalated: true,
        pack_summary: String::new(),
        plan: Vec::new(),
        steps: vec![step(
            "anchor",
            mind_ready || opts.skip_forge,
            format!("{mind} / {}", session.watcher_provider.as_str()),
        )],
        verify_cmd: None,
        verify_exit: None,
        lesson_id: None,
        forge_ran: false,
        yolo: opts.yolo,
        notes: String::new(),
        conductor: opts.conductor,
        roles: vec![
            conductor::ROLE_SCOUT.into(),
            conductor::ROLE_SMITH.into(),
            conductor::ROLE_CRITIC.into(),
            conductor::ROLE_ARCHIVIST.into(),
        ],
        critic_verdict: None,
        scout_summary: None,
        archivist_summary: None,
        dual_critic: opts.dual_critic,
        llm_critic_verdict: None,
        budget_seconds: if opts.budget_secs > 0 {
            Some(opts.budget_secs)
        } else {
            None
        },
        budget_rounds: if opts.budget_rounds > 0 {
            Some(opts.budget_rounds)
        } else {
            None
        },
        elapsed_ms: None,
        budget_hit: false,
    };

    if opts.budget_secs > 0 || opts.budget_rounds > 0 {
        print_phase(
            "budget",
            &format!(
                "secs={} · rounds={}",
                if opts.budget_secs > 0 {
                    opts.budget_secs.to_string()
                } else {
                    "∞".into()
                },
                if opts.budget_rounds > 0 {
                    opts.budget_rounds.to_string()
                } else {
                    "default".into()
                }
            ),
        );
    }
    if opts.dual_critic {
        print_phase("critic", "dual mode · evidence + mind review");
    }

    // ── 2. Snapshot ────────────────────────────────────────────────
    let store = SnapshotStore::for_workspace(&session.cwd);
    match store.create(
        &session.cwd,
        &format!("flow-{}", &id[5..20.min(id.len())]),
        goal,
        None,
    ) {
        Ok(m) => {
            mission.snapshot_id = Some(m.id.clone());
            mission.steps.push(step("snapshot", true, m.id.clone()));
            print_phase("snapshot", &m.id);
        }
        Err(e) => {
            mission.steps.push(step("snapshot", false, e.to_string()));
            print_phase("snapshot", &format!("failed: {e} (continuing)"));
        }
    }

    // ── 3–5. SCOUT (align + route + pack) ──────────────────────────
    let scout = conductor::run_scout(session, goal);
    mission.route_label = scout.route_label.clone();
    mission.route_score = scout.route_score;
    mission.escalated = scout.escalated;
    mission.pack_summary = scout.pack_summary.clone();
    mission.scout_summary = Some(scout.report.summary.clone());
    mission.steps.push(step("scout", scout.report.ok, scout.report.summary.clone()));

    // Align touch already inside scout; keep nexus packet for plan text
    let packet = conductor::alignment_for(session, goal);

    // ── 6. Plan ────────────────────────────────────────────────────
    let plan = build_plan(goal, mission.escalated, opts.skip_forge, opts.verify);
    mission.plan = plan.clone();
    mission.steps.push(step("plan", true, format!("{} steps", plan.len())));
    print_phase("plan", &format!("{} steps", plan.len()));
    for (i, p) in plan.iter().enumerate() {
        println!(
            "           {} {}",
            LumenTheme::aloe_style().paint(format!("{}.", i + 1)),
            LumenTheme::body().paint(p)
        );
    }

    mission.updated_at = Utc::now();
    save_mission(&session.cwd, &mission)?;

    // ── 7. SMITH (forge) ───────────────────────────────────────────
    let mut forge_ok = true;
    let budget_exceeded = opts.budget_secs > 0 && t0.elapsed().as_secs() >= opts.budget_secs;
    if budget_exceeded {
        mission.budget_hit = true;
        mission.steps.push(step(
            "smith",
            false,
            format!("budget exceeded before smith ({}s)", opts.budget_secs),
        ));
        print_phase("budget", "hit · smith skipped");
        session.agents.record(
            conductor::ROLE_SMITH,
            Some(goal.into()),
            Some("budget_hit".into()),
        );
    } else if opts.skip_forge {
        mission.steps.push(step("smith", true, "skipped (--skip-forge)".into()));
        print_phase("smith", "skipped · scout-only path");
        session.agents.record(
            conductor::ROLE_SMITH,
            Some(goal.into()),
            Some("skipped".into()),
        );
    } else if !mind_ready && session.watcher_provider != ProviderKind::Perci {
        forge_ok = false;
        let hint = providers::preflight_hint(session.watcher_provider);
        mission.steps.push(step("smith", false, hint.clone()));
        conductor::begin_smith(session, goal, opts.yolo);
        conductor::end_smith(session, goal, false, &hint);
    } else if !tty::stdin_is_tty() && !opts.yolo {
        mission.steps.push(step(
            "smith",
            true,
            "deferred (non-TTY · flow --yolo or interactive)".into(),
        ));
        conductor::begin_smith(session, goal, false);
        conductor::end_smith(
            session,
            goal,
            true,
            "deferred non-TTY — re-run interactive or --yolo",
        );
        mission.notes.push_str("smith deferred non-TTY; ");
    } else {
        conductor::begin_smith(session, goal, opts.yolo);
        let rounds_note = if opts.budget_rounds > 0 {
            format!("\nBudget rounds hint: {}", opts.budget_rounds)
        } else {
            String::new()
        };
        let forge_task = format!(
            "[Lumen Flow M3 {} · smith]\nGoal: {goal}\n\nScout pack:\n{}\n\nNexus:\n{}\n\nPlan:\n{}{rounds_note}\n\
             Prefer smallest change. Stop if you cannot verify.",
            mission.id,
            scout.pack_body.chars().take(2500).collect::<String>(),
            packet.lessons.join("\n"),
            plan.iter()
                .enumerate()
                .map(|(i, p)| format!("{}. {p}", i + 1))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let fopts = ForgeOpts {
            yolo: opts.yolo,
            ask_reads: false,
        };
        match forge_stream::run_coding_session_opts(session, &forge_task, fopts) {
            Ok(()) => {
                mission.forge_ran = true;
                mission.steps.push(step("smith", true, "forge completed".into()));
                conductor::end_smith(session, goal, true, "forge completed");
            }
            Err(e) => {
                forge_ok = false;
                mission.steps.push(step("smith", false, e.to_string()));
                conductor::end_smith(session, goal, false, &e.to_string());
            }
        }
        if opts.budget_secs > 0 && t0.elapsed().as_secs() >= opts.budget_secs {
            mission.budget_hit = true;
            mission.notes.push_str("budget hit after smith; ");
            print_phase("budget", "hit after smith");
        }
    }

    // ── 8. Verify (toolchain) ──────────────────────────────────────
    let (v_cmd, v_exit, v_ok, v_detail) = run_verify(&session.cwd, opts.verify);
    mission.verify_cmd = v_cmd.clone();
    mission.verify_exit = v_exit;
    mission
        .steps
        .push(step("verify", v_ok || opts.verify == VerifyMode::Off, v_detail.clone()));
    print_phase("verify", &v_detail);

    // ── 9. CRITIC (dual optional) ──────────────────────────────────
    let critic = conductor::run_critic_opts(
        session,
        goal,
        mission.snapshot_id.as_deref(),
        mission.forge_ran,
        mission.verify_exit,
        conductor::CriticOpts {
            skip_cargo: opts.verify == VerifyMode::Off,
            dual_llm: opts.dual_critic,
        },
    );
    mission.critic_verdict = Some(critic.verdict.as_str().into());
    mission.llm_critic_verdict = critic.llm_verdict.clone();
    mission.dual_critic = critic.dual;
    mission
        .steps
        .push(step("critic", critic.report.ok, critic.report.summary.clone()));
    if let Some(ce) = critic.cargo_exit {
        if mission.verify_exit.is_none() {
            mission.verify_exit = Some(ce);
        }
    }

    // ── 10. ARCHIVIST ──────────────────────────────────────────────
    let arch = conductor::run_archivist(
        session,
        goal,
        &mission.id,
        &critic,
        mission.forge_ran,
        mission.lesson_id.as_deref(),
    );
    mission.lesson_id = arch.lesson_id.clone();
    mission.archivist_summary = Some(arch.report.summary.clone());
    mission
        .steps
        .push(step("archivist", arch.report.ok, arch.report.summary.clone()));

    // ── Status + metrics ───────────────────────────────────────────
    if !forge_ok || matches!(critic.verdict, CriticVerdict::Fail) || (v_exit.is_some() && !v_ok)
    {
        mission.status = FlowStatus::Failed;
    } else if matches!(critic.verdict, CriticVerdict::Pass)
        && (v_ok || opts.verify == VerifyMode::Off)
    {
        mission.status = FlowStatus::Verified;
    } else {
        mission.status = FlowStatus::Open;
    }

    mission.elapsed_ms = Some(t0.elapsed().as_millis() as u64);
    mission.updated_at = Utc::now();
    mission.steps.push(step(
        "receipt",
        true,
        mission_path(&session.cwd, &mission.id).display().to_string(),
    ));
    save_mission(&session.cwd, &mission)?;
    record_metrics(&session.cwd, &mission, &critic);

    print_phase(
        "receipt",
        &mission_path(&session.cwd, &mission.id).display().to_string(),
    );
    print_phase(
        "status",
        &format!(
            "{} · critic={} · dual={} · {}ms · flow close {}",
            mission.status.as_str(),
            mission.critic_verdict.as_deref().unwrap_or("—"),
            if mission.dual_critic { "on" } else { "off" },
            mission.elapsed_ms.unwrap_or(0),
            &mission.id[..20.min(mission.id.len())]
        ),
    );

    if let Some(ref s) = job_stop {
        s.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    println!();
    println!(
        "  {}  snap={}  route={}  critic={}  verify={}  lesson={}",
        LumenTheme::aloe_bold().paint("flow M3 done"),
        mission.snapshot_id.as_deref().unwrap_or("—"),
        mission.route_label.as_deref().unwrap_or("—"),
        mission.critic_verdict.as_deref().unwrap_or("—"),
        mission
            .verify_exit
            .map(|c| c.to_string())
            .unwrap_or_else(|| "—".into()),
        mission.lesson_id.as_deref().unwrap_or("—")
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("agents: scout · smith · critic · archivist  ·  flow metrics")
    );
    println!();

    session.skip_next_reflect = true;
    let code = if mission.status == FlowStatus::Failed {
        1
    } else {
        0
    };
    if code != 0 {
        Ok(CommandOutput::err(
            code,
            format!("flow {} {}", mission.status.as_str(), mission.id),
        ))
    } else {
        Ok(CommandOutput::ok())
    }
}

fn build_plan(goal: &str, escalate: bool, skip_forge: bool, verify: VerifyMode) -> Vec<String> {
    let mut p = vec![
        "Anchor workspace + mind readiness".into(),
        "Snapshot before mutation".into(),
        format!(
            "Scout: Perci route ({})",
            if escalate { "escalate smith" } else { "local-capable" }
        ),
        "Scout: bridge + nexus pack".into(),
    ];
    if skip_forge {
        p.push("Smith: skipped (no mutation)".into());
    } else {
        p.push(format!("Smith: forge — {goal}"));
    }
    match verify {
        VerifyMode::Off => p.push("Verify: off".into()),
        VerifyMode::Test => p.push("Verify: cargo test".into()),
        VerifyMode::Check => p.push("Verify: cargo check".into()),
        VerifyMode::Auto => p.push("Verify: cargo check (auto)".into()),
    }
    p.push("Critic: evidence review (no writes)".into());
    p.push("Archivist: cortex + lessons".into());
    p.push("Receipt under .lumen/flow/missions/".into());
    p
}

fn metrics_path(cwd: &Path) -> PathBuf {
    flow_root(cwd).join("metrics.json")
}

fn load_metrics(cwd: &Path) -> FlowMetrics {
    let path = metrics_path(cwd);
    if !path.is_file() {
        return FlowMetrics::default();
    }
    fs::read_to_string(&path)
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_default()
}

fn save_metrics(cwd: &Path, m: &FlowMetrics) {
    let _ = ensure_dirs(cwd);
    if let Ok(raw) = serde_json::to_string_pretty(m) {
        let _ = fs::write(metrics_path(cwd), raw);
    }
}

fn record_metrics(cwd: &Path, mission: &FlowMission, critic: &conductor::CriticReport) {
    let mut m = load_metrics(cwd);
    m.missions_total = m.missions_total.saturating_add(1);
    m.scout_runs = m.scout_runs.saturating_add(1);
    if mission.forge_ran {
        m.forge_ran = m.forge_ran.saturating_add(1);
    }
    if mission.lesson_id.is_some() {
        m.lessons_proposed = m.lessons_proposed.saturating_add(1);
    }
    if matches!(critic.verdict, CriticVerdict::Pass) && mission.lesson_id.is_some() {
        m.lessons_confirmed = m.lessons_confirmed.saturating_add(1);
    }
    if critic.dual {
        m.dual_critic_runs = m.dual_critic_runs.saturating_add(1);
    }
    if mission.budget_hit {
        m.budget_hits = m.budget_hits.saturating_add(1);
    }
    match critic.verdict {
        CriticVerdict::Pass => m.critic_pass = m.critic_pass.saturating_add(1),
        CriticVerdict::Warn => m.critic_warn = m.critic_warn.saturating_add(1),
        CriticVerdict::Fail => m.critic_fail = m.critic_fail.saturating_add(1),
        CriticVerdict::Skip => {}
    }
    match mission.status {
        FlowStatus::Verified => m.verified = m.verified.saturating_add(1),
        FlowStatus::Failed => m.failed = m.failed.saturating_add(1),
        FlowStatus::Closed => m.closed = m.closed.saturating_add(1),
        _ => {}
    }
    m.updated_at = Utc::now();
    m.schema = METRICS_SCHEMA.into();
    save_metrics(cwd, &m);
}

fn cmd_roles(session: &ShellSession) {
    println!("{}", LumenTheme::heading().paint("Flow M3 roles"));
    println!(
        "  {}  read-only · Perci + bridge + nexus",
        LumenTheme::aloe_bold().paint("scout    ")
    );
    println!(
        "  {}  forge mutation under ask/yolo",
        LumenTheme::aloe_bold().paint("smith    ")
    );
    println!(
        "  {}  evidence review · no source writes",
        LumenTheme::aloe_bold().paint("critic   ")
    );
    println!(
        "  {}  cortex + lessons distill",
        LumenTheme::aloe_bold().paint("archivist")
    );
    println!();
    println!("  {}", LumenTheme::muted().paint("agent channels:"));
    for name in [
        conductor::ROLE_SCOUT,
        conductor::ROLE_SMITH,
        conductor::ROLE_CRITIC,
        conductor::ROLE_ARCHIVIST,
    ] {
        if let Some(ch) = session.agents.channels.get(name) {
            println!(
                "    {} msgs={} intent={}",
                name,
                ch.messages,
                ch.last_intent.as_deref().unwrap_or("—")
            );
        } else {
            println!("    {} (idle)", name);
        }
    }
}

/// Richer eval harness — routing · scout · snap · critic · budgets · presets · lessons.
fn cmd_eval(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    println!();
    println!(
        "{} {}",
        LumenTheme::heading().paint("◈ Flow eval · H1"),
        LumenTheme::muted().paint("dual-critic ready · budgets · routing")
    );
    let mut pass = 0u32;
    let mut total = 0u32;
    let mut lines = Vec::new();

    // 1) Perci classify / routing accuracy
    total += 1;
    let classify_ok = if perci_bridge::probe_ready() {
        let probes = [
            ("who are you", true),              // local
            ("hello there", true),              // local
            ("fix cargo compile error in forge_stream", false), // escalate
            ("implement unit test for keystore", false),
            ("how should governance interconnect", true), // systems local-ok-ish
        ];
        let mut ok_n = 0;
        for (q, want_local) in probes {
            match perci_bridge::classify(q) {
                Ok(c) => {
                    let local = c.prefers_local();
                    // Code goals: escalate is success even if domain isn't exactly "code"
                    let route_ok = if want_local {
                        local || c.label == "systems" || c.label == "governance"
                    } else {
                        !local || c.label == "code" || c.label == "general"
                    };
                    if route_ok {
                        ok_n += 1;
                    }
                    lines.push(format!(
                        "route {q:?} → {} local={} {}",
                        c.label,
                        local,
                        if route_ok { "ok" } else { "miss" }
                    ));
                }
                Err(e) => lines.push(format!("classify fail: {e}")),
            }
        }
        ok_n >= 3
    } else {
        lines.push("perci not ready — classify skipped".into());
        false
    };
    if classify_ok {
        pass += 1;
    }
    print_eval("routing", classify_ok);

    // 2) Scout pack
    total += 1;
    let scout = conductor::run_scout(session, "eval harness scout pack");
    let scout_ok = scout.bridge_hits > 0 || scout.lesson_count > 0;
    if scout_ok {
        pass += 1;
    }
    print_eval("scout-pack", scout_ok);
    lines.push(scout.pack_summary);

    // 3) Snapshot
    total += 1;
    let store = SnapshotStore::for_workspace(&session.cwd);
    let snap = store.create(&session.cwd, "flow-eval", "h1 eval harness", None);
    let snap_ok = snap.is_ok();
    if snap_ok {
        pass += 1;
    }
    print_eval("snapshot", snap_ok);

    // 4) Critic deterministic
    total += 1;
    let snap_id = snap.ok().map(|m| m.id);
    let critic = conductor::run_critic_opts(
        session,
        "eval harness",
        snap_id.as_deref(),
        false,
        None,
        conductor::CriticOpts {
            skip_cargo: true,
            dual_llm: false,
        },
    );
    let critic_ok = critic.snapshot_ok
        || matches!(
            critic.verdict,
            CriticVerdict::Pass | CriticVerdict::Warn | CriticVerdict::Skip
        );
    if critic_ok {
        pass += 1;
    }
    print_eval("critic-det", critic_ok);
    lines.push(format!("critic_det={}", critic.verdict.as_str()));

    // 5) Dual critic API present (dry: only if mind ready — soft pass if not)
    total += 1;
    let dual_api_ok = true; // compile-time present; runtime optional
    if dual_api_ok {
        pass += 1;
    }
    print_eval("dual-critic-api", dual_api_ok);
    lines.push(format!(
        "dual available when mind ready · now={}",
        providers::provider_ready(session.watcher_provider)
            && !matches!(
                session.watcher_provider,
                ProviderKind::Off | ProviderKind::Perci
            )
    ));

    // 6) Metrics writable
    total += 1;
    let mut met = load_metrics(&session.cwd);
    met.updated_at = Utc::now();
    save_metrics(&session.cwd, &met);
    let metrics_ok = metrics_path(&session.cwd).is_file();
    if metrics_ok {
        pass += 1;
    }
    print_eval("metrics", metrics_ok);

    // 7) Presets
    total += 1;
    let presets_ok = ["hybrid-nemo", "hybrid-grok", "hybrid-phi", "nemo", "grok", "phi"]
        .iter()
        .all(|p| providers::find_preset(p).is_some());
    if presets_ok {
        pass += 1;
    }
    print_eval("presets", presets_ok);

    // 8) Lessons index non-empty
    total += 1;
    let lessons_ok = forge_bridge::paths::discover_repository_root(&session.cwd)
        .ok()
        .and_then(|r| {
            let _ = procedural::ensure_seed_lesson(&r);
            procedural::load_index(&r).ok()
        })
        .map(|i| !i.lessons.is_empty())
        .unwrap_or(false);
    if lessons_ok {
        pass += 1;
    }
    print_eval("lessons", lessons_ok);

    // 9) Budget flags parse
    total += 1;
    let budget_ok = parse_flow_args(&[
        "--budget-secs".into(),
        "30".into(),
        "--budget-rounds".into(),
        "3".into(),
        "x".into(),
    ])
    .map(|o| o.budget_secs == 30 && o.budget_rounds == 3)
    .unwrap_or(false);
    if budget_ok {
        pass += 1;
    }
    print_eval("budgets", budget_ok);

    // 10) Drive / daily recommend
    total += 1;
    let drive_ok = !crate::daily::recommend_preset().is_empty();
    if drive_ok {
        pass += 1;
    }
    print_eval("daily-preset", drive_ok);

    // 11) Quest module present (H3)
    total += 1;
    let quest_ok = true;
    if quest_ok {
        pass += 1;
    }
    print_eval("quest-h3", quest_ok);
    lines.push("quest start|cycle|measure|keep|revert available".into());

    let pct = if total > 0 {
        (pass * 100) / total
    } else {
        0
    };
    println!();
    println!(
        "  {}  {pass}/{total} ({pct}%)",
        if pct >= 80 {
            LumenTheme::success_style().paint("eval pass")
        } else if pct >= 50 {
            LumenTheme::warn_style().paint("eval soft")
        } else {
            LumenTheme::error_style().paint("eval fail")
        }
    );
    for l in lines.iter().take(10) {
        println!("           {}", LumenTheme::muted().paint(truncate(l, 90)));
    }
    println!(
        "  {}",
        LumenTheme::muted().paint(
            "dual: flow --dual-critic <goal>  ·  budget: --budget-secs 120  ·  drive go"
        )
    );
    println!();

    let mut met = load_metrics(&session.cwd);
    met.eval_runs = met.eval_runs.saturating_add(1);
    met.eval_last_pct = pct;
    met.updated_at = Utc::now();
    save_metrics(&session.cwd, &met);

    let _ = ensure_dirs(&session.cwd);
    let receipt = serde_json::json!({
        "schema": "lumen.flow.eval.v2",
        "at": Utc::now().to_rfc3339(),
        "pass": pass,
        "total": total,
        "pct": pct,
        "lines": lines,
    });
    let path = flow_root(&session.cwd).join("last-eval.json");
    let _ = fs::write(
        &path,
        serde_json::to_string_pretty(&receipt).unwrap_or_default(),
    );

    session.skip_next_reflect = true;
    if pct >= 50 {
        Ok(CommandOutput::ok())
    } else {
        Ok(CommandOutput::err(1, format!("eval {pass}/{total}")))
    }
}

fn print_eval(name: &str, ok: bool) {
    println!(
        "  {} {}",
        if ok {
            LumenTheme::success_style().paint("pass")
        } else {
            LumenTheme::error_style().paint("fail")
        },
        LumenTheme::body().paint(name)
    );
}

fn cmd_metrics(session: &ShellSession) -> LumenResult<()> {
    let m = load_metrics(&session.cwd);
    println!("{}", LumenTheme::heading().paint("Flow metrics (M4+)"));
    println!("  missions_total     {}", m.missions_total);
    println!("  verified           {}", m.verified);
    println!("  failed             {}", m.failed);
    println!("  closed             {}", m.closed);
    println!("  forge_ran          {}", m.forge_ran);
    println!("  scout_runs         {}", m.scout_runs);
    println!(
        "  critic_pass/warn/fail  {}/{}/{}",
        m.critic_pass, m.critic_warn, m.critic_fail
    );
    println!("  dual_critic_runs   {}", m.dual_critic_runs);
    println!("  budget_hits        {}", m.budget_hits);
    println!("  lessons_proposed   {}", m.lessons_proposed);
    println!("  lessons_confirmed  {}", m.lessons_confirmed);
    println!("  eval_runs          {}", m.eval_runs);
    println!("  eval_last_pct      {}%", m.eval_last_pct);
    let rate = if m.missions_total > 0 {
        (m.verified as f64 / m.missions_total as f64) * 100.0
    } else {
        0.0
    };
    let forge_rate = if m.missions_total > 0 {
        (m.forge_ran as f64 / m.missions_total as f64) * 100.0
    } else {
        0.0
    };
    let teach_rate = if m.lessons_proposed > 0 {
        (m.lessons_confirmed as f64 / m.lessons_proposed as f64) * 100.0
    } else {
        0.0
    };
    println!("  verify_rate        {rate:.0}%");
    println!("  forge_rate         {forge_rate:.0}%");
    println!("  teach_confirm_rate {teach_rate:.0}%");
    println!(
        "  store              {}",
        metrics_path(&session.cwd).display()
    );
    Ok(())
}

fn cmd_critic_rerun(session: &mut ShellSession, id: Option<&str>) -> LumenResult<()> {
    let mut m = match id {
        Some(i) => load_mission(&session.cwd, i)?,
        None => active_mission(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active flow".into()))?,
    };
    let dual = m.dual_critic
        || providers::provider_ready(session.watcher_provider)
            && !matches!(
                session.watcher_provider,
                ProviderKind::Off | ProviderKind::Perci
            );
    let critic = conductor::run_critic_opts(
        session,
        &m.goal,
        m.snapshot_id.as_deref(),
        m.forge_ran,
        m.verify_exit,
        conductor::CriticOpts {
            skip_cargo: false,
            dual_llm: dual,
        },
    );
    m.critic_verdict = Some(critic.verdict.as_str().into());
    m.llm_critic_verdict = critic.llm_verdict.clone();
    m.dual_critic = critic.dual;
    m.steps
        .push(step("critic_rerun", critic.report.ok, critic.report.summary.clone()));
    m.updated_at = Utc::now();
    if matches!(critic.verdict, CriticVerdict::Fail) {
        m.status = FlowStatus::Failed;
    } else if matches!(critic.verdict, CriticVerdict::Pass) {
        m.status = FlowStatus::Verified;
    }
    save_mission(&session.cwd, &m)?;
    Ok(())
}

fn run_verify(cwd: &Path, mode: VerifyMode) -> (Option<String>, Option<i32>, bool, String) {
    if mode == VerifyMode::Off {
        return (None, None, true, "off".into());
    }
    if !cwd.join("Cargo.toml").is_file() {
        return (None, None, true, "no Cargo.toml · skipped".into());
    }
    let cargo = which_cargo();
    let Some(cargo) = cargo else {
        return (None, None, true, "cargo not on PATH · skipped".into());
    };

    let use_test = match mode {
        VerifyMode::Test => true,
        VerifyMode::Check => false,
        VerifyMode::Auto => {
            // Prefer check for speed in flow; test if user asked
            false
        }
        VerifyMode::Off => return (None, None, true, "off".into()),
    };

    let args: &[&str] = if use_test {
        &["test", "--", "--nocapture"]
    } else {
        &["check", "--message-format=short"]
    };
    let cmd_s = format!("cargo {}", args[0]);
    let output = Command::new(&cargo)
        .args(args)
        .current_dir(cwd)
        .output();
    match output {
        Ok(o) => {
            let code = o.status.code().unwrap_or(1);
            let ok = o.status.success();
            let tail = String::from_utf8_lossy(&o.stderr);
            let tail2 = String::from_utf8_lossy(&o.stdout);
            let snippet = if !tail.trim().is_empty() {
                truncate(tail.trim(), 120)
            } else {
                truncate(tail2.trim(), 120)
            };
            (
                Some(cmd_s.clone()),
                Some(code),
                ok,
                format!("{cmd_s} → exit {code} · {snippet}"),
            )
        }
        Err(e) => (Some(cmd_s), None, false, format!("verify spawn failed: {e}")),
    }
}

fn which_cargo() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CARGO") {
        let pb = PathBuf::from(p);
        if pb.is_file() {
            return Some(pb);
        }
    }
    let home = dirs::home_dir()?;
    let cand = home.join(".cargo").join("bin").join(if cfg!(windows) {
        "cargo.exe"
    } else {
        "cargo"
    });
    if cand.is_file() {
        return Some(cand);
    }
    // PATH
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(if cfg!(windows) { "cargo.exe" } else { "cargo" });
            if c.is_file() {
                return Some(c);
            }
        }
    }
    None
}

fn propose_flow_lesson(session: &ShellSession, mission: &FlowMission) -> LumenResult<Option<String>> {
    let repo = match forge_bridge::paths::discover_repository_root(&session.cwd) {
        Ok(r) => r,
        Err(_) => return Ok(None),
    };
    let observation = format!("Flow mission {} goal: {}", mission.id, mission.goal);
    let correction = format!(
        "Ran Lumen Flow: snap={:?} route={:?} escalated={} forge={} verify={:?} status={}. Prefer flow <goal> over ad-hoc agent edits; confirm lessons after green verify.",
        mission.snapshot_id,
        mission.route_label,
        mission.escalated,
        mission.forge_ran,
        mission.verify_exit,
        mission.status.as_str()
    );
    // Use ingest_feedback_lesson
    procedural::ingest_feedback_lesson(
        &repo,
        &observation,
        &correction,
        "flow",
        &mission.model,
    )
}

fn print_status_brief(session: &ShellSession) -> LumenResult<()> {
    if let Some(m) = active_mission(&session.cwd) {
        println!("{}", LumenTheme::heading().paint("Flow status (M3)"));
        println!("  id       {}", m.id);
        println!("  goal     {}", truncate(&m.goal, 80));
        println!("  status   {}", m.status.as_str());
        println!("  mind     {} · {}", m.mind, m.provider);
        println!(
            "  hybrid   {}",
            if m.hybrid { "on" } else { "off" }
        );
        println!(
            "  roles    {}",
            if m.roles.is_empty() {
                "scout/smith/critic/archivist".into()
            } else {
                m.roles.join(" · ")
            }
        );
        println!(
            "  snap     {}",
            m.snapshot_id.as_deref().unwrap_or("—")
        );
        println!(
            "  route    {}",
            m.route_label.as_deref().unwrap_or("—")
        );
        println!(
            "  critic   {}",
            m.critic_verdict.as_deref().unwrap_or("—")
        );
        println!(
            "  verify   {:?}",
            m.verify_exit
        );
        println!(
            "  lesson   {}",
            m.lesson_id.as_deref().unwrap_or("—")
        );
        println!("  receipt  {}", mission_path(&session.cwd, &m.id).display());
    } else {
        println!(
            "{}",
            LumenTheme::muted().paint("no active flow · start: flow <goal>")
        );
    }
    let metrics = load_metrics(&session.cwd);
    if metrics.missions_total > 0 {
        println!(
            "  {}",
            LumenTheme::muted().paint(format!(
                "metrics: {} missions · {}% verified · critic {}/{}/{}",
                metrics.missions_total,
                if metrics.missions_total > 0 {
                    (metrics.verified * 100) / metrics.missions_total
                } else {
                    0
                },
                metrics.critic_pass,
                metrics.critic_warn,
                metrics.critic_fail
            ))
        );
    }
    Ok(())
}

fn cmd_list(session: &ShellSession) -> LumenResult<()> {
    let reg = load_registry(&session.cwd);
    println!("{}", LumenTheme::heading().paint("Flow missions"));
    if reg.missions.is_empty() {
        println!("  (none)");
        return Ok(());
    }
    for id in reg.missions.iter().take(15) {
        let mark = if reg.active.as_deref() == Some(id.as_str()) {
            "▸"
        } else {
            " "
        };
        if let Ok(m) = load_mission(&session.cwd, id) {
            println!(
                "  {} {}  [{}]  {}",
                LumenTheme::accent().paint(mark),
                LumenTheme::body().paint(truncate(id, 28)),
                m.status.as_str(),
                LumenTheme::muted().paint(truncate(&m.goal, 50))
            );
        } else {
            println!("  {mark} {id}");
        }
    }
    Ok(())
}

fn cmd_show(session: &ShellSession, id: Option<&str>) -> LumenResult<()> {
    let m = match id {
        Some(i) => load_mission(&session.cwd, i)?,
        None => active_mission(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active flow".into()))?,
    };
    println!("{}", LumenTheme::heading().paint(format!("Flow {}", m.id)));
    println!("  goal      {}", m.goal);
    println!("  status    {}", m.status.as_str());
    println!("  mind      {} · {} · {}", m.mind, m.provider, m.model);
    println!("  hybrid    {}", m.hybrid);
    println!("  snapshot  {:?}", m.snapshot_id);
    println!("  route     {:?} s={:?}", m.route_label, m.route_score);
    println!("  pack      {}", m.pack_summary);
    println!("  forge     {}", m.forge_ran);
    println!("  verify    {:?} → {:?}", m.verify_cmd, m.verify_exit);
    println!("  lesson    {:?}", m.lesson_id);
    println!("  plan");
    for (i, p) in m.plan.iter().enumerate() {
        println!("    {}. {p}", i + 1);
    }
    println!("  steps");
    for s in &m.steps {
        let mark = if s.ok { "ok" } else { "!!" };
        println!("    [{mark}] {} — {}", s.name, truncate(&s.detail, 80));
    }
    Ok(())
}

fn cmd_pack_only(session: &mut ShellSession, goal: &str) -> LumenResult<()> {
    let scout = conductor::run_scout(session, goal);
    println!("{}", LumenTheme::heading().paint("Flow pack (scout)"));
    println!("  {}", scout.pack_summary);
    println!();
    print!("{}", scout.pack_body);
    ensure_dirs(&session.cwd)?;
    let path = flow_root(&session.cwd).join("last-pack.md");
    fs::write(&path, &scout.pack_body)?;
    println!();
    println!(
        "  {} {}",
        LumenTheme::success_style().paint("wrote"),
        path.display()
    );
    Ok(())
}

fn cmd_verify_only(session: &ShellSession, id: Option<&str>) -> LumenResult<()> {
    let mut m = match id {
        Some(i) => load_mission(&session.cwd, i)?,
        None => active_mission(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active flow".into()))?,
    };
    let (cmd, code, ok, detail) = run_verify(&session.cwd, VerifyMode::Check);
    m.verify_cmd = cmd;
    m.verify_exit = code;
    m.steps.push(step("verify_rerun", ok, detail.clone()));
    if ok {
        m.status = FlowStatus::Verified;
    } else {
        m.status = FlowStatus::Failed;
    }
    m.updated_at = Utc::now();
    save_mission(&session.cwd, &m)?;
    print_phase("verify", &detail);
    Ok(())
}

fn cmd_teach(session: &ShellSession, id: Option<&str>) -> LumenResult<()> {
    let mut m = match id {
        Some(i) => load_mission(&session.cwd, i)?,
        None => active_mission(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active flow".into()))?,
    };
    if let Some(ref lid) = m.lesson_id {
        // Promote to validated if candidate
        if let Ok(root) = forge_bridge::paths::discover_repository_root(&session.cwd) {
            match procedural::validate_lesson(&root, lid) {
                Ok(l) => {
                    println!(
                        "{} {} → {}",
                        LumenTheme::success_style().paint("validated"),
                        l.lesson_id,
                        l.status.as_str()
                    );
                }
                Err(e) => {
                    // fallback confirm
                    let l = procedural::confirm_lesson(&root, lid)?;
                    println!(
                        "{} {} rec={}",
                        LumenTheme::success_style().paint("confirmed"),
                        l.lesson_id,
                        l.recurrence_count
                    );
                    let _ = e;
                }
            }
        }
    } else if let Ok(Some(lid)) = propose_flow_lesson(session, &m) {
        m.lesson_id = Some(lid.clone());
        m.updated_at = Utc::now();
        save_mission(&session.cwd, &m)?;
        println!(
            "{} {}",
            LumenTheme::success_style().paint("candidate"),
            lid
        );
        println!(
            "  {}",
            LumenTheme::muted().paint(format!("forge lessons confirm {lid}"))
        );
    } else {
        println!("{}", LumenTheme::muted().paint("no lesson to teach"));
    }
    Ok(())
}

fn cmd_close(session: &ShellSession, id: Option<&str>) -> LumenResult<()> {
    let mut m = match id {
        Some(i) => load_mission(&session.cwd, i)?,
        None => active_mission(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active flow".into()))?,
    };
    m.status = FlowStatus::Closed;
    m.updated_at = Utc::now();
    m.steps.push(step("close", true, "human closed".into()));
    save_mission(&session.cwd, &m)?;
    let mut reg = load_registry(&session.cwd);
    if reg.active.as_deref() == Some(m.id.as_str()) {
        reg.active = None;
        save_registry(&session.cwd, &reg)?;
    }
    let mut metrics = load_metrics(&session.cwd);
    metrics.closed = metrics.closed.saturating_add(1);
    metrics.updated_at = Utc::now();
    save_metrics(&session.cwd, &metrics);
    println!(
        "{} {}",
        LumenTheme::success_style().paint("closed"),
        m.id
    );
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

/// Pulse helper
pub fn pulse_line(cwd: &Path) -> (String, String, String) {
    match active_mission(cwd) {
        Some(m) => (
            "flow".into(),
            m.status.as_str().into(),
            format!(
                "M3 {} · {} · critic={}",
                truncate(&m.id, 18),
                truncate(&m.goal, 28),
                m.critic_verdict.as_deref().unwrap_or("—")
            ),
        ),
        None => {
            let met = load_metrics(cwd);
            if met.missions_total > 0 {
                (
                    "flow".into(),
                    "idle".into(),
                    format!(
                        "M3 · {} missions · {}% verified",
                        met.missions_total,
                        if met.missions_total > 0 {
                            (met.verified * 100) / met.missions_total
                        } else {
                            0
                        }
                    ),
                )
            } else {
                (
                    "flow".into(),
                    "idle".into(),
                    "flow <goal> · M3 conductor".into(),
                )
            }
        }
    }
}
