//! Procedural learning — durable lessons from execution evidence.
//!
//! This is not neural training or consciousness. Lessons are explicit,
//! human/agent-readable receipts ranked for bounded prompt injection.
//! Lessons never alter permissions or governance.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::commands::CommandOutput;
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge::paths::{discover_repository_root, write_json};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub const LESSON_SCHEMA: &str = "lumen.procedural.lesson.v1";
pub const INDEX_SCHEMA: &str = "lumen.procedural.index.v1";
pub const MAX_PROMPT_LESSONS: usize = 3;

/// Seed lesson from the Lumen Forge recovery evolution (validated candidate).
pub const SEED_LESSON_ID: &str = "lesson-recovery-filesystem-first-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LessonStatus {
    Candidate,
    Validated,
    Deprecated,
}

impl LessonStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Candidate => "candidate",
            Self::Validated => "validated",
            Self::Deprecated => "deprecated",
        }
    }

    pub fn rank_weight(self) -> f64 {
        match self {
            Self::Validated => 30.0,
            Self::Candidate => 12.0,
            Self::Deprecated => -50.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lesson {
    pub schema: String,
    pub lesson_id: String,
    pub observation: String,
    pub evidence_references: Vec<String>,
    pub affected_module_or_workflow: String,
    pub failure_pattern: String,
    pub successful_correction: String,
    /// 0.0 ..= 1.0
    pub confidence: f64,
    pub scope: String,
    pub recurrence_count: u32,
    pub created_time: DateTime<Utc>,
    pub last_confirmed_time: DateTime<Utc>,
    pub status: LessonStatus,
    pub explicit_limitations: Vec<String>,
    /// Keywords used only for relevance ranking (not permissions).
    #[serde(default)]
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LessonIndex {
    pub schema: String,
    pub updated_at: DateTime<Utc>,
    pub lessons: Vec<Lesson>,
}

impl Default for LessonIndex {
    fn default() -> Self {
        Self {
            schema: INDEX_SCHEMA.into(),
            updated_at: Utc::now(),
            lessons: Vec::new(),
        }
    }
}

pub fn curriculum_dir(repo: &Path) -> PathBuf {
    repo.join(".lumen").join("curriculum")
}

pub fn lessons_path(repo: &Path) -> PathBuf {
    curriculum_dir(repo).join("lessons.json")
}

pub fn load_index(repo: &Path) -> LumenResult<LessonIndex> {
    let path = lessons_path(repo);
    if !path.is_file() {
        return Ok(LessonIndex::default());
    }
    let text = fs::read_to_string(&path)?;
    serde_json::from_str(&text).map_err(|e| LumenError::Other(format!("parse lessons index: {e}")))
}

pub fn save_index(repo: &Path, index: &LessonIndex) -> LumenResult<()> {
    fs::create_dir_all(curriculum_dir(repo))?;
    write_json(&lessons_path(repo), index)
}

/// Ensure the seed recovery lesson exists (idempotent).
pub fn ensure_seed_lesson(repo: &Path) -> LumenResult<Lesson> {
    let mut index = load_index(repo)?;
    if let Some(existing) = index
        .lessons
        .iter()
        .find(|l| l.lesson_id == SEED_LESSON_ID)
        .cloned()
    {
        return Ok(existing);
    }
    let lesson = seed_recovery_lesson();
    index.lessons.push(lesson.clone());
    index.updated_at = Utc::now();
    save_index(repo, &index)?;
    Ok(lesson)
}

pub fn seed_recovery_lesson() -> Lesson {
    let now = Utc::now();
    Lesson {
        schema: LESSON_SCHEMA.into(),
        lesson_id: SEED_LESSON_ID.into(),
        observation: "Stale module declarations and remembered paths diverge from the real \
            filesystem; recovery requires evidence-first inspection before mutation."
            .into(),
        evidence_references: vec![
            "cargo check: couldn't read src/forge_bridge/mod.rs (os error 3)".into(),
            "git status: dirty evolution/lumen-forge-v0 working tree".into(),
            "commit be3efcd repair: restore green Lumen Forge baseline".into(),
            "LUMEN-PRE-GROK-RECOVERY.patch".into(),
        ],
        affected_module_or_workflow: "src/lib.rs module graph · cargo check · forge recovery"
            .into(),
        failure_pattern: "Assuming files exist from prior prompts; treating remembered \
            #[path] module declarations as real; bulk-rewriting after a single missing path; \
            treating grep exit code 1 (no matches) as a fatal toolchain failure."
            .into(),
        successful_correction: "Before mutation: (1) inspect git status; (2) inspect the real \
            module tree; (3) run cargo check; (4) trust filesystem evidence over remembered \
            paths; (5) repair one error class at a time; (6) compile after each mutation; \
            (7) keep generated modules bounded; (8) never treat grep exit code 1 as a fatal \
            error when it only means no matches."
            .into(),
        confidence: 0.92,
        scope: "rust-workspace-recovery · forge-evolution · module-graph".into(),
        recurrence_count: 1,
        created_time: now,
        last_confirmed_time: now,
        status: LessonStatus::Validated,
        explicit_limitations: vec![
            "Does not grant or change permissions/governance".into(),
            "Does not replace running cargo check on the live tree".into(),
            "Does not authorize discarding uncommitted work".into(),
            "Ranked injection only — never inject every lesson into every prompt".into(),
            "Procedural receipt only — not model weight training".into(),
        ],
        keywords: vec![
            "cargo".into(),
            "check".into(),
            "compile".into(),
            "module".into(),
            "forge".into(),
            "bridge".into(),
            "recovery".into(),
            "git".into(),
            "filesystem".into(),
            "path".into(),
            "grep".into(),
            "mutation".into(),
            "error".into(),
            "repair".into(),
        ],
    }
}

/// Rank lessons by task relevance. Deprecated lessons are excluded.
/// Never mutates permissions or governance.
pub fn rank_lessons<'a>(
    index: &'a LessonIndex,
    task: &str,
    limit: usize,
) -> Vec<(f64, &'a Lesson)> {
    let terms: Vec<String> = task
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-')
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| t.len() >= 2)
        .collect();

    let mut scored: Vec<(f64, &Lesson)> = Vec::new();
    for lesson in &index.lessons {
        if matches!(lesson.status, LessonStatus::Deprecated) {
            continue;
        }
        let mut score = lesson.status.rank_weight() + lesson.confidence * 20.0;
        // Recurrence is a mild boost (evidence of repeated value)
        score += (lesson.recurrence_count.min(10) as f64) * 1.5;

        let hay = format!(
            "{} {} {} {} {} {}",
            lesson.observation,
            lesson.failure_pattern,
            lesson.successful_correction,
            lesson.affected_module_or_workflow,
            lesson.scope,
            lesson.keywords.join(" ")
        )
        .to_ascii_lowercase();

        let mut hits = 0usize;
        for term in &terms {
            if hay.contains(term) {
                hits += 1;
                score += 8.0;
            }
            if lesson.keywords.iter().any(|k| k == term) {
                score += 6.0;
            }
        }
        // Weak recency
        let age_hours = (Utc::now() - lesson.last_confirmed_time).num_hours().max(0) as f64;
        score += (1.0 / (1.0 + age_hours / 168.0)) * 2.0; // week-scale

        if hits > 0 || terms.is_empty() {
            scored.push((score, lesson));
        } else if matches!(lesson.status, LessonStatus::Validated) && lesson.confidence >= 0.9 {
            // Still allow highly validated lessons at lower score when no keyword hit
            scored.push((score * 0.35, lesson));
        }
    }

    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.lesson_id.cmp(&b.1.lesson_id))
    });
    let limit = limit.max(1).min(MAX_PROMPT_LESSONS.max(limit));
    scored
        .into_iter()
        .take(limit.min(MAX_PROMPT_LESSONS))
        .collect()
}

/// Format a bounded procedural block for Forge/NEMO prompts.
pub fn compress_for_prompt(repo: &Path, task: &str) -> String {
    let index = match load_index(repo) {
        Ok(i) if !i.lessons.is_empty() => i,
        _ => {
            // Best-effort seed; missing store is nonfatal
            let _ = ensure_seed_lesson(repo);
            load_index(repo).unwrap_or_default()
        }
    };
    let ranked = rank_lessons(&index, task, MAX_PROMPT_LESSONS);
    if ranked.is_empty() {
        return String::new();
    }
    let mut out = String::from("PROCEDURAL LESSONS (bounded; do not alter permissions):\n");
    for (score, lesson) in ranked {
        out.push_str(&format!(
            "- [{} | conf={:.2} | score={:.1}] {}\n  correction: {}\n  limits: {}\n",
            lesson.status.as_str(),
            lesson.confidence,
            score,
            truncate(&lesson.observation, 160),
            truncate(&lesson.successful_correction, 280),
            lesson
                .explicit_limitations
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    out
}

/// Confirm a lesson (bump recurrence + last_confirmed). Does not touch governance.
pub fn confirm_lesson(repo: &Path, lesson_id: &str) -> LumenResult<Lesson> {
    let mut index = load_index(repo)?;
    let lesson = index
        .lessons
        .iter_mut()
        .find(|l| l.lesson_id == lesson_id)
        .ok_or_else(|| LumenError::Other(format!("lesson not found: {lesson_id}")))?;
    if matches!(lesson.status, LessonStatus::Deprecated) {
        return Err(LumenError::Other("cannot confirm deprecated lesson".into()));
    }
    lesson.recurrence_count = lesson.recurrence_count.saturating_add(1);
    lesson.last_confirmed_time = Utc::now();
    let out = lesson.clone();
    index.updated_at = Utc::now();
    save_index(repo, &index)?;
    Ok(out)
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

// ── CLI: forge lessons … ─────────────────────────────────────────────

pub fn register_lessons_help() -> &'static str {
    "forge lessons [list|seed|show <ID>|rank <TASK>|confirm <ID>]"
}

pub fn run_lessons(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    if args.is_empty() || matches!(args[0].as_str(), "list" | "ls") {
        ensure_seed_lesson(&repo)?;
        let index = load_index(&repo)?;
        println!("{}", LumenTheme::heading().paint("Procedural lessons"));
        println!("  store  {}", lessons_path(&repo).display());
        println!("  count  {}", index.lessons.len());
        println!("  note   lessons never alter permissions or governance");
        for l in &index.lessons {
            println!(
                "  · {}  [{}] conf={:.2} rec={}  {}",
                l.lesson_id,
                l.status.as_str(),
                l.confidence,
                l.recurrence_count,
                truncate(&l.observation, 72)
            );
        }
        return Ok(CommandOutput::ok());
    }
    match args[0].as_str() {
        "seed" => {
            let l = ensure_seed_lesson(&repo)?;
            println!("Seeded procedural lesson {}", l.lesson_id);
            println!("  status  {}", l.status.as_str());
            Ok(CommandOutput::ok())
        }
        "show" => {
            let id = args.get(1).map(String::as_str).unwrap_or("").trim();
            if id.is_empty() {
                return Ok(CommandOutput::err(1, "forge lessons show <ID>"));
            }
            ensure_seed_lesson(&repo)?;
            let index = load_index(&repo)?;
            let lesson = index
                .lessons
                .iter()
                .find(|l| l.lesson_id == id)
                .ok_or_else(|| LumenError::Other(format!("lesson not found: {id}")))?;
            print_lesson(lesson);
            Ok(CommandOutput::ok())
        }
        "rank" => {
            let task = args[1..].join(" ");
            if task.trim().is_empty() {
                return Ok(CommandOutput::err(1, "forge lessons rank <TASK>"));
            }
            ensure_seed_lesson(&repo)?;
            let index = load_index(&repo)?;
            let ranked = rank_lessons(&index, task.trim(), MAX_PROMPT_LESSONS);
            println!("Ranked lessons for: {}", task.trim());
            if ranked.is_empty() {
                println!("  (none)");
            }
            for (score, l) in ranked {
                println!(
                    "  [{:.1}] {} ({}) — {}",
                    score,
                    l.lesson_id,
                    l.status.as_str(),
                    truncate(&l.observation, 80)
                );
            }
            Ok(CommandOutput::ok())
        }
        "confirm" => {
            let id = args.get(1).map(String::as_str).unwrap_or("").trim();
            if id.is_empty() {
                return Ok(CommandOutput::err(1, "forge lessons confirm <ID>"));
            }
            ensure_seed_lesson(&repo)?;
            let l = confirm_lesson(&repo, id)?;
            println!(
                "Confirmed {} · recurrence={} · {}",
                l.lesson_id,
                l.recurrence_count,
                l.last_confirmed_time.to_rfc3339()
            );
            Ok(CommandOutput::ok())
        }
        "help" | "-h" | "--help" => {
            println!("{}", register_lessons_help());
            println!("Lessons are procedural receipts — not weight updates.");
            println!("They cannot change permissions or governance.");
            Ok(CommandOutput::ok())
        }
        other => Ok(CommandOutput::err(
            1,
            format!("unknown lessons subcommand: {other}"),
        )),
    }
}

fn print_lesson(l: &Lesson) {
    println!(
        "{}",
        LumenTheme::heading().paint(format!("Lesson {}", l.lesson_id))
    );
    println!("  status       {}", l.status.as_str());
    println!("  confidence   {:.2}", l.confidence);
    println!("  scope        {}", l.scope);
    println!("  module       {}", l.affected_module_or_workflow);
    println!("  recurrence   {}", l.recurrence_count);
    println!("  created      {}", l.created_time.to_rfc3339());
    println!("  confirmed    {}", l.last_confirmed_time.to_rfc3339());
    println!("  observation  {}", l.observation);
    println!("  failure      {}", l.failure_pattern);
    println!("  correction   {}", l.successful_correction);
    println!("  evidence");
    for e in &l.evidence_references {
        println!("    · {e}");
    }
    println!("  limitations");
    for lim in &l.explicit_limitations {
        println!("    · {lim}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_lesson_has_required_fields() {
        let l = seed_recovery_lesson();
        assert_eq!(l.lesson_id, SEED_LESSON_ID);
        assert_eq!(l.status, LessonStatus::Validated);
        assert!(l.confidence >= 0.9);
        assert!(!l.observation.is_empty());
        assert!(!l.evidence_references.is_empty());
        assert!(!l.successful_correction.is_empty());
        assert!(l
            .explicit_limitations
            .iter()
            .any(|x| x.to_ascii_lowercase().contains("permission")));
        assert!(l.successful_correction.contains("cargo check"));
        assert!(l.successful_correction.contains("grep exit code 1"));
    }

    #[test]
    fn index_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let lesson = ensure_seed_lesson(temp.path()).unwrap();
        assert_eq!(lesson.lesson_id, SEED_LESSON_ID);
        let again = ensure_seed_lesson(temp.path()).unwrap();
        assert_eq!(again.lesson_id, lesson.lesson_id);
        let index = load_index(temp.path()).unwrap();
        assert_eq!(index.lessons.len(), 1);
    }

    #[test]
    fn ranking_is_bounded_and_relevant() {
        let temp = tempfile::tempdir().unwrap();
        ensure_seed_lesson(temp.path()).unwrap();
        let mut index = load_index(temp.path()).unwrap();
        // Add a low-relevance candidate
        let mut other = seed_recovery_lesson();
        other.lesson_id = "lesson-ui-theme".into();
        other.observation = "Theme palette consistency".into();
        other.keywords = vec!["theme".into(), "color".into()];
        other.confidence = 0.5;
        other.status = LessonStatus::Candidate;
        other.successful_correction = "use LumenTheme only".into();
        index.lessons.push(other);
        save_index(temp.path(), &index).unwrap();

        let ranked = rank_lessons(
            &index,
            "cargo check forge module recovery",
            MAX_PROMPT_LESSONS,
        );
        assert!(!ranked.is_empty());
        assert!(ranked.len() <= MAX_PROMPT_LESSONS);
        assert_eq!(ranked[0].1.lesson_id, SEED_LESSON_ID);
    }

    #[test]
    fn deprecated_excluded_from_rank() {
        let mut index = LessonIndex::default();
        let mut l = seed_recovery_lesson();
        l.status = LessonStatus::Deprecated;
        index.lessons.push(l);
        let ranked = rank_lessons(&index, "cargo check recovery", 3);
        assert!(ranked.is_empty());
    }

    #[test]
    fn confirm_bumps_recurrence() {
        let temp = tempfile::tempdir().unwrap();
        ensure_seed_lesson(temp.path()).unwrap();
        let c = confirm_lesson(temp.path(), SEED_LESSON_ID).unwrap();
        assert_eq!(c.recurrence_count, 2);
    }

    #[test]
    fn prompt_injection_bounded() {
        let temp = tempfile::tempdir().unwrap();
        ensure_seed_lesson(temp.path()).unwrap();
        let text = compress_for_prompt(temp.path(), "repair forge bridge compile error");
        assert!(text.contains("PROCEDURAL LESSONS"));
        assert!(text.contains("do not alter permissions"));
        // At most MAX_PROMPT_LESSONS lesson blocks (lines starting with "- [")
        let count = text.lines().filter(|l| l.starts_with("- [")).count();
        assert!(count <= MAX_PROMPT_LESSONS);
    }

    #[test]
    fn lessons_do_not_expose_permission_mutation_api() {
        // Structural guarantee: Lesson has no permission-engine fields.
        let l = seed_recovery_lesson();
        let v = serde_json::to_value(&l).unwrap();
        let obj = v.as_object().unwrap();
        for forbidden in [
            "allow",
            "deny",
            "scope",
            "permissions",
            "governance",
            "grant",
            "scopes",
        ] {
            // field *names* must not be permission APIs (scope string is descriptive only)
            if forbidden == "scope" {
                assert!(obj.contains_key("scope")); // descriptive text field, not Scope enum
                continue;
            }
            assert!(
                !obj.contains_key(forbidden),
                "lesson must not expose permission field `{forbidden}`"
            );
        }
        assert!(l
            .explicit_limitations
            .iter()
            .any(|x| x.contains("permissions") || x.contains("governance")));
    }
}
