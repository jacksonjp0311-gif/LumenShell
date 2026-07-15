//! Nexus — the alignment mesh connecting Lumen, minds, Forge, RNA, bridge, and lessons.
//!
//! Every AI surface that touches Lumen should receive the same bounded contract:
//! identity, evidence-first doctrine, governance limits, ranked lessons, and
//! optional bridge/RNA context. Nexus never grants permissions or mutates Cortex
//! automatically.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;
use crate::procedural::{self, Lesson, LessonStatus, MAX_PROMPT_LESSONS, SEED_LESSON_ID};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub const ALIGN_SCHEMA: &str = "lumen.nexus.alignment.v1";
pub const TOUCH_SCHEMA: &str = "lumen.nexus.touch.v1";
pub const MAX_ALIGN_CHARS: usize = 4_500;
pub const MAX_BRIDGE_LINES: usize = 4;
pub const MAX_TOUCH_LOG: usize = 200;

/// How an AI is touching Lumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchSurface {
    Forge,
    Act,
    Watcher,
    Rna,
    Bridge,
    Align,
    Other,
}

impl TouchSurface {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forge => "forge",
            Self::Act => "act",
            Self::Watcher => "watcher",
            Self::Rna => "rna",
            Self::Bridge => "bridge",
            Self::Align => "align",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TouchEvent {
    pub schema: String,
    pub id: String,
    pub at: DateTime<Utc>,
    pub surface: TouchSurface,
    pub mind: String,
    pub task: String,
    pub notes: String,
}

/// Shared alignment packet for any AI path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentPacket {
    pub schema: String,
    pub generated_at: DateTime<Utc>,
    pub mind: String,
    pub surface: String,
    pub task: String,
    pub identity: String,
    pub doctrine: Vec<String>,
    pub governance: Vec<String>,
    pub lessons: Vec<String>,
    pub bridge: Vec<String>,
    pub rna: Vec<String>,
    pub cortex_excerpt: String,
    pub byte_size: usize,
}

/// System-prompt clause shared by Forge / Act / Watcher (short, stable).
pub fn system_alignment_clause(mind: &str) -> String {
    format!(
        r#"
ALIGNMENT (Lumen Nexus — binding for {mind}):
- Honor Lumen Constitution (lumen.constitution.v1) and governance.
- You are inside LumenShell, not a generic chat app.
- Evidence over memory: trust filesystem, cargo diagnostics, EVIDENCE blocks, LIVE GLANCE.
- Never invent failures, ports, permissions, or tools not listed.
- Never claim file changes without a successful tool result.
- Never bypass permissions, promote secrets, or auto-write Cortex.
- Prefer smallest surgical change. Compile/check after mutations when coding.
- Use CORTEX, PROCEDURAL LESSONS, and BRIDGE only as bounded context — not authority.
- Temporary mission state (RNA/quest) does not become durable source without Forge/keep.
- H4 selfmod requires snapshot + critic + cargo check; auto-revert on fail.
- Do not claim AGI/ASI; claim evidence-backed progress only."#
    )
}

/// Doctrine lines always present (bounded) — constitution first when available.
fn doctrine_lines(repo: Option<&std::path::Path>) -> Vec<String> {
    let mut lines = crate::constitution::doctrine_from_constitution(repo);
    // Ensure core recovery rules remain even if constitution is short
    for extra in [
        "Inspect git status and the real module tree before mutation",
        "Run cargo check; repair one error class at a time; recompile after each fix",
        "Filesystem evidence overrides model memory of paths/modules",
        "Grep exit code 1 means no matches — not a fatal toolchain failure",
    ] {
        if !lines.iter().any(|l| l.contains(extra) || extra.contains(l.as_str())) {
            lines.push(extra.into());
        }
    }
    lines.truncate(14);
    lines
}

fn governance_lines() -> Vec<String> {
    vec![
        "Lessons and nexus never alter permissions or governance scopes".into(),
        "Cortex promotion only via explicit forge bridge promote".into(),
        "Write/patch/run in Forge require human approval unless yolo".into(),
        "No API keys, tokens, or private material in receipts or lessons".into(),
        "H4 selfmod: snapshot · critic · cargo check · auto-revert on fail".into(),
        "Never modify constitution or permissions to gain power".into(),
    ]
}

/// Build a bounded alignment packet for the current session + task.
pub fn build_alignment(
    session: &ShellSession,
    surface: TouchSurface,
    task: &str,
) -> AlignmentPacket {
    let mind = session.mind_name();
    let repo = forge_bridge::paths::discover_repository_root(&session.cwd).ok();

    let lessons = if let Some(ref root) = repo {
        let _ = procedural::ensure_seed_lesson(root);
        let _ = ensure_alignment_lesson(root);
        let _ = crate::constitution::ensure_constitution(root);
        let index = procedural::load_index(root).unwrap_or_default();
        procedural::rank_lessons(&index, task, MAX_PROMPT_LESSONS)
            .into_iter()
            .map(|(score, l)| {
                format!(
                    "[{} conf={:.2} s={:.0}] {} → {}",
                    l.status.as_str(),
                    l.confidence,
                    score,
                    truncate(&l.observation, 100),
                    truncate(&l.successful_correction, 140)
                )
            })
            .collect()
    } else {
        Vec::new()
    };

    let bridge = repo
        .as_ref()
        .map(|r| bridge_lines(r, task))
        .unwrap_or_default();
    let rna = repo.as_ref().map(|r| rna_lines(r)).unwrap_or_default();
    let cortex_excerpt = session.cortex.compress_relevant(task, 5);

    let mut packet = AlignmentPacket {
        schema: ALIGN_SCHEMA.into(),
        generated_at: Utc::now(),
        mind,
        surface: surface.as_str().into(),
        task: truncate(task, 200),
        identity: format!(
            "LumenShell v{} · Light through the geometry · human+AI shell · mind {}",
            env!("CARGO_PKG_VERSION"),
            session.mind_name()
        ),
        doctrine: doctrine_lines(repo.as_deref()),
        governance: governance_lines(),
        lessons,
        bridge,
        rna,
        cortex_excerpt,
        byte_size: 0,
    };
    enforce_budget(&mut packet);
    packet
}

fn bridge_lines(repo: &Path, task: &str) -> Vec<String> {
    match forge_bridge::try_load_index(repo) {
        None => vec!["bridge: (no index — forge bridge scan when needed)".into()],
        Some(index) => {
            let mut lines = vec![format!(
                "bridge: {} docs · scan {}",
                index.document_count,
                truncate(&index.scan_id, 12)
            )];
            let hits = forge_bridge::query_index(&index, task, MAX_BRIDGE_LINES);
            for h in hits {
                lines.push(format!(
                    "  · [{:.0}] {} fp={}",
                    h.score,
                    h.path,
                    truncate(&h.fingerprint, 18)
                ));
            }
            lines
        }
    }
}

fn rna_lines(repo: &Path) -> Vec<String> {
    match crate::rna::transcript::load_active(repo) {
        Ok(Some(t)) => vec![
            format!(
                "rna: {} · status={} · ops={}",
                t.transcript_id,
                t.status.as_str(),
                t.operations.len()
            ),
            format!("  mission: {}", truncate(&t.mission, 100)),
            format!(
                "  authority: mutate={} cortex_write={} frozen={}",
                t.authority.allow_mutate, t.authority.allow_cortex_write, t.authority.frozen
            ),
        ],
        _ => vec!["rna: (no active transcript)".into()],
    }
}

fn enforce_budget(packet: &mut AlignmentPacket) {
    loop {
        let size = serde_json::to_vec(packet)
            .map(|b| b.len())
            .unwrap_or(usize::MAX);
        packet.byte_size = size;
        if size <= MAX_ALIGN_CHARS * 2 {
            // rough JSON budget; also trim text render
            break;
        }
        if packet.bridge.len() > 1 {
            packet.bridge.pop();
            continue;
        }
        if packet.lessons.len() > 1 {
            packet.lessons.pop();
            continue;
        }
        if packet.cortex_excerpt.len() > 80 {
            packet.cortex_excerpt =
                truncate(&packet.cortex_excerpt, packet.cortex_excerpt.len() / 2);
            continue;
        }
        break;
    }
    // Final render-size estimate
    packet.byte_size = render_alignment(packet).len();
    while packet.byte_size > MAX_ALIGN_CHARS && packet.lessons.len() > 1 {
        packet.lessons.pop();
        packet.byte_size = render_alignment(packet).len();
    }
}

/// Render alignment for injection into AI user prompts.
pub fn render_alignment(packet: &AlignmentPacket) -> String {
    let mut out = String::new();
    out.push_str("NEXUS ALIGNMENT\n");
    out.push_str(&format!("identity: {}\n", packet.identity));
    out.push_str(&format!(
        "surface: {} · mind: {} · task: {}\n",
        packet.surface, packet.mind, packet.task
    ));
    out.push_str("doctrine:\n");
    for d in &packet.doctrine {
        out.push_str(&format!("  · {d}\n"));
    }
    out.push_str("governance:\n");
    for g in &packet.governance {
        out.push_str(&format!("  · {g}\n"));
    }
    if !packet.lessons.is_empty() {
        out.push_str("procedural lessons (bounded):\n");
        for l in &packet.lessons {
            out.push_str(&format!("  · {l}\n"));
        }
    }
    if !packet.bridge.is_empty() {
        out.push_str("bridge:\n");
        for b in &packet.bridge {
            out.push_str(&format!("  {b}\n"));
        }
    }
    if !packet.rna.is_empty() {
        out.push_str("rna:\n");
        for r in &packet.rna {
            out.push_str(&format!("  {r}\n"));
        }
    }
    if !packet.cortex_excerpt.is_empty()
        && packet.cortex_excerpt != "(no relevant cortex memory)"
        && packet.cortex_excerpt != "(cortex empty)"
    {
        out.push_str("cortex:\n");
        out.push_str(&packet.cortex_excerpt);
        if !packet.cortex_excerpt.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

/// One-call helper: build + render bounded alignment for an AI surface.
pub fn compress_for_ai(session: &ShellSession, surface: TouchSurface, task: &str) -> String {
    let packet = build_alignment(session, surface, task);
    let mut text = render_alignment(&packet);
    if text.len() > MAX_ALIGN_CHARS {
        text = truncate(&text, MAX_ALIGN_CHARS);
    }
    text
}

/// Record that an AI surface touched Lumen (append-only, local).
pub fn record_touch(
    session: &ShellSession,
    surface: TouchSurface,
    task: &str,
    notes: &str,
) -> LumenResult<()> {
    let root = match forge_bridge::paths::discover_repository_root(&session.cwd) {
        Ok(r) => r,
        Err(_) => return Ok(()), // nonfatal outside repo
    };
    let dir = root.join(".lumen").join("nexus");
    fs::create_dir_all(&dir)?;
    let ev = TouchEvent {
        schema: TOUCH_SCHEMA.into(),
        id: uuid::Uuid::new_v4().to_string(),
        at: Utc::now(),
        surface,
        mind: session.mind_name(),
        task: truncate(task, 240),
        notes: truncate(notes, 240),
    };
    let path = dir.join("touches.jsonl");
    let mut f = OpenOptions::new().create(true).append(true).open(&path)?;
    let line = serde_json::to_string(&ev).map_err(|e| LumenError::Other(e.to_string()))?;
    writeln!(f, "{line}")?;
    // Trim if huge
    trim_jsonl_if_needed(&path, MAX_TOUCH_LOG)?;
    Ok(())
}

fn trim_jsonl_if_needed(path: &Path, max_lines: usize) -> LumenResult<()> {
    let raw = fs::read_to_string(path).unwrap_or_default();
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() <= max_lines {
        return Ok(());
    }
    let keep = &lines[lines.len() - max_lines..];
    fs::write(path, format!("{}\n", keep.join("\n")))?;
    Ok(())
}

/// Propose a candidate lesson from execution evidence (never auto-validated).
pub fn propose_lesson_from_evidence(
    repo: &Path,
    observation: &str,
    evidence: Vec<String>,
    correction: &str,
    workflow: &str,
    keywords: Vec<String>,
) -> LumenResult<Lesson> {
    if observation.trim().is_empty() || correction.trim().is_empty() {
        return Err(LumenError::InvalidArgs(
            "propose lesson needs observation and correction".into(),
        ));
    }
    // Reject secret-looking content
    let blob = format!("{observation} {correction} {}", evidence.join(" "));
    if looks_secret(&blob) {
        return Err(LumenError::Governance(
            "refused to store lesson that looks secret-bearing".into(),
        ));
    }

    let mut index = procedural::load_index(repo)?;
    let now = Utc::now();
    let id_material = format!(
        "{}|{}",
        observation.trim().to_ascii_lowercase(),
        correction.trim().to_ascii_lowercase()
    );
    let fp = simple_fp(id_material.as_bytes());
    let lesson_id = format!("lesson-cand-{}", &fp[..fp.find(':').unwrap_or(12).min(12)]);

    if let Some(existing) = index.lessons.iter_mut().find(|l| l.lesson_id == lesson_id) {
        existing.recurrence_count = existing.recurrence_count.saturating_add(1);
        existing.last_confirmed_time = now;
        for e in evidence {
            if !existing.evidence_references.contains(&e) {
                existing.evidence_references.push(truncate(&e, 200));
            }
        }
        let out = existing.clone();
        index.updated_at = now;
        procedural::save_index(repo, &index)?;
        return Ok(out);
    }

    let lesson = Lesson {
        schema: procedural::LESSON_SCHEMA.into(),
        lesson_id,
        observation: truncate(observation, 400),
        evidence_references: evidence.into_iter().map(|e| truncate(&e, 200)).collect(),
        affected_module_or_workflow: truncate(workflow, 160),
        failure_pattern: "observed from execution evidence (candidate)".into(),
        successful_correction: truncate(correction, 600),
        confidence: 0.55,
        scope: "evidence-proposed · requires validation".into(),
        recurrence_count: 1,
        created_time: now,
        last_confirmed_time: now,
        status: LessonStatus::Candidate,
        explicit_limitations: vec![
            "Candidate only — not auto-validated".into(),
            "Does not grant or change permissions/governance".into(),
            "Must be confirmed with recurrence before treating as doctrine".into(),
        ],
        keywords,
    };
    index.lessons.push(lesson.clone());
    index.updated_at = now;
    procedural::save_index(repo, &index)?;
    Ok(lesson)
}

/// Second seed: cross-AI alignment doctrine (idempotent).
pub fn ensure_alignment_lesson(repo: &Path) -> LumenResult<Lesson> {
    const ID: &str = "lesson-nexus-cross-ai-alignment-v1";
    let mut index = procedural::load_index(repo)?;
    if let Some(l) = index.lessons.iter().find(|x| x.lesson_id == ID).cloned() {
        return Ok(l);
    }
    let now = Utc::now();
    let lesson = Lesson {
        schema: procedural::LESSON_SCHEMA.into(),
        lesson_id: ID.into(),
        observation: "Any AI that touches Lumen (Forge, PHI/Watcher, Act, RNA, external agents) \
            must share one alignment mesh: evidence-first, permission-bound, receipt-aware, \
            no invented failures, no secret promotion."
            .into(),
        evidence_references: vec![
            "src/nexus.rs AlignmentPacket".into(),
            "src/watcher.rs EVIDENCE-only rules".into(),
            "src/forge_stream.rs tool-result requirement".into(),
            format!("seed recovery lesson {SEED_LESSON_ID}"),
        ],
        affected_module_or_workflow: "nexus · forge · act · watcher · rna · providers".into(),
        failure_pattern: "Each mind invents its own rules; forgets cortex/lessons; claims \
            success without tools; invents missing modules from prior chat memory."
            .into(),
        successful_correction: "Inject Nexus alignment on every AI surface. Rank procedural \
            lessons by task (max 3). Prefer LIVE GLANCE + cargo diagnostics over remembered \
            paths. Shared doctrine: evidence > memory, smallest change, recompile, no permission \
            grants from lessons, RNA temporary, Forge for durable writes."
            .into(),
        confidence: 0.9,
        scope: "cross-ai-alignment · multi-mind · lumen-nexus".into(),
        recurrence_count: 1,
        created_time: now,
        last_confirmed_time: now,
        status: LessonStatus::Validated,
        explicit_limitations: vec![
            "Does not replace human approval gates".into(),
            "Does not alter permissions or governance".into(),
            "Not neural weight training".into(),
            "Bounded injection only".into(),
        ],
        keywords: vec![
            "align".into(),
            "nexus".into(),
            "ai".into(),
            "forge".into(),
            "watcher".into(),
            "phi".into(),
            "grok".into(),
            "nemo".into(),
            "evidence".into(),
            "permission".into(),
            "cortex".into(),
            "lesson".into(),
            "awareness".into(),
        ],
    };
    index.lessons.push(lesson.clone());
    index.updated_at = now;
    procedural::save_index(repo, &index)?;
    Ok(lesson)
}

fn looks_secret(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("api_key")
        || lower.contains("bearer ")
        || lower.contains("-----begin ")
        || lower.contains("password=")
        || lower.contains("sk-")
}

fn simple_fp(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}:{}", hash, bytes.len())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

// ── CLI ──────────────────────────────────────────────────────────────

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(AlignCmd));
}

struct AlignCmd;

impl LumenCommand for AlignCmd {
    fn name(&self) -> &str {
        "align"
    }
    fn aliases(&self) -> &[&str] {
        &["nexus", "aware"]
    }
    fn summary(&self) -> &str {
        "Nexus alignment mesh — shared awareness for every AI that touches Lumen"
    }
    fn help(&self) -> &str {
        "align                 show living alignment state\n\
         align pulse           same as align\n\
         align seed            ensure seed + cross-AI alignment lessons\n\
         align constitution    show / seed constitution (H4)\n\
         align for <TASK>      render ranked alignment packet for a task\n\
         align propose <OBS> -- <CORRECTION>   candidate lesson from evidence\n\
         align touches         recent AI touch log\n\
         align help            this text\n\
         \n\
         Nexus never grants permissions. Lessons never change governance."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() || matches!(args[0].as_str(), "pulse" | "status" | "show") {
            return cmd_status(session);
        }
        match args[0].as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "seed" => cmd_seed(session),
            "constitution" | "charter" | "law" => {
                let root = forge_bridge::paths::discover_repository_root(&session.cwd)
                    .unwrap_or_else(|_| session.cwd.clone());
                let _ = crate::constitution::ensure_constitution(&root);
                println!(
                    "{} {}",
                    LumenTheme::heading().paint("◈ Constitution"),
                    LumenTheme::muted().paint(crate::constitution::CONSTITUTION_VERSION)
                );
                println!(
                    "  {}",
                    LumenTheme::muted()
                        .paint(crate::constitution::path(&root).display().to_string())
                );
                for line in crate::constitution::load_text(&root).lines().take(24) {
                    println!("  {}", LumenTheme::body().paint(line));
                }
                Ok(CommandOutput::ok())
            }
            "for" => {
                let task = args[1..].join(" ");
                if task.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "align for <TASK>"));
                }
                cmd_for(session, task.trim())
            }
            "propose" => cmd_propose(session, &args[1..]),
            "touches" | "log" => cmd_touches(session),
            other => Ok(CommandOutput::err(
                1,
                format!("unknown align subcommand: {other}"),
            )),
        }
    }
}

fn cmd_status(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let _ = record_touch(session, TouchSurface::Align, "status", "human pulse");
    let packet = build_alignment(session, TouchSurface::Align, "system awareness pulse");
    println!(
        "{}",
        LumenTheme::heading().paint("◈ Nexus — alignment mesh")
    );
    println!("  {}", packet.identity);
    println!(
        "  mind {} · surface {} · {} bytes",
        packet.mind, packet.surface, packet.byte_size
    );
    println!();
    println!("{}", LumenTheme::accent().paint("doctrine"));
    for d in &packet.doctrine {
        println!("  · {d}");
    }
    println!("{}", LumenTheme::accent().paint("governance"));
    for g in &packet.governance {
        println!("  · {g}");
    }
    println!("{}", LumenTheme::accent().paint("lessons"));
    if packet.lessons.is_empty() {
        println!("  (none — run: align seed)");
    } else {
        for l in &packet.lessons {
            println!("  · {l}");
        }
    }
    println!("{}", LumenTheme::accent().paint("bridge"));
    for b in &packet.bridge {
        println!("  {b}");
    }
    println!("{}", LumenTheme::accent().paint("rna"));
    for r in &packet.rna {
        println!("  {r}");
    }
    if !packet.cortex_excerpt.is_empty() {
        println!("{}", LumenTheme::accent().paint("cortex"));
        for line in packet.cortex_excerpt.lines().take(6) {
            println!("  {line}");
        }
    }
    println!();
    println!(
        "  {}",
        LumenTheme::muted().paint(
            "AI paths (forge/act/watcher) inject this mesh · lessons never grant permissions"
        )
    );
    Ok(CommandOutput::ok())
}

fn cmd_seed(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = forge_bridge::paths::discover_repository_root(&session.cwd)?;
    let a = procedural::ensure_seed_lesson(&repo)?;
    let b = ensure_alignment_lesson(&repo)?;
    println!("Nexus lessons seeded");
    println!("  · {} [{}]", a.lesson_id, a.status.as_str());
    println!("  · {} [{}]", b.lesson_id, b.status.as_str());
    Ok(CommandOutput::ok())
}

fn cmd_for(session: &mut ShellSession, task: &str) -> LumenResult<CommandOutput> {
    let _ = record_touch(session, TouchSurface::Align, task, "align for");
    let text = compress_for_ai(session, TouchSurface::Align, task);
    println!("{text}");
    Ok(CommandOutput::ok())
}

fn cmd_propose(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let joined = args.join(" ");
    let (obs, corr) = if let Some((a, b)) = joined.split_once(" -- ") {
        (a.trim(), b.trim())
    } else if let Some((a, b)) = joined.split_once(" | ") {
        (a.trim(), b.trim())
    } else {
        return Ok(CommandOutput::err(
            1,
            "align propose <OBSERVATION> -- <CORRECTION>",
        ));
    };
    let repo = forge_bridge::paths::discover_repository_root(&session.cwd)?;
    let lesson = propose_lesson_from_evidence(
        &repo,
        obs,
        vec![format!("proposed_by={}", session.mind_name())],
        corr,
        "human-or-agent evidence proposal",
        tokenize_keywords(obs),
    )?;
    println!(
        "Candidate lesson {} (conf={:.2}, rec={})",
        lesson.lesson_id, lesson.confidence, lesson.recurrence_count
    );
    println!("  status  {}", lesson.status.as_str());
    println!("  next    forge lessons confirm {}", lesson.lesson_id);
    Ok(CommandOutput::ok())
}

fn cmd_touches(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = forge_bridge::paths::discover_repository_root(&session.cwd)?;
    let path = repo.join(".lumen").join("nexus").join("touches.jsonl");
    if !path.is_file() {
        println!("(no AI touches recorded yet)");
        return Ok(CommandOutput::ok());
    }
    let raw = fs::read_to_string(path)?;
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    println!(
        "{}",
        LumenTheme::heading().paint(format!("Nexus touches · last {}", lines.len().min(20)))
    );
    for line in lines.iter().rev().take(20) {
        if let Ok(ev) = serde_json::from_str::<TouchEvent>(line) {
            println!(
                "  {}  {:8}  {:12}  {}",
                ev.at.format("%H:%M:%S"),
                ev.surface.as_str(),
                truncate(&ev.mind, 10),
                truncate(&ev.task, 60)
            );
        }
    }
    Ok(CommandOutput::ok())
}

fn tokenize_keywords(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
        let w = w.to_ascii_lowercase();
        if w.len() >= 3 && w.len() <= 24 && !out.contains(&w) {
            out.push(w);
        }
        if out.len() >= 12 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::ShellSession;

    #[test]
    fn system_clause_mentions_evidence() {
        let s = system_alignment_clause("GROK");
        assert!(s.contains("Evidence"));
        assert!(s.contains("permissions"));
        assert!(s.contains("GROK"));
    }

    #[test]
    fn alignment_budget_holds() {
        // Minimal session may fail outside workspace — use packet builder pieces
        let packet = AlignmentPacket {
            schema: ALIGN_SCHEMA.into(),
            generated_at: Utc::now(),
            mind: "GROK".into(),
            surface: "forge".into(),
            task: "fix compile".into(),
            identity: "Lumen".into(),
            doctrine: doctrine_lines(None),
            governance: governance_lines(),
            lessons: vec!["a".repeat(200); 5],
            bridge: vec!["b".repeat(100); 5],
            rna: vec!["none".into()],
            cortex_excerpt: "c".repeat(500),
            byte_size: 0,
        };
        let mut p = packet;
        enforce_budget(&mut p);
        assert!(render_alignment(&p).len() <= MAX_ALIGN_CHARS + 200);
    }

    #[test]
    fn propose_candidate_not_validated() {
        let temp = tempfile::tempdir().unwrap();
        let l = propose_lesson_from_evidence(
            temp.path(),
            "cargo check failed on missing mod",
            vec!["error: unresolved module".into()],
            "remove stale mod declaration then cargo check",
            "module graph",
            vec!["cargo".into(), "module".into()],
        )
        .unwrap();
        assert_eq!(l.status, LessonStatus::Candidate);
        assert!(l.confidence < 0.9);
        // second proposal bumps recurrence
        let l2 = propose_lesson_from_evidence(
            temp.path(),
            "cargo check failed on missing mod",
            vec!["again".into()],
            "remove stale mod declaration then cargo check",
            "module graph",
            vec!["cargo".into()],
        )
        .unwrap();
        assert_eq!(l2.recurrence_count, 2);
    }

    #[test]
    fn propose_rejects_secrets() {
        let temp = tempfile::tempdir().unwrap();
        let err = propose_lesson_from_evidence(
            temp.path(),
            "leaked api_key=secret",
            vec![],
            "store key in env",
            "secrets",
            vec![],
        )
        .unwrap_err();
        assert!(
            format!("{err}").to_ascii_lowercase().contains("secret")
                || format!("{err}").contains("Governance")
        );
    }

    #[test]
    fn alignment_lesson_seeded_once() {
        let temp = tempfile::tempdir().unwrap();
        let a = ensure_alignment_lesson(temp.path()).unwrap();
        let b = ensure_alignment_lesson(temp.path()).unwrap();
        assert_eq!(a.lesson_id, b.lesson_id);
        assert_eq!(a.status, LessonStatus::Validated);
    }

    #[test]
    fn touch_log_appends() {
        // ShellSession::new may work in real repo; use direct path write via propose only
        // Covered by integration CLI; unit: trim helper
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("t.jsonl");
        fs::write(&path, "1\n2\n3\n4\n5\n").unwrap();
        trim_jsonl_if_needed(&path, 3).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert_eq!(raw.lines().count(), 3);
    }

    #[test]
    fn compress_nonempty_with_session() {
        // May fail if data dirs weird — still should not panic
        if let Ok(session) = ShellSession::new() {
            let text = compress_for_ai(&session, TouchSurface::Forge, "cargo check recovery");
            assert!(text.contains("NEXUS ALIGNMENT") || text.contains("doctrine"));
        }
    }
}
