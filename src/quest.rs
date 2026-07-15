//! H3 Quests — multi-day self-directed research loops.
//!
//! ```text
//! goal + success criteria
//!    → hypothesis
//!    → experiment (flow cycle + snapshot)
//!    → measure (criteria)
//!    → decide keep | revert
//!    → curriculum (archivist)
//! ```
//!
//! Not AGI. Long-horizon *lab* work under budgets, evidence, and human authority.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::conductor::{self, CriticVerdict};
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;
use crate::procedural;
use crate::shell::ShellSession;
use crate::snapshot::SnapshotStore;
use crate::theme::LumenTheme;

pub const QUEST_SCHEMA: &str = "lumen.quest.v1";
pub const REGISTRY_SCHEMA: &str = "lumen.quest.registry.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestStatus {
    Active,
    Paused,
    Success,
    Failed,
    Expired,
}

impl QuestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Success => "success",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CriterionKind {
    CargoCheck,
    CargoTest,
    FileExists,
    EvalPctGte,
    ShellExit,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuccessCriterion {
    pub kind: CriterionKind,
    /// Display name
    pub name: String,
    /// For shell / cargo extra args or file path
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub expect_exit: i32,
    #[serde(default)]
    pub min_value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriterionResult {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hypothesis {
    pub id: String,
    pub text: String,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub tested: bool,
    #[serde(default)]
    pub supported: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpDecision {
    Pending,
    Keep,
    Revert,
    Abort,
}

impl ExpDecision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Keep => "keep",
            Self::Revert => "revert",
            Self::Abort => "abort",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Experiment {
    pub id: String,
    pub hypothesis_id: Option<String>,
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub snapshot_before: Option<String>,
    pub snapshot_after: Option<String>,
    pub flow_id: Option<String>,
    pub measure: Vec<CriterionResult>,
    pub score: f64,
    pub critic_verdict: Option<String>,
    pub decision: ExpDecision,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestBudget {
    pub max_days: u32,
    pub max_experiments: u32,
    pub max_secs_per_experiment: u64,
    pub max_total_secs: u64,
    #[serde(default)]
    pub used_experiments: u32,
    #[serde(default)]
    pub used_total_secs: u64,
}

impl Default for QuestBudget {
    fn default() -> Self {
        Self {
            max_days: 3,
            max_experiments: 10,
            max_secs_per_experiment: 600,
            max_total_secs: 3600,
            used_experiments: 0,
            used_total_secs: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quest {
    pub schema: String,
    pub id: String,
    pub goal: String,
    pub status: QuestStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deadline: DateTime<Utc>,
    pub success_criteria: Vec<SuccessCriterion>,
    pub hypotheses: Vec<Hypothesis>,
    pub experiments: Vec<Experiment>,
    pub budget: QuestBudget,
    /// 0.0–1.0 fraction of criteria last passed
    #[serde(default)]
    pub best_score: f64,
    #[serde(default)]
    pub last_score: f64,
    #[serde(default)]
    pub curriculum_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct QuestRegistry {
    pub schema: String,
    pub active: Option<String>,
    pub quests: Vec<String>,
    pub updated_at: Option<DateTime<Utc>>,
}

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(QuestCmd));
}

struct QuestCmd;

impl LumenCommand for QuestCmd {
    fn name(&self) -> &str {
        "quest"
    }
    fn aliases(&self) -> &[&str] {
        &["research", "lab", "horizon"]
    }
    fn summary(&self) -> &str {
        "H3 research quests — multi-day hypothesis→experiment→measure→keep/revert"
    }
    fn help(&self) -> &str {
        "quest start <goal> [--days N] [--max-exp N] [--success cargo_check|cargo_test|eval_80|file:PATH]\n\
         quest status | list | show [id]\n\
         quest hypothesis <text>     log a falsifiable hypothesis\n\
         quest cycle [note…]         full experiment cycle (snap→flow→measure→decide)\n\
         quest cycle --smith [--yolo] [--dual] [note…]  allow forge smith in cycle\n\
         quest measure               re-score success criteria\n\
         quest keep | revert         decide on last experiment\n\
         quest pause | resume | close [id]\n\
         quest curriculum            distill confirmed lessons from quest\n\
         quest help\n\
         \n\
         H3 = long-horizon lab loops under budgets. Not AGI."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!("{}", self.help());
            print_status(session)?;
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "start" | "new" => cmd_start(session, &args[1..]),
            "status" | "st" => {
                print_status(session)?;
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
            "hypothesis" | "h" | "hyp" => {
                let text = args[1..].join(" ");
                if text.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "quest hypothesis <text>"));
                }
                cmd_hypothesis(session, text.trim())
            }
            "cycle" | "step" | "experiment" | "exp" => cmd_cycle(session, &args[1..]),
            "measure" | "score" => cmd_measure(session),
            "keep" => cmd_decide(session, ExpDecision::Keep),
            "revert" | "rollback" => cmd_decide(session, ExpDecision::Revert),
            "pause" => cmd_set_status(session, QuestStatus::Paused),
            "resume" => cmd_set_status(session, QuestStatus::Active),
            "close" | "done" => {
                let id = args.get(1).map(|s| s.as_str());
                cmd_close(session, id)
            }
            "curriculum" | "distill" => cmd_curriculum(session),
            other => Ok(CommandOutput::err(
                1,
                format!("unknown quest subcommand: {other} — see quest help"),
            )),
        }
    }
}

// ── storage ──────────────────────────────────────────────────────────

fn quest_root(cwd: &Path) -> PathBuf {
    cwd.join(".lumen").join("quests")
}

fn quests_dir(cwd: &Path) -> PathBuf {
    quest_root(cwd).join("items")
}

fn registry_path(cwd: &Path) -> PathBuf {
    quest_root(cwd).join("registry.json")
}

fn ensure_dirs(cwd: &Path) -> LumenResult<()> {
    fs::create_dir_all(quests_dir(cwd))?;
    Ok(())
}

fn quest_path(cwd: &Path, id: &str) -> PathBuf {
    quests_dir(cwd).join(format!("{id}.json"))
}

fn load_registry(cwd: &Path) -> QuestRegistry {
    let path = registry_path(cwd);
    if !path.is_file() {
        return QuestRegistry {
            schema: REGISTRY_SCHEMA.into(),
            active: None,
            quests: Vec::new(),
            updated_at: None,
        };
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|r| serde_json::from_str(&r).ok())
        .unwrap_or_else(|| QuestRegistry {
            schema: REGISTRY_SCHEMA.into(),
            active: None,
            quests: Vec::new(),
            updated_at: None,
        })
}

fn save_registry(cwd: &Path, reg: &QuestRegistry) -> LumenResult<()> {
    ensure_dirs(cwd)?;
    let raw = serde_json::to_string_pretty(reg)
        .map_err(|e| LumenError::Other(format!("quest registry: {e}")))?;
    fs::write(registry_path(cwd), raw)?;
    Ok(())
}

fn save_quest(cwd: &Path, q: &Quest) -> LumenResult<()> {
    ensure_dirs(cwd)?;
    let raw = serde_json::to_string_pretty(q)
        .map_err(|e| LumenError::Other(format!("quest encode: {e}")))?;
    fs::write(quest_path(cwd, &q.id), raw)?;
    let mut reg = load_registry(cwd);
    if !reg.quests.iter().any(|x| x == &q.id) {
        reg.quests.insert(0, q.id.clone());
    }
    if reg.quests.len() > 50 {
        reg.quests.truncate(50);
    }
    reg.active = Some(q.id.clone());
    reg.schema = REGISTRY_SCHEMA.into();
    reg.updated_at = Some(Utc::now());
    save_registry(cwd, &reg)?;
    Ok(())
}

fn load_quest(cwd: &Path, id: &str) -> LumenResult<Quest> {
    let path = quest_path(cwd, id);
    if path.is_file() {
        let raw = fs::read_to_string(path)?;
        return serde_json::from_str(&raw)
            .map_err(|e| LumenError::Other(format!("quest parse: {e}")));
    }
    // prefix match
    let dir = quests_dir(cwd);
    if dir.is_dir() {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(id) && name.ends_with(".json") {
                    let raw = fs::read_to_string(e.path())?;
                    return serde_json::from_str(&raw)
                        .map_err(|err| LumenError::Other(format!("quest parse: {err}")));
                }
            }
        }
    }
    Err(LumenError::Other(format!("quest not found: {id}")))
}

fn active_quest(cwd: &Path) -> Option<Quest> {
    let reg = load_registry(cwd);
    reg.active.as_ref().and_then(|id| load_quest(cwd, id).ok())
}

fn require_active(cwd: &Path) -> LumenResult<Quest> {
    let mut q = active_quest(cwd).ok_or_else(|| {
        LumenError::Other("no active quest — quest start <goal>".into())
    })?;
    refresh_expiry(&mut q);
    if matches!(q.status, QuestStatus::Expired) {
        let _ = save_quest(cwd, &q);
        return Err(LumenError::Other(format!(
            "quest {} expired — quest close or start new",
            q.id
        )));
    }
    if matches!(q.status, QuestStatus::Paused) {
        return Err(LumenError::Other(
            "quest paused — quest resume".into(),
        ));
    }
    // Success/failed block mutation cycles; still allow measure/keep/curriculum via own paths.
    if matches!(q.status, QuestStatus::Success | QuestStatus::Failed) {
        return Err(LumenError::Other(format!(
            "quest already {} — quest show | curriculum | close | start new",
            q.status.as_str()
        )));
    }
    Ok(q)
}

fn load_active_any(cwd: &Path) -> LumenResult<Quest> {
    let mut q = active_quest(cwd).ok_or_else(|| {
        LumenError::Other("no active quest — quest start <goal>".into())
    })?;
    refresh_expiry(&mut q);
    Ok(q)
}

fn refresh_expiry(q: &mut Quest) {
    if matches!(q.status, QuestStatus::Active | QuestStatus::Paused) && Utc::now() > q.deadline {
        q.status = QuestStatus::Expired;
        q.updated_at = Utc::now();
    }
}

// ── start ────────────────────────────────────────────────────────────

fn cmd_start(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let mut days = 3u32;
    let mut max_exp = 10u32;
    let mut max_secs_exp = 600u64;
    let mut max_total = 3600u64;
    let mut success_flags: Vec<String> = Vec::new();
    let mut goal_parts = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--days" => {
                i += 1;
                days = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| LumenError::InvalidArgs("--days N".into()))?;
            }
            "--max-exp" | "--max-experiments" => {
                i += 1;
                max_exp = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| LumenError::InvalidArgs("--max-exp N".into()))?;
            }
            "--secs-per" => {
                i += 1;
                max_secs_exp = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| LumenError::InvalidArgs("--secs-per N".into()))?;
            }
            "--total-secs" => {
                i += 1;
                max_total = args
                    .get(i)
                    .and_then(|s| s.parse().ok())
                    .ok_or_else(|| LumenError::InvalidArgs("--total-secs N".into()))?;
            }
            "--success" => {
                i += 1;
                let s = args
                    .get(i)
                    .ok_or_else(|| LumenError::InvalidArgs("--success <spec>".into()))?;
                success_flags.push(s.clone());
            }
            s if s.starts_with('-') => {
                return Ok(CommandOutput::err(1, format!("unknown flag {s}")));
            }
            _ => goal_parts.push(args[i].clone()),
        }
        i += 1;
    }
    let goal = goal_parts.join(" ");
    if goal.trim().is_empty() {
        return Ok(CommandOutput::err(
            1,
            "quest start <goal> [--days 3] [--success cargo_check]",
        ));
    }

    let mut criteria = Vec::new();
    if success_flags.is_empty() {
        // Smart defaults for rust workspaces
        if session.cwd.join("Cargo.toml").is_file() {
            criteria.push(SuccessCriterion {
                kind: CriterionKind::CargoCheck,
                name: "cargo_check".into(),
                target: String::new(),
                expect_exit: 0,
                min_value: 0.0,
            });
        }
        criteria.push(SuccessCriterion {
            kind: CriterionKind::EvalPctGte,
            name: "flow_eval_gte_80".into(),
            target: String::new(),
            expect_exit: 0,
            min_value: 80.0,
        });
    } else {
        for f in &success_flags {
            criteria.push(parse_success_spec(f)?);
        }
    }

    let now = Utc::now();
    let id = format!(
        "quest-{}-{}",
        now.format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let q = Quest {
        schema: QUEST_SCHEMA.into(),
        id: id.clone(),
        goal: goal.trim().into(),
        status: QuestStatus::Active,
        created_at: now,
        updated_at: now,
        deadline: now + Duration::days(days as i64),
        success_criteria: criteria,
        hypotheses: Vec::new(),
        experiments: Vec::new(),
        budget: QuestBudget {
            max_days: days,
            max_experiments: max_exp,
            max_secs_per_experiment: max_secs_exp,
            max_total_secs: max_total,
            used_experiments: 0,
            used_total_secs: 0,
        },
        best_score: 0.0,
        last_score: 0.0,
        curriculum_notes: Vec::new(),
    };
    save_quest(&session.cwd, &q)?;

    // Open lab agents
    session.agents.record("quest", Some(q.goal.clone()), Some("start".into()));
    session.agents.set_context(
        "quest",
        "H3 research quest: hypothesis→experiment→measure→keep/revert under budgets.",
    );

    println!();
    println!(
        "{} {}",
        LumenTheme::heading().paint("◈ Quest H3"),
        LumenTheme::muted().paint("research loop started")
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("id      "),
        LumenTheme::body().paint(&q.id)
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("goal    "),
        LumenTheme::body().paint(&q.goal)
    );
    println!(
        "  {} {} days · deadline {}",
        LumenTheme::muted().paint("budget  "),
        q.budget.max_days,
        q.deadline.format("%Y-%m-%d %H:%M UTC")
    );
    println!(
        "  {} {} exp · {}s/exp · {}s total",
        LumenTheme::muted().paint("limits  "),
        q.budget.max_experiments,
        q.budget.max_secs_per_experiment,
        q.budget.max_total_secs
    );
    println!("  {}", LumenTheme::muted().paint("success "));
    for c in &q.success_criteria {
        println!(
            "           · {} ({:?})",
            c.name,
            c.kind
        );
    }
    println!(
        "  {}",
        LumenTheme::aloe_style().paint(
            "next: quest hypothesis <claim>  ·  quest cycle  ·  quest measure"
        )
    );
    println!();
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

fn parse_success_spec(s: &str) -> LumenResult<SuccessCriterion> {
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if lower == "cargo_check" || lower == "check" {
        return Ok(SuccessCriterion {
            kind: CriterionKind::CargoCheck,
            name: "cargo_check".into(),
            target: String::new(),
            expect_exit: 0,
            min_value: 0.0,
        });
    }
    if lower == "cargo_test" || lower == "test" {
        return Ok(SuccessCriterion {
            kind: CriterionKind::CargoTest,
            name: "cargo_test".into(),
            target: String::new(),
            expect_exit: 0,
            min_value: 0.0,
        });
    }
    if lower.starts_with("eval_") || lower.starts_with("eval") {
        let n = lower
            .trim_start_matches("eval_")
            .trim_start_matches("eval")
            .trim_start_matches('_')
            .parse::<f64>()
            .unwrap_or(80.0);
        return Ok(SuccessCriterion {
            kind: CriterionKind::EvalPctGte,
            name: format!("eval_gte_{n}"),
            target: String::new(),
            expect_exit: 0,
            min_value: n,
        });
    }
    if let Some(path) = s.strip_prefix("file:") {
        return Ok(SuccessCriterion {
            kind: CriterionKind::FileExists,
            name: format!("file:{path}"),
            target: path.into(),
            expect_exit: 0,
            min_value: 0.0,
        });
    }
    if let Some(cmd) = s.strip_prefix("shell:") {
        return Ok(SuccessCriterion {
            kind: CriterionKind::ShellExit,
            name: format!("shell:{}", truncate(cmd, 40)),
            target: cmd.into(),
            expect_exit: 0,
            min_value: 0.0,
        });
    }
    Ok(SuccessCriterion {
        kind: CriterionKind::Custom,
        name: s.into(),
        target: s.into(),
        expect_exit: 0,
        min_value: 0.0,
    })
}

// ── hypothesis ───────────────────────────────────────────────────────

fn cmd_hypothesis(session: &mut ShellSession, text: &str) -> LumenResult<CommandOutput> {
    let mut q = require_active(&session.cwd)?;
    let id = format!("hyp-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    q.hypotheses.push(Hypothesis {
        id: id.clone(),
        text: text.into(),
        created_at: Utc::now(),
        tested: false,
        supported: None,
    });
    q.updated_at = Utc::now();
    save_quest(&session.cwd, &q)?;
    session.agents.record("quest", Some(text.into()), Some("hypothesis".into()));
    println!(
        "{} {}  {}",
        LumenTheme::success_style().paint("hypothesis"),
        LumenTheme::muted().paint(&id),
        LumenTheme::body().paint(text)
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("next: quest cycle  — run an experiment against it")
    );
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

// ── measure ──────────────────────────────────────────────────────────

fn measure_criteria(cwd: &Path, criteria: &[SuccessCriterion]) -> (Vec<CriterionResult>, f64) {
    let mut results = Vec::new();
    let mut ok_n = 0usize;
    for c in criteria {
        let (ok, detail) = eval_criterion(cwd, c);
        if ok {
            ok_n += 1;
        }
        results.push(CriterionResult {
            name: c.name.clone(),
            ok,
            detail,
        });
    }
    let score = if criteria.is_empty() {
        0.0
    } else {
        ok_n as f64 / criteria.len() as f64
    };
    (results, score)
}

fn eval_criterion(cwd: &Path, c: &SuccessCriterion) -> (bool, String) {
    match c.kind {
        CriterionKind::CargoCheck => {
            if !cwd.join("Cargo.toml").is_file() {
                return (true, "no Cargo.toml · skipped as ok".into());
            }
            match run_cargo(cwd, &["check", "--message-format=short"]) {
                Some(0) => (true, "cargo check exit 0".into()),
                Some(code) => (false, format!("cargo check exit {code}")),
                None => (false, "cargo check unavailable".into()),
            }
        }
        CriterionKind::CargoTest => {
            if !cwd.join("Cargo.toml").is_file() {
                return (true, "no Cargo.toml · skipped as ok".into());
            }
            match run_cargo(cwd, &["test", "--", "--quiet"]) {
                Some(0) => (true, "cargo test exit 0".into()),
                Some(code) => (false, format!("cargo test exit {code}")),
                None => (false, "cargo test unavailable".into()),
            }
        }
        CriterionKind::FileExists => {
            let p = cwd.join(&c.target);
            if p.exists() {
                (true, format!("exists {}", c.target))
            } else {
                (false, format!("missing {}", c.target))
            }
        }
        CriterionKind::EvalPctGte => {
            let path = cwd.join(".lumen").join("flow").join("metrics.json");
            if !path.is_file() {
                return (false, "no flow metrics yet — run flow eval".into());
            }
            let pct = fs::read_to_string(path)
                .ok()
                .and_then(|r| serde_json::from_str::<serde_json::Value>(&r).ok())
                .and_then(|v| v.get("eval_last_pct").and_then(|x| x.as_u64()))
                .unwrap_or(0) as f64;
            let ok = pct >= c.min_value;
            (
                ok,
                format!("eval_last_pct={pct} need>={}", c.min_value),
            )
        }
        CriterionKind::ShellExit => {
            // Restricted: only allow cargo/git/lumen-ish single program
            let parts: Vec<&str> = c.target.split_whitespace().collect();
            if parts.is_empty() {
                return (false, "empty shell criterion".into());
            }
            let prog = parts[0];
            if !matches!(prog, "cargo" | "git" | "rustc") {
                return (
                    false,
                    format!("shell criterion blocked for safety: {prog}"),
                );
            }
            let status = Command::new(prog)
                .args(&parts[1..])
                .current_dir(cwd)
                .status();
            match status {
                Ok(s) if s.code() == Some(c.expect_exit) => {
                    (true, format!("{prog} exit {}", c.expect_exit))
                }
                Ok(s) => (false, format!("{prog} exit {:?}", s.code())),
                Err(e) => (false, format!("{prog} error: {e}")),
            }
        }
        CriterionKind::Custom => (false, format!("custom criterion unmet: {}", c.name)),
    }
}

fn run_cargo(cwd: &Path, args: &[&str]) -> Option<i32> {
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
        .args(args)
        .current_dir(cwd)
        .output()
        .ok()
        .map(|o| o.status.code().unwrap_or(1))
}

fn cmd_measure(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let mut q = load_active_any(&session.cwd)?;
    if matches!(q.status, QuestStatus::Expired) {
        return Ok(CommandOutput::err(1, "quest expired"));
    }
    let (results, score) = measure_criteria(&session.cwd, &q.success_criteria);
    q.last_score = score;
    if score > q.best_score {
        q.best_score = score;
    }
    q.updated_at = Utc::now();
    if (score - 1.0).abs() < f64::EPSILON && matches!(q.status, QuestStatus::Active | QuestStatus::Paused) {
        q.status = QuestStatus::Success;
    }
    save_quest(&session.cwd, &q)?;
    print_measure(&results, score, q.status);
    if matches!(q.status, QuestStatus::Success) {
        println!(
            "  {}",
            LumenTheme::success_style().paint("quest SUCCESS — all criteria met")
        );
    }
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

fn print_measure(results: &[CriterionResult], score: f64, status: QuestStatus) {
    println!("{}", LumenTheme::heading().paint("Quest measure"));
    for r in results {
        println!(
            "  {} {}  {}",
            if r.ok {
                LumenTheme::success_style().paint("pass")
            } else {
                LumenTheme::error_style().paint("fail")
            },
            LumenTheme::body().paint(&r.name),
            LumenTheme::muted().paint(&r.detail)
        );
    }
    println!(
        "  {} {:.0}%  status={}",
        LumenTheme::accent().paint("score"),
        score * 100.0,
        status.as_str()
    );
}

// ── cycle ────────────────────────────────────────────────────────────

fn cmd_cycle(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let mut smith = false;
    let mut yolo = false;
    let mut dual = true; // H4 default dual critic on quests
    let mut note_parts = Vec::new();
    for a in args {
        match a.as_str() {
            "--smith" | "--forge" => smith = true,
            "--yolo" => {
                yolo = true;
                smith = true;
            }
            "--dual" | "--dual-critic" => dual = true,
            "--no-dual" => dual = false,
            s if s.starts_with('-') => {
                return Ok(CommandOutput::err(1, format!("unknown cycle flag: {s}")));
            }
            _ => note_parts.push(a.clone()),
        }
    }
    let note = note_parts.join(" ");

    let mut q = require_active(&session.cwd)?;
    // Budget gates
    if q.budget.used_experiments >= q.budget.max_experiments {
        return Ok(CommandOutput::err(
            1,
            format!(
                "experiment budget exhausted ({}/{})",
                q.budget.used_experiments, q.budget.max_experiments
            ),
        ));
    }
    if q.budget.used_total_secs >= q.budget.max_total_secs {
        return Ok(CommandOutput::err(
            1,
            format!(
                "time budget exhausted ({}s / {}s)",
                q.budget.used_total_secs, q.budget.max_total_secs
            ),
        ));
    }

    let t0 = Instant::now();
    let exp_id = format!("exp-{}", &uuid::Uuid::new_v4().to_string()[..8]);
    println!();
    println!(
        "{} {} · {}",
        LumenTheme::heading().paint("◈ Quest cycle"),
        LumenTheme::muted().paint(&exp_id),
        LumenTheme::body().paint(if note.is_empty() { &q.goal } else { note.as_str() })
    );
    if smith {
        println!(
            "  {} smith={} dual={}",
            LumenTheme::warn_style().paint("H4"),
            if yolo { "yolo" } else { "ask" },
            dual
        );
    }

    // Pick latest untested hypothesis if any
    let hyp_id = q
        .hypotheses
        .iter()
        .rev()
        .find(|h| !h.tested)
        .map(|h| h.id.clone());

    // 1) Snapshot before
    let store = SnapshotStore::for_workspace(&session.cwd);
    let snap_before = match store.create(
        &session.cwd,
        &format!("quest-{}", &exp_id[4..]),
        &format!("quest {} experiment {}", q.id, exp_id),
        None,
    ) {
        Ok(m) => {
            println!(
                "  {} {}",
                LumenTheme::accent().paint("snap    "),
                LumenTheme::body().paint(&m.id)
            );
            Some(m.id)
        }
        Err(e) => {
            println!(
                "  {} {}",
                LumenTheme::warn_style().paint("snap    "),
                e
            );
            None
        }
    };

    // 2) Scout + light flow-shaped experiment (no smith by default — safe H3 loop)
    //    Use conductor scout + optional skip-forge flow via process_line
    let scout = conductor::run_scout(session, &q.goal);
    println!(
        "  {} {}",
        LumenTheme::accent().paint("scout   "),
        LumenTheme::muted().paint(&scout.report.summary)
    );

    // Run flow with budget; smith optional (H4)
    let flow_note = if note.is_empty() {
        format!("quest experiment for: {}", q.goal)
    } else {
        note.clone()
    };
    let secs = q.budget.max_secs_per_experiment.min(
        q.budget
            .max_total_secs
            .saturating_sub(q.budget.used_total_secs)
            .max(30),
    );
    let dual_flag = if dual { " --dual-critic" } else { "" };
    let flow_cmd = if smith {
        let yolo_flag = if yolo { " --yolo" } else { "" };
        // Allow verify so cargo check runs after smith
        format!(
            "flow{yolo_flag}{dual_flag} --budget-secs {secs} --check {}",
            shell_escape_goal(&flow_note)
        )
    } else {
        format!(
            "flow --skip-forge{dual_flag} --budget-secs {secs} --no-verify {}",
            shell_escape_goal(&flow_note)
        )
    };
    let registry = crate::commands::CommandRegistry::default();
    let _ = crate::repl::process_line(&flow_cmd, session, &registry);

    // 3) Measure
    let (results, score) = measure_criteria(&session.cwd, &q.success_criteria);
    print_measure(&results, score, q.status);

    // 4) Critic (dual if requested)
    let dual_llm = dual
        && crate::providers::provider_ready(session.watcher_provider)
        && !matches!(
            session.watcher_provider,
            crate::providers::ProviderKind::Off | crate::providers::ProviderKind::Perci
        );
    let critic = conductor::run_critic_opts(
        session,
        &q.goal,
        snap_before.as_deref(),
        smith,
        None,
        conductor::CriticOpts {
            skip_cargo: !smith,
            dual_llm,
        },
    );

    let elapsed = t0.elapsed().as_secs();
    let elapsed_ms = t0.elapsed().as_millis() as u64;

    // Auto-decision suggestion
    let auto = if score >= 1.0 && matches!(critic.verdict, CriticVerdict::Pass | CriticVerdict::Warn)
    {
        ExpDecision::Keep
    } else if score < 0.5 && snap_before.is_some() {
        ExpDecision::Pending // human must choose; suggest revert
    } else {
        ExpDecision::Pending
    };

    let mut exp = Experiment {
        id: exp_id.clone(),
        hypothesis_id: hyp_id.clone(),
        note: flow_note,
        created_at: Utc::now(),
        snapshot_before: snap_before.clone(),
        snapshot_after: None,
        flow_id: None,
        measure: results,
        score,
        critic_verdict: Some(critic.verdict.as_str().into()),
        decision: auto,
        elapsed_ms,
    };

    // Mark hypothesis tested
    if let Some(ref hid) = hyp_id {
        if let Some(h) = q.hypotheses.iter_mut().find(|h| h.id == *hid) {
            h.tested = true;
            h.supported = Some(score >= 0.8);
        }
    }

    q.budget.used_experiments = q.budget.used_experiments.saturating_add(1);
    q.budget.used_total_secs = q.budget.used_total_secs.saturating_add(elapsed);
    q.last_score = score;
    if score > q.best_score {
        q.best_score = score;
    }
    if score >= 1.0 {
        q.status = QuestStatus::Success;
        exp.decision = ExpDecision::Keep;
    }
    q.experiments.push(exp);
    q.updated_at = Utc::now();
    save_quest(&session.cwd, &q)?;

    println!();
    println!(
        "  {} exp {} · score {:.0}% · critic={} · budget {}/{} exp · {}s used",
        LumenTheme::aloe_bold().paint("cycle done"),
        exp_id,
        score * 100.0,
        critic.verdict.as_str(),
        q.budget.used_experiments,
        q.budget.max_experiments,
        q.budget.used_total_secs
    );
    if score < 1.0 {
        println!(
            "  {}",
            LumenTheme::muted().paint(
                "decide: quest keep  ·  quest revert  (restores snapshot_before)"
            )
        );
    } else {
        println!(
            "  {}",
            LumenTheme::success_style().paint("all criteria met — quest success")
        );
    }
    println!();
    session.agents.record(
        "quest",
        Some(q.goal.clone()),
        Some(format!("cycle {exp_id} score={score:.2}")),
    );
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

fn shell_escape_goal(s: &str) -> String {
    // process_line takes raw line; keep simple — strip newlines
    s.replace('\n', " ").replace('\r', " ")
}

// ── decide ───────────────────────────────────────────────────────────

fn cmd_decide(session: &mut ShellSession, decision: ExpDecision) -> LumenResult<CommandOutput> {
    let mut q = load_active_any(&session.cwd)?;
    if matches!(q.status, QuestStatus::Expired) {
        return Ok(CommandOutput::err(1, "quest expired"));
    }
    let exp = q
        .experiments
        .last_mut()
        .ok_or_else(|| LumenError::Other("no experiment yet — quest cycle".into()))?;

    if matches!(decision, ExpDecision::Revert) {
        if let Some(ref snap) = exp.snapshot_before.clone() {
            let store = SnapshotStore::for_workspace(&session.cwd);
            match store.revert(&session.cwd, snap, false) {
                Ok((m, safety)) => {
                    println!(
                        "{} {}  safety={:?}",
                        LumenTheme::warn_style().paint("reverted"),
                        m.id,
                        safety.as_ref().map(|s| s.id.as_str())
                    );
                    exp.decision = ExpDecision::Revert;
                }
                Err(e) => {
                    return Ok(CommandOutput::err(1, format!("revert failed: {e}")));
                }
            }
        } else {
            return Ok(CommandOutput::err(1, "no snapshot_before to revert"));
        }
    } else {
        exp.decision = decision;
        println!(
            "{} last experiment {}",
            LumenTheme::success_style().paint(decision.as_str()),
            exp.id
        );
    }

    // Curriculum note on keep with good score
    if matches!(decision, ExpDecision::Keep) && exp.score >= 0.8 {
        let note = format!(
            "Quest {} exp {} kept score={:.0}%: {}",
            q.id,
            exp.id,
            exp.score * 100.0,
            truncate(&q.goal, 80)
        );
        q.curriculum_notes.push(note.clone());
        if let Ok(root) = forge_bridge::paths::discover_repository_root(&session.cwd) {
            let _ = procedural::ingest_feedback_lesson(
                &root,
                &format!("Quest hypothesis test: {}", q.goal),
                &note,
                "quest",
                "h3",
            );
        }
        let _ = session.cortex.remember(
            crate::cortex_mem::EventKind::Insight,
            &truncate(&note, 390),
            "quest-keep",
            vec!["quest".into(), "h3".into(), "curriculum".into()],
        );
    }

    q.updated_at = Utc::now();
    save_quest(&session.cwd, &q)?;
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

// ── curriculum ───────────────────────────────────────────────────────

fn cmd_curriculum(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let q = active_quest(&session.cwd)
        .or_else(|| {
            let reg = load_registry(&session.cwd);
            reg.quests.first().and_then(|id| load_quest(&session.cwd, id).ok())
        })
        .ok_or_else(|| LumenError::Other("no quest — quest start <goal>".into()))?;
    println!("{}", LumenTheme::heading().paint("Quest curriculum"));
    println!("  goal   {}", q.goal);
    println!("  best   {:.0}%", q.best_score * 100.0);
    println!("  notes  {}", q.curriculum_notes.len());
    for n in &q.curriculum_notes {
        println!("    · {}", truncate(n, 90));
    }
    for h in &q.hypotheses {
        println!(
            "  hyp {} tested={} supported={:?}  {}",
            h.id,
            h.tested,
            h.supported,
            truncate(&h.text, 60)
        );
    }
    // Write curriculum file
    ensure_dirs(&session.cwd)?;
    let path = quest_root(&session.cwd).join(format!("{}-curriculum.md", q.id));
    let mut body = format!("# Quest curriculum\n\nGoal: {}\n\n", q.goal);
    body.push_str("## Hypotheses\n");
    for h in &q.hypotheses {
        body.push_str(&format!(
            "- [{}] tested={} supported={:?}\n",
            h.text, h.tested, h.supported
        ));
    }
    body.push_str("\n## Experiments\n");
    for e in &q.experiments {
        body.push_str(&format!(
            "- {} score={:.0}% decision={} critic={:?}\n",
            e.id,
            e.score * 100.0,
            e.decision.as_str(),
            e.critic_verdict
        ));
    }
    body.push_str("\n## Notes\n");
    for n in &q.curriculum_notes {
        body.push_str(&format!("- {n}\n"));
    }
    fs::write(&path, body)?;
    println!(
        "  {} {}",
        LumenTheme::success_style().paint("wrote"),
        path.display()
    );
    // Stage for Perci train path
    println!(
        "  {}",
        LumenTheme::muted().paint("optional: perci train  after human review of notes")
    );
    session.skip_next_reflect = true;
    Ok(CommandOutput::ok())
}

// ── status / list / show / close ─────────────────────────────────────

fn print_status(session: &ShellSession) -> LumenResult<()> {
    match active_quest(&session.cwd) {
        Some(mut q) => {
            refresh_expiry(&mut q);
            println!("{}", LumenTheme::heading().paint("Quest H3 status"));
            println!("  id        {}", q.id);
            println!("  goal      {}", truncate(&q.goal, 72));
            println!("  status    {}", q.status.as_str());
            println!(
                "  deadline  {}",
                q.deadline.format("%Y-%m-%d %H:%M UTC")
            );
            println!(
                "  score     last={:.0}% best={:.0}%",
                q.last_score * 100.0,
                q.best_score * 100.0
            );
            println!(
                "  budget    exp {}/{} · time {}s/{}s · days≤{}",
                q.budget.used_experiments,
                q.budget.max_experiments,
                q.budget.used_total_secs,
                q.budget.max_total_secs,
                q.budget.max_days
            );
            println!("  hyps      {}", q.hypotheses.len());
            println!("  exps      {}", q.experiments.len());
            if let Some(e) = q.experiments.last() {
                println!(
                    "  last exp  {} · {} · {:.0}%",
                    e.id,
                    e.decision.as_str(),
                    e.score * 100.0
                );
            }
        }
        None => {
            println!(
                "{}",
                LumenTheme::muted().paint("no active quest · quest start <goal>")
            );
        }
    }
    Ok(())
}

fn cmd_list(session: &ShellSession) -> LumenResult<()> {
    let reg = load_registry(&session.cwd);
    println!("{}", LumenTheme::heading().paint("Quests"));
    if reg.quests.is_empty() {
        println!("  (none)");
        return Ok(());
    }
    for id in reg.quests.iter().take(15) {
        let mark = if reg.active.as_deref() == Some(id.as_str()) {
            "▸"
        } else {
            " "
        };
        if let Ok(q) = load_quest(&session.cwd, id) {
            println!(
                "  {} {}  [{}] {:.0}%  {}",
                LumenTheme::accent().paint(mark),
                LumenTheme::body().paint(truncate(id, 28)),
                q.status.as_str(),
                q.best_score * 100.0,
                LumenTheme::muted().paint(truncate(&q.goal, 40))
            );
        }
    }
    Ok(())
}

fn cmd_show(session: &ShellSession, id: Option<&str>) -> LumenResult<()> {
    let q = match id {
        Some(i) => load_quest(&session.cwd, i)?,
        None => active_quest(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active quest".into()))?,
    };
    println!("{}", LumenTheme::heading().paint(format!("Quest {}", q.id)));
    println!("  goal     {}", q.goal);
    println!("  status   {}", q.status.as_str());
    println!("  deadline {}", q.deadline);
    println!("  scores   last={:.2} best={:.2}", q.last_score, q.best_score);
    println!("  criteria");
    for c in &q.success_criteria {
        println!("    · {} {:?}", c.name, c.kind);
    }
    println!("  hypotheses");
    for h in &q.hypotheses {
        println!(
            "    · {} tested={} supp={:?} {}",
            h.id,
            h.tested,
            h.supported,
            truncate(&h.text, 50)
        );
    }
    println!("  experiments");
    for e in &q.experiments {
        println!(
            "    · {} {:.0}% {} crit={:?}",
            e.id,
            e.score * 100.0,
            e.decision.as_str(),
            e.critic_verdict
        );
    }
    Ok(())
}

fn cmd_set_status(session: &ShellSession, status: QuestStatus) -> LumenResult<CommandOutput> {
    let mut q = active_quest(&session.cwd)
        .ok_or_else(|| LumenError::Other("no active quest".into()))?;
    q.status = status;
    q.updated_at = Utc::now();
    save_quest(&session.cwd, &q)?;
    println!(
        "{} {}",
        LumenTheme::success_style().paint(status.as_str()),
        q.id
    );
    Ok(CommandOutput::ok())
}

fn cmd_close(session: &ShellSession, id: Option<&str>) -> LumenResult<CommandOutput> {
    let mut q = match id {
        Some(i) => load_quest(&session.cwd, i)?,
        None => active_quest(&session.cwd)
            .ok_or_else(|| LumenError::Other("no active quest".into()))?,
    };
    if !matches!(q.status, QuestStatus::Success) {
        // final measure
        let (results, score) = measure_criteria(&session.cwd, &q.success_criteria);
        q.last_score = score;
        if score > q.best_score {
            q.best_score = score;
        }
        q.status = if score >= 1.0 {
            QuestStatus::Success
        } else {
            QuestStatus::Failed
        };
        let _ = results;
    }
    q.updated_at = Utc::now();
    save_quest(&session.cwd, &q)?;
    let mut reg = load_registry(&session.cwd);
    if reg.active.as_deref() == Some(q.id.as_str()) {
        reg.active = None;
        save_registry(&session.cwd, &reg)?;
    }
    println!(
        "{} {} · score {:.0}%",
        LumenTheme::success_style().paint("closed"),
        q.id,
        q.best_score * 100.0
    );
    Ok(CommandOutput::ok())
}

// ── pulse ────────────────────────────────────────────────────────────

pub fn pulse_line(cwd: &Path) -> (String, String, String) {
    match active_quest(cwd) {
        Some(mut q) => {
            refresh_expiry(&mut q);
            (
                "quest".into(),
                q.status.as_str().into(),
                format!(
                    "H3 {} · {:.0}% · exp {}/{}",
                    truncate(&q.goal, 28),
                    q.best_score * 100.0,
                    q.budget.used_experiments,
                    q.budget.max_experiments
                ),
            )
        }
        None => (
            "quest".into(),
            "idle".into(),
            "quest start <goal> · H3 research".into(),
        ),
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}
