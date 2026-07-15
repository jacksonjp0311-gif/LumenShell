//! Forge-in-Lumen coding stream — Grok Build–style activity cards.
//!
//! Renders thought / task / read / edit / run / worked / fix / recap / tip / question
//! inside the Lumen chat, using the same providers as PHI.
//!
//! **Permission model (mirror agent CLIs):**
//! - Read / list / search: auto-allowed
//! - Write / patch / run: **ask explicitly** before execute (Enter = allow)
//! - `yolo`: auto-approve all tools for this session
//! - Non-TTY without yolo: deny mutations (safe for scripts)

use std::fs;
use std::io::{self, Write};
use std::path::{Component, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::Value as Json;

use crate::error::{LumenError, LumenResult};
use crate::mind_anim;
use crate::providers::{self, GenOpts};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;
use crate::tty;

const MAX_ROUNDS: usize = 10;
const MAX_READ: usize = 48 * 1024;
const MAX_WRITE: usize = 64 * 1024;
const MAX_RUN_OUT: usize = 6_000;

/// One activity card in the Forge stream.
#[derive(Debug, Clone)]
pub enum Card {
    Thought(String),
    Task(String),
    Read { path: String, detail: String },
    Edit { path: String, detail: String },
    Run { cmd: String, detail: String },
    Worked(String),
    Fix(String),
    Recap(String),
    Tip(String),
    Question(String),
    Fail(String),
    Status(String),
}

/// Options for one Forge coding session.
#[derive(Debug, Clone)]
pub struct ForgeOpts {
    /// Auto-approve write/patch/run (like Grok `--yolo`).
    pub yolo: bool,
    /// Also ask before read/list/search (stricter).
    pub ask_reads: bool,
}

impl Default for ForgeOpts {
    fn default() -> Self {
        Self {
            yolo: false,
            ask_reads: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GateMode {
    /// Prompt each mutating tool.
    Ask,
    /// Allow remaining tools this session.
    AllowAll,
    /// Deny remaining mutating tools this session.
    DenyAll,
}

pub fn print_header(session: &ShellSession, task: &str, opts: &ForgeOpts) {
    let mind = session.mind_name();
    println!();
    println!(
        "  {} {}",
        LumenTheme::accent().paint("✦ Forge"),
        LumenTheme::muted().paint(format!("· code · {mind}"))
    );
    print_card(&Card::Task(task.to_string()));
    println!(
        "  {}",
        LumenTheme::muted().paint(format!(
            "cwd {} · {} · {}",
            session.cwd.display(),
            session.watcher_provider.label(),
            session.watcher_model
        ))
    );
    if opts.yolo {
        println!(
            "  {}",
            LumenTheme::warn_style().paint("permission  yolo · tools auto-approved")
        );
    } else {
        println!(
            "  {}",
            LumenTheme::muted().paint(
                "permission  ask before edit/run · Enter=allow · n=deny · a=allow all · d=deny all"
            )
        );
    }
    println!();
}

pub fn print_card(card: &Card) {
    let (tag, body, style_tag) = match card {
        Card::Thought(t) => ("thought ", t.as_str(), "aloe"),
        Card::Task(t) => ("task    ", t.as_str(), "cyan"),
        Card::Read { path, detail } => {
            print_tagged("read    ", &format!("{path}"), detail, "blue");
            return;
        }
        Card::Edit { path, detail } => {
            print_tagged("edit    ", path, detail, "gold");
            return;
        }
        Card::Run { cmd, detail } => {
            print_tagged("run     ", &format!("`{cmd}`"), detail, "dim");
            return;
        }
        Card::Worked(t) => ("worked  ", t.as_str(), "ok"),
        Card::Fix(t) => ("fix     ", t.as_str(), "warn"),
        Card::Recap(t) => ("recap   ", t.as_str(), "aloe"),
        Card::Tip(t) => ("tip     ", t.as_str(), "gold"),
        Card::Question(t) => ("question", t.as_str(), "agent"),
        Card::Fail(t) => ("fail    ", t.as_str(), "err"),
        Card::Status(t) => ("status  ", t.as_str(), "dim"),
    };
    print_tagged(tag, body, "", style_tag);
}

fn print_tagged(tag: &str, title: &str, detail: &str, kind: &str) {
    let tag_s = match kind {
        "aloe" => LumenTheme::aloe_bold().paint(tag).to_string(),
        "cyan" => LumenTheme::heading().paint(tag).to_string(),
        "blue" => LumenTheme::prompt_path().paint(tag).to_string(),
        "gold" => LumenTheme::accent().paint(tag).to_string(),
        "ok" => LumenTheme::success_style().paint(tag).to_string(),
        "warn" => LumenTheme::warn_style().paint(tag).to_string(),
        "err" => LumenTheme::error_style().paint(tag).to_string(),
        "agent" => LumenTheme::agent_style().paint(tag).to_string(),
        _ => LumenTheme::muted().paint(tag).to_string(),
    };
    println!("  {tag_s} {}", LumenTheme::body().paint(title));
    if !detail.is_empty() {
        for line in detail.lines().take(8) {
            println!(
                "  {} {}",
                LumenTheme::muted().paint("│"),
                LumenTheme::muted().paint(line)
            );
        }
        if detail.lines().count() > 8 {
            println!(
                "  {} {}",
                LumenTheme::muted().paint("│"),
                LumenTheme::muted().paint("…")
            );
        }
    }
}

fn system_forge(mind: &str) -> String {
    format!(
        r#"You are Forge inside LumenShell (voice may show as {mind}).
Emit ONLY JSON lines. No markdown. No ``` fences. No prose.
{align}
CRITICAL: Files only change when you emit a tool with "op". 
Never claim success without a tool result. Never invent tools.

Allowed activity events (display only — do NOT use these for file changes):
{{"event":"thought","text":"..."}}
{{"event":"task","text":"..."}}
{{"event":"worked","text":"..."}}
{{"event":"fix","text":"..."}}
{{"event":"recap","text":"..."}}
{{"event":"tip","text":"..."}}
{{"event":"question","text":"..."}}

Allowed tools (these actually execute):
{{"op":"read","path":"file.rs"}}
{{"op":"list","path":"."}}
{{"op":"search","pattern":"text","path":"."}}
{{"op":"write","path":"HELLO.md","content":"hi\n"}}
{{"op":"patch","path":"f.rs","old":"exact old","new":"exact new"}}
{{"op":"run","cmd":"cargo test"}}
{{"op":"done","summary":"one line"}}
{{"op":"fail","reason":"..."}}

Example for "create HELLO.md with one line hi":
{{"event":"thought","text":"write HELLO.md in cwd"}}
{{"event":"task","text":"create HELLO.md"}}
{{"op":"write","path":"HELLO.md","content":"hi\n"}}
{{"event":"recap","text":"created HELLO.md"}}
{{"op":"done","summary":"wrote HELLO.md"}}

Rules:
- Paths must be simple relative names (HELLO.md). Never .. or absolute escapes.
- Prefer patch over write for existing files.
- After tools run you will receive RESULT lines — only then say worked/recap.
- End with {{"op":"done","summary":"..."}} after real tool success.
- The human approves each write/patch/run."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

/// Run an in-Lumen Forge coding session with Grok-style stream cards + explicit asks.
pub fn run_coding_session(session: &mut ShellSession, task: &str) -> LumenResult<()> {
    run_coding_session_opts(session, task, ForgeOpts::default())
}

pub fn run_coding_session_opts(
    session: &mut ShellSession,
    task: &str,
    opts: ForgeOpts,
) -> LumenResult<()> {
    ensure_provider(session)?;
    print_header(session, task, &opts);

    // Session-level consent (explicit), unless yolo.
    let mut gate = if opts.yolo {
        GateMode::AllowAll
    } else {
        match ask_session_start(task)? {
            SessionConsent::Allow => GateMode::Ask,
            SessionConsent::Yolo => {
                print_card(&Card::Status(
                    "yolo on for this session — tools auto-approved".into(),
                ));
                GateMode::AllowAll
            }
            SessionConsent::Deny => {
                print_card(&Card::Fail("session cancelled — no tools will run".into()));
                session.skip_next_reflect = true;
                return Ok(());
            }
        }
    };

    // Soft safety snap (best-effort — do not hard-fail the session)
    let store = crate::snapshot::SnapshotStore::for_workspace(&session.cwd);
    if let Ok(m) = store.create(&session.cwd, "pre-forge", task, None) {
        print_card(&Card::Status(format!("snapshot {}", m.id)));
    }

    let rules = load_rules_snippet(&session.cwd);
    // Nexus: shared alignment mesh (lessons + bridge + doctrine + cortex slice)
    let _ = crate::nexus::record_touch(
        session,
        crate::nexus::TouchSurface::Forge,
        task,
        "forge session start",
    );
    let nexus = crate::nexus::compress_for_ai(session, crate::nexus::TouchSurface::Forge, task);
    let mut transcript = format!(
        "CWD: {}\nTASK:\n{task}\n\nPROJECT RULES (excerpt):\n{rules}\n\n{nexus}\nBegin. Emit event + tool JSON lines.\n",
        session.cwd.display()
    );

    let mind = session.mind_name();
    let system = system_forge(&mind);
    let model = session.watcher_model.clone();
    let provider = session.watcher_provider;
    let endpoint = session.watcher_endpoint.clone();

    let mut wrote = false;

    for round in 1..=MAX_ROUNDS {
        print_card(&Card::Status(format!("round {round}/{MAX_ROUNDS}")));

        let user = transcript.clone();
        let raw = mind_anim::with_helix(&mind, || {
            providers::complete_opts(provider, &model, &system, &user, &endpoint, GenOpts::act())
        })
        .map_err(LumenError::Other)?;

        let items = parse_stream(&raw);
        if items.is_empty() {
            print_card(&Card::Thought(truncate(&raw, 400)));
            transcript.push_str(&format!(
                "\nASSISTANT (unparsed):\n{raw}\n\nEmit valid JSON event/tool lines only.\n"
            ));
            continue;
        }

        let mut round_report = String::new();
        let mut finished = false;

        for item in items {
            match item {
                StreamItem::Event(ev) => {
                    let card = event_to_card(&ev);
                    print_card(&card);
                    round_report.push_str(&format!("EVENT {ev:?}\n"));
                    if matches!(ev.kind.as_str(), "question") {
                        // Stop for human answer
                        finished = true;
                        break;
                    }
                }
                StreamItem::Op(op) => {
                    // Explicit permission gate (Grok-style tool approval).
                    match ask_tool(&op, &mut gate, opts.ask_reads)? {
                        ToolDecision::Allow => {}
                        ToolDecision::Deny => {
                            print_card(&Card::Fail(format!("denied · {}", op_preview(&op))));
                            round_report
                                .push_str(&format!("OP {op:?}\nRESULT:\nDENIED by human\n\n"));
                            transcript.push_str(&format!(
                                "\nTOOL DENIED by human: {}\nPropose a different approach or done.\n",
                                op_preview(&op)
                            ));
                            continue;
                        }
                        ToolDecision::StopSession => {
                            print_card(&Card::Fail(
                                "session stopped — remaining tools denied".into(),
                            ));
                            finished = true;
                            break;
                        }
                    }

                    let (card, result, terminal) = apply_op(session, &op, &mut wrote)?;
                    print_card(&card);
                    if let Some(extra) = result_card(&op, &result) {
                        print_card(&extra);
                    }
                    round_report.push_str(&format!("OP {op:?}\nRESULT:\n{result}\n\n"));
                    // Refuse "done" if the task looks like a create/write but no write happened.
                    if terminal {
                        if matches!(op, Op::Done { .. }) && !wrote && task_implies_write(task) {
                            print_card(&Card::Fix(
                                "no write/patch tool ran yet — emit {\"op\":\"write\",...} then done"
                                    .into(),
                            ));
                            transcript.push_str(
                                "\nSYSTEM: You claimed done but no write/patch executed. Emit a real write tool.\n",
                            );
                            finished = false;
                            break;
                        }
                        finished = true;
                        break;
                    }
                    if matches!(op, Op::Run { .. }) && result.contains("EXIT ") {
                        if let Some(code) = parse_exit(&result) {
                            if code != 0 {
                                print_card(&Card::Fix(
                                    "command failed — will patch surgically next round".into(),
                                ));
                                session.last_act_error = Some(result.clone());
                                break;
                            }
                        }
                    }
                }
            }
        }

        transcript.push_str(&format!("\nASSISTANT:\n{raw}\n\nRESULTS:\n{round_report}"));

        if finished {
            println!();
            println!(
                "  {}",
                LumenTheme::success_style().paint("✦ Forge · session complete")
            );
            println!();
            session.skip_next_reflect = true;
            return Ok(());
        }

        transcript.push_str(
            "Continue. Prefer fix→patch→run if errors. End with done + recap when finished.\n",
        );
    }

    print_card(&Card::Fail(
        "round limit — stop (no runaway). Re-run forge with a narrower task.".into(),
    ));
    session.skip_next_reflect = true;
    Ok(())
}

enum SessionConsent {
    Allow,
    Yolo,
    Deny,
}

fn ask_session_start(task: &str) -> LumenResult<SessionConsent> {
    if !tty::stdin_is_tty() {
        // Scripts: require explicit yolo at call site; default deny session mutations.
        eprintln!(
            "  {}",
            LumenTheme::warn_style()
                .paint("non-TTY · use: forge --yolo <task>  to auto-approve tools")
        );
        return Ok(SessionConsent::Allow); // still Ask per-tool → denies without TTY
    }
    println!(
        "  {} {}",
        LumenTheme::warn_style().paint("allow"),
        LumenTheme::body().paint("Forge coding session?")
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("│"),
        LumenTheme::muted().paint(truncate(task, 120))
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("│"),
        LumenTheme::muted().paint("may read files, then ask before each edit/run · snapshot first")
    );
    print!(
        "  {} ",
        LumenTheme::accent().paint("[Enter]=start  yolo=auto  n=cancel ▸")
    );
    let _ = io::stdout().flush();
    let a = read_user_line()?;
    Ok(match a.as_str() {
        "" | "y" | "yes" | "s" | "start" | "ok" => SessionConsent::Allow,
        "a" | "yolo" | "all" | "!" => SessionConsent::Yolo,
        _ => SessionConsent::Deny,
    })
}

/// Read one line from stdin (must not be called while REPL holds StdinLock).
fn read_user_line() -> LumenResult<String> {
    let mut buf = String::new();
    io::stdin()
        .read_line(&mut buf)
        .map_err(|e| LumenError::Other(format!("input: {e}")))?;
    Ok(buf.trim().to_lowercase())
}

enum ToolDecision {
    Allow,
    Deny,
    StopSession,
}

fn op_needs_ask(op: &Op, ask_reads: bool) -> bool {
    match op {
        Op::Read { .. } | Op::List { .. } | Op::Search { .. } => ask_reads,
        Op::Write { .. } | Op::Patch { .. } | Op::Run { .. } => true,
        Op::Done { .. } | Op::Fail { .. } => false,
    }
}

fn op_preview(op: &Op) -> String {
    match op {
        Op::Read { path } => format!("read {path}"),
        Op::List { path } => format!("list {path}"),
        Op::Search { pattern, path } => format!("search `{pattern}` in {path}"),
        Op::Write { path, content } => format!("write {path} ({} bytes)", content.len()),
        Op::Patch { path, old, new } => {
            format!(
                "patch {path} (old {} chars → new {} chars)",
                old.len(),
                new.len()
            )
        }
        Op::Run { cmd } => format!("run `{cmd}`"),
        Op::Done { summary } => format!("done: {summary}"),
        Op::Fail { reason } => format!("fail: {reason}"),
    }
}

fn ask_tool(op: &Op, gate: &mut GateMode, ask_reads: bool) -> LumenResult<ToolDecision> {
    if !op_needs_ask(op, ask_reads) {
        return Ok(ToolDecision::Allow);
    }
    match *gate {
        GateMode::AllowAll => return Ok(ToolDecision::Allow),
        GateMode::DenyAll => return Ok(ToolDecision::Deny),
        GateMode::Ask => {}
    }

    // Propose card before ask
    match op {
        Op::Write { path, content } => {
            print_card(&Card::Status(format!(
                "propose write {path} ({} bytes)",
                content.len()
            )));
            let preview: String = content.lines().take(6).collect::<Vec<_>>().join("\n");
            if !preview.is_empty() {
                for line in preview.lines() {
                    println!(
                        "  {} {}",
                        LumenTheme::muted().paint("│"),
                        LumenTheme::muted().paint(truncate(line, 100))
                    );
                }
            }
        }
        Op::Patch { path, old, new } => {
            print_card(&Card::Status(format!("propose patch {path}")));
            println!(
                "  {} - {}",
                LumenTheme::error_style().paint("│"),
                LumenTheme::muted().paint(truncate(old, 100))
            );
            println!(
                "  {} + {}",
                LumenTheme::success_style().paint("│"),
                LumenTheme::muted().paint(truncate(new, 100))
            );
        }
        Op::Run { cmd } => {
            print_card(&Card::Status(format!("propose run `{cmd}`")));
        }
        Op::Read { path } => {
            print_card(&Card::Status(format!("propose read {path}")));
        }
        Op::List { path } => {
            print_card(&Card::Status(format!("propose list {path}")));
        }
        Op::Search { pattern, path } => {
            print_card(&Card::Status(format!(
                "propose search `{pattern}` in {path}"
            )));
        }
        _ => {}
    }

    if !tty::stdin_is_tty() {
        eprintln!(
            "  {}",
            LumenTheme::warn_style()
                .paint("non-TTY · mutation denied (pass --yolo to auto-approve)")
        );
        return Ok(ToolDecision::Deny);
    }

    print!(
        "  {} ",
        LumenTheme::accent().paint("allow tool? [Enter]=yes  n=no  a=all  d=deny-all ▸")
    );
    let _ = io::stdout().flush();
    let a = read_user_line()?;
    Ok(match a.as_str() {
        "" | "y" | "yes" | "ok" => {
            println!("  {}", LumenTheme::success_style().paint("allowed"));
            ToolDecision::Allow
        }
        "a" | "all" | "yolo" | "!" => {
            *gate = GateMode::AllowAll;
            println!(
                "  {}",
                LumenTheme::warn_style().paint("allowed · yolo for rest of session")
            );
            ToolDecision::Allow
        }
        "d" | "deny" | "deny-all" | "stop" => {
            *gate = GateMode::DenyAll;
            println!(
                "  {}",
                LumenTheme::error_style().paint("deny-all · session mutations off")
            );
            ToolDecision::StopSession
        }
        _ => {
            println!("  {}", LumenTheme::warn_style().paint("denied"));
            ToolDecision::Deny
        }
    })
}

fn ensure_provider(session: &mut ShellSession) -> LumenResult<()> {
    if session.watcher_provider == providers::ProviderKind::Off {
        session.watcher_provider = providers::ProviderKind::Ollama;
        session.watcher_model = providers::default_model(session.watcher_provider).into();
        session.config.watcher_provider = "ollama".into();
        session.config.watcher_model = session.watcher_model.clone();
        session.watcher_enabled = true;
    }
    Ok(())
}

fn load_rules_snippet(cwd: &std::path::Path) -> String {
    for name in ["AGENTS.md", "Agents.md", ".forge/rules.md"] {
        let p = cwd.join(name);
        if p.is_file() {
            if let Ok(t) = fs::read_to_string(&p) {
                return truncate(&t, 8_000);
            }
        }
    }
    "(none)".into()
}

#[derive(Debug, Clone)]
struct Event {
    kind: String,
    text: String,
    path: Option<String>,
}

#[derive(Debug, Clone)]
enum Op {
    Read {
        path: String,
    },
    List {
        path: String,
    },
    Search {
        pattern: String,
        path: String,
    },
    Write {
        path: String,
        content: String,
    },
    Patch {
        path: String,
        old: String,
        new: String,
    },
    Run {
        cmd: String,
    },
    Done {
        summary: String,
    },
    Fail {
        reason: String,
    },
}

#[derive(Debug)]
enum StreamItem {
    Event(Event),
    Op(Op),
}

fn parse_stream(raw: &str) -> Vec<StreamItem> {
    let mut out = Vec::new();
    // Also accept JSON objects that span one line inside fences / prose.
    for line in raw.lines() {
        let line = line
            .trim()
            .trim_start_matches(['`', '-', '*', '•'])
            .trim()
            .trim_end_matches('`');
        if line.is_empty() || line.starts_with("```") {
            continue;
        }
        let Some(start) = line.find('{') else {
            continue;
        };
        let end = match line.rfind('}') {
            Some(i) if i > start => i + 1,
            _ => continue,
        };
        let json_str = &line[start..end];
        let Ok(v) = serde_json::from_str::<Json>(json_str) else {
            continue;
        };

        // Small models often put tools under "event":"write" — promote to real ops.
        if let Some(ev) = v.get("event").and_then(|e| e.as_str()) {
            let ev_l = ev.to_lowercase();
            if matches!(
                ev_l.as_str(),
                "write" | "patch" | "read" | "run" | "list" | "search" | "done" | "fail"
            ) {
                if let Some(op) = coerce_tool_json(&v, &ev_l) {
                    out.push(StreamItem::Op(op));
                    continue;
                }
            }
            let text = v
                .get("text")
                .or_else(|| v.get("summary"))
                .or_else(|| v.get("message"))
                .and_then(|t| t.as_str())
                .unwrap_or("")
                .to_string();
            // Ignore fake success events without tools.
            if matches!(ev_l.as_str(), "worked" | "recap" | "done")
                && v.get("path").is_none()
                && v.get("content").is_none()
            {
                // still show as event for UX, but engine won't treat as completion alone
            }
            let path = v
                .get("path")
                .and_then(|p| p.as_str())
                .map(|s| s.to_string());
            out.push(StreamItem::Event(Event {
                kind: ev_l,
                text,
                path,
            }));
            continue;
        }

        // {"task":"write", "path":..., "content":...} (model mistake)
        if let Some(task) = v.get("task").and_then(|t| t.as_str()) {
            let t = task.to_lowercase();
            if matches!(t.as_str(), "write" | "patch" | "read" | "run") {
                if let Some(op) = coerce_tool_json(&v, &t) {
                    out.push(StreamItem::Op(op));
                    continue;
                }
            }
        }

        let op = v.get("op").and_then(|o| o.as_str()).unwrap_or("");
        match op {
            "read" => {
                if let Some(p) = v.get("path").and_then(|x| x.as_str()) {
                    out.push(StreamItem::Op(Op::Read {
                        path: p.to_string(),
                    }));
                }
            }
            "list" | "ls" => {
                let p = v
                    .get("path")
                    .and_then(|x| x.as_str())
                    .unwrap_or(".")
                    .to_string();
                out.push(StreamItem::Op(Op::List { path: p }));
            }
            "search" | "grep" => {
                if let Some(pat) = v.get("pattern").and_then(|x| x.as_str()) {
                    let p = v
                        .get("path")
                        .and_then(|x| x.as_str())
                        .unwrap_or(".")
                        .to_string();
                    out.push(StreamItem::Op(Op::Search {
                        pattern: pat.to_string(),
                        path: p,
                    }));
                }
            }
            "write" => {
                if let (Some(p), Some(c)) = (
                    v.get("path").and_then(|x| x.as_str()),
                    v.get("content").and_then(|x| x.as_str()),
                ) {
                    out.push(StreamItem::Op(Op::Write {
                        path: p.to_string(),
                        content: c.to_string(),
                    }));
                }
            }
            "patch" => {
                if let (Some(p), Some(old), Some(new)) = (
                    v.get("path").and_then(|x| x.as_str()),
                    v.get("old").and_then(|x| x.as_str()),
                    v.get("new").and_then(|x| x.as_str()),
                ) {
                    out.push(StreamItem::Op(Op::Patch {
                        path: p.to_string(),
                        old: old.to_string(),
                        new: new.to_string(),
                    }));
                }
            }
            "run" => {
                if let Some(c) = v
                    .get("cmd")
                    .or_else(|| v.get("command"))
                    .and_then(|x| x.as_str())
                {
                    out.push(StreamItem::Op(Op::Run { cmd: c.to_string() }));
                }
            }
            "done" => {
                let s = v
                    .get("summary")
                    .and_then(|x| x.as_str())
                    .unwrap_or("done")
                    .to_string();
                out.push(StreamItem::Op(Op::Done { summary: s }));
            }
            "fail" => {
                let s = v
                    .get("reason")
                    .and_then(|x| x.as_str())
                    .unwrap_or("failed")
                    .to_string();
                out.push(StreamItem::Op(Op::Fail { reason: s }));
            }
            _ => {}
        }
    }
    out
}

/// Coerce model mistakes (`event`/`task` as tool name) into real ops.
fn coerce_tool_json(v: &Json, kind: &str) -> Option<Op> {
    match kind {
        "write" => {
            let path = v.get("path")?.as_str()?.to_string();
            let content = v
                .get("content")
                .or_else(|| v.get("text"))
                .and_then(|c| c.as_str())?
                .to_string();
            // Reject parent-dir escapes from confused models
            if path.contains("..") {
                return None;
            }
            Some(Op::Write { path, content })
        }
        "patch" => {
            let path = v.get("path")?.as_str()?.to_string();
            if path.contains("..") {
                return None;
            }
            Some(Op::Patch {
                path,
                old: v.get("old")?.as_str()?.to_string(),
                new: v
                    .get("new")
                    .or_else(|| v.get("content"))
                    .and_then(|x| x.as_str())?
                    .to_string(),
            })
        }
        "read" => Some(Op::Read {
            path: v.get("path")?.as_str()?.to_string(),
        }),
        "list" => Some(Op::List {
            path: v
                .get("path")
                .and_then(|p| p.as_str())
                .unwrap_or(".")
                .to_string(),
        }),
        "search" => Some(Op::Search {
            pattern: v.get("pattern")?.as_str()?.to_string(),
            path: v
                .get("path")
                .and_then(|p| p.as_str())
                .unwrap_or(".")
                .to_string(),
        }),
        "run" => Some(Op::Run {
            cmd: v
                .get("cmd")
                .or_else(|| v.get("command"))
                .or_else(|| v.get("text"))
                .and_then(|c| c.as_str())?
                .to_string(),
        }),
        "done" => Some(Op::Done {
            summary: v
                .get("summary")
                .or_else(|| v.get("text"))
                .and_then(|s| s.as_str())
                .unwrap_or("done")
                .to_string(),
        }),
        "fail" => Some(Op::Fail {
            reason: v
                .get("reason")
                .or_else(|| v.get("text"))
                .and_then(|s| s.as_str())
                .unwrap_or("failed")
                .to_string(),
        }),
        _ => None,
    }
}

fn event_to_card(ev: &Event) -> Card {
    match ev.kind.as_str() {
        "thought" | "thinking" | "reason" => Card::Thought(ev.text.clone()),
        "task" | "plan" | "step" => Card::Task(ev.text.clone()),
        "worked" | "ok" | "success" => Card::Worked(ev.text.clone()),
        "fix" | "repair" | "error" => Card::Fix(ev.text.clone()),
        "recap" | "summary" => Card::Recap(ev.text.clone()),
        "tip" | "hint" | "note" => Card::Tip(ev.text.clone()),
        "question" | "ask" => Card::Question(ev.text.clone()),
        "edit" => Card::Edit {
            path: ev.path.clone().unwrap_or_else(|| "…".into()),
            detail: ev.text.clone(),
        },
        "read" => Card::Read {
            path: ev.path.clone().unwrap_or_else(|| "…".into()),
            detail: ev.text.clone(),
        },
        other => Card::Thought(format!("{other}: {}", ev.text)),
    }
}

fn result_card(op: &Op, result: &str) -> Option<Card> {
    match op {
        Op::Run { .. } => {
            if let Some(code) = parse_exit(result) {
                if code == 0 {
                    Some(Card::Worked("command exited 0".into()))
                } else {
                    Some(Card::Fix(format!("command exited {code}")))
                }
            } else {
                None
            }
        }
        Op::Done { summary } => Some(Card::Recap(summary.clone())),
        Op::Fail { reason } => Some(Card::Fail(reason.clone())),
        _ => None,
    }
}

fn parse_exit(result: &str) -> Option<i32> {
    result
        .lines()
        .find_map(|l| l.strip_prefix("EXIT "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|c| c.parse().ok())
}

fn apply_op(
    session: &mut ShellSession,
    op: &Op,
    wrote: &mut bool,
) -> LumenResult<(Card, String, bool)> {
    match op {
        Op::Read { path } => {
            let p = resolve_path(session, path)?;
            let data = fs::read(&p).map_err(|e| LumenError::Other(format!("read: {e}")))?;
            let text = if data.len() > MAX_READ {
                format!(
                    "{}… [{} bytes]",
                    String::from_utf8_lossy(&data[..MAX_READ]),
                    data.len()
                )
            } else {
                String::from_utf8_lossy(&data).into_owned()
            };
            let detail = format!("{} bytes · {} lines", data.len(), text.lines().count());
            Ok((
                Card::Read {
                    path: path.clone(),
                    detail,
                },
                text,
                false,
            ))
        }
        Op::List { path } => {
            let p = resolve_path(session, path)?;
            let mut names = Vec::new();
            if let Ok(rd) = fs::read_dir(&p) {
                for e in rd.filter_map(|x| x.ok()).take(40) {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        names.push(format!("{n}/"));
                    } else {
                        names.push(n);
                    }
                }
            }
            let body = names.join("\n");
            Ok((
                Card::Read {
                    path: path.clone(),
                    detail: format!("{} entries", names.len()),
                },
                body,
                false,
            ))
        }
        Op::Search { pattern, path } => {
            let root = resolve_path(session, path)?;
            let mut hits = Vec::new();
            walk_search(&root, pattern, &mut hits, &root);
            let body = if hits.is_empty() {
                format!("(no matches for `{pattern}`)")
            } else {
                hits.join("\n")
            };
            Ok((
                Card::Read {
                    path: format!("search `{pattern}`"),
                    detail: format!("{} hits", hits.len().min(40)),
                },
                body,
                false,
            ))
        }
        Op::Write { path, content } => {
            if content.len() > MAX_WRITE {
                return Ok((
                    Card::Fail(format!(
                        "write refused — too large ({} bytes)",
                        content.len()
                    )),
                    "REFUSED".into(),
                    false,
                ));
            }
            let p = resolve_path(session, path)?;
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, content)?;
            *wrote = true;
            Ok((
                Card::Edit {
                    path: path.clone(),
                    detail: format!("wrote {} bytes", content.len()),
                },
                format!("OK write {}", p.display()),
                false,
            ))
        }
        Op::Patch { path, old, new } => {
            let p = resolve_path(session, path)?;
            let raw = fs::read_to_string(&p)
                .map_err(|e| LumenError::Other(format!("patch read: {e}")))?;
            if !raw.contains(old) {
                return Ok((
                    Card::Fix(format!("patch {path} — old snippet not found")),
                    "FAIL: old not found".into(),
                    false,
                ));
            }
            let n = raw.matches(old).count();
            if n != 1 {
                return Ok((
                    Card::Fix(format!("patch {path} — snippet matches {n} times")),
                    format!("FAIL: {n} matches"),
                    false,
                ));
            }
            fs::write(&p, raw.replacen(old, new, 1))?;
            *wrote = true;
            Ok((
                Card::Edit {
                    path: path.clone(),
                    detail: "patched 1 site".into(),
                },
                "OK patch".into(),
                false,
            ))
        }
        Op::Run { cmd } => {
            if is_blocked_cmd(cmd) {
                return Ok((
                    Card::Fail(format!("blocked command: {cmd}")),
                    "REFUSED".into(),
                    false,
                ));
            }
            let t0 = Instant::now();
            let output = run_cmd(session, cmd)?;
            let ms = t0.elapsed().as_millis();
            let body = format!(
                "EXIT {} ({ms}ms)\n{}",
                output.status,
                truncate(
                    &format!("stdout:\n{}\nstderr:\n{}", output.stdout, output.stderr),
                    MAX_RUN_OUT
                )
            );
            if output.status != 0 {
                session.last_act_error = Some(body.clone());
                session.last_cmd_error = Some(body.clone());
            }
            Ok((
                Card::Run {
                    cmd: cmd.clone(),
                    detail: format!("exit {} · {ms}ms", output.status),
                },
                body,
                false,
            ))
        }
        Op::Done { summary } => Ok((Card::Recap(summary.clone()), summary.clone(), true)),
        Op::Fail { reason } => Ok((Card::Fail(reason.clone()), reason.clone(), true)),
    }
}

struct CmdOut {
    status: i32,
    stdout: String,
    stderr: String,
}

fn run_cmd(session: &ShellSession, cmd: &str) -> LumenResult<CmdOut> {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("cmd");
        c.arg("/C").arg(cmd);
        c
    };
    #[cfg(not(windows))]
    let mut c = {
        let mut c = Command::new("sh");
        c.arg("-c").arg(cmd);
        c
    };
    c.current_dir(&session.cwd);
    let out = c
        .output()
        .map_err(|e| LumenError::Other(format!("spawn: {e}")))?;
    Ok(CmdOut {
        status: out.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

fn resolve_path(session: &ShellSession, path: &str) -> LumenResult<PathBuf> {
    let p = PathBuf::from(path);
    if path.contains("..") {
        // Reject parent traversal in the raw string early.
        for c in p.components() {
            if matches!(c, Component::ParentDir) {
                return Err(LumenError::Other("path escapes workspace".into()));
            }
        }
    }
    if p.is_absolute() {
        Ok(p)
    } else {
        Ok(session.cwd.join(path))
    }
}

fn walk_search(
    dir: &std::path::Path,
    pattern: &str,
    hits: &mut Vec<String>,
    root: &std::path::Path,
) {
    if hits.len() >= 40 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for ent in rd.filter_map(|e| e.ok()) {
        if hits.len() >= 40 {
            break;
        }
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().into_owned();
        if name == "target" || name == ".git" || name == "node_modules" {
            continue;
        }
        if p.is_dir() {
            walk_search(&p, pattern, hits, root);
        } else if p.is_file() {
            if let Ok(text) = fs::read_to_string(&p) {
                if text.len() > 200_000 {
                    continue;
                }
                let rel = p.strip_prefix(root).unwrap_or(&p);
                for (i, line) in text.lines().enumerate() {
                    if hits.len() >= 40 {
                        break;
                    }
                    if line.contains(pattern) {
                        hits.push(format!("{}:{}:{}", rel.display(), i + 1, line.trim()));
                    }
                }
            }
        }
    }
}

fn is_blocked_cmd(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    [
        "rm -rf /",
        "format c:",
        "del /s /q c:\\",
        "git push --force",
        "git push -f",
        "shutdown",
        "mkfs.",
    ]
    .iter()
    .any(|p| c.contains(p))
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max])
    }
}

fn task_implies_write(task: &str) -> bool {
    let t = task.to_lowercase();
    t.contains("create")
        || t.contains("write")
        || t.contains("add a file")
        || t.contains("make a file")
        || t.contains(".md")
        || t.contains(".rs")
        || t.contains(".txt")
        || t.contains("hello.md")
        || t.contains("file ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_and_ops() {
        let raw = r#"
{"event":"thought","text":"scan layout"}
{"event":"task","text":"read main"}
{"op":"read","path":"src/main.rs"}
{"op":"done","summary":"ok"}
"#;
        let items = parse_stream(raw);
        assert!(items.len() >= 3);
    }
}
