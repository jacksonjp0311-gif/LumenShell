//! Surgical act mode — mind can write/fix/run when requested.
//!
//! Default mind is observe-only. `phi act` / `phi fix` arms a short tool loop:
//! read → patch/write → run → on error freeze → analyze → fix → continue.
//!
//! Cortex is the "quick weapon": durable decisions/preferences/insights injected
//! every turn so the mind does not re-learn the project.

use std::fs;
use std::io::Write;
use std::path::{Component, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::Value as Json;

use crate::error::{LumenError, LumenResult};
use crate::mind_anim;
use crate::permissions::Scope;
use crate::providers::{self, GenOpts};
use crate::shell::ShellSession;
use crate::snapshot::SnapshotStore;
use crate::theme::LumenTheme;

const MAX_ROUNDS: usize = 8;
const MAX_WRITE_BYTES: usize = 64 * 1024;
const MAX_READ_BYTES: usize = 48 * 1024;
const MAX_RUN_OUTPUT: usize = 6_000;

fn system_act(mind: &str) -> String {
    format!(
        r#"You are {mind} in SURGICAL ACT mode inside LumenShell.
You MAY change files and run commands — but only via tool lines below.
Be precise. Smallest change that works. Prefer patch over full rewrite.
{align}
Output ONLY tool lines (one JSON object per line). No markdown fences. No prose except inside JSON fields.

Tools:
{{"op":"read","path":"relative/or/abs"}}
{{"op":"write","path":"...","content":"full file text"}}
{{"op":"patch","path":"...","old":"exact old snippet","new":"replacement"}}
{{"op":"run","cmd":"shell command"}}
{{"op":"done","summary":"one line what you did"}}
{{"op":"fail","reason":"why blocked"}}

Rules:
- Stay inside the workspace when possible.
- Never delete whole trees. No rm -rf / format / force-push.
- On error output: freeze, read the error, patch surgically, re-run.
- Use CORTEX MEMORY and NEXUS ALIGNMENT as a quick weapon — honor past decisions/preferences.
- Max a few tools per turn; you will get results and another turn."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

/// Run a governed act loop for an explicit user task.
pub fn run_task(session: &mut ShellSession, task: &str) -> LumenResult<()> {
    ensure_ready(session)?;
    let mind = session.mind_name();
    println!(
        "  {} {}",
        LumenTheme::aloe_bold().paint(format!("◈ {mind} · act")),
        LumenTheme::muted().paint("surgical · cortex armed")
    );
    println!("  {}", LumenTheme::body().paint(format!("task: {task}")));

    // Safety snap before first mutation opportunity
    maybe_snapshot(session, "pre-act", task)?;

    let _ = crate::nexus::record_touch(
        session,
        crate::nexus::TouchSurface::Act,
        task,
        "act session start",
    );
    let nexus = crate::nexus::compress_for_ai(session, crate::nexus::TouchSurface::Act, task);
    let mut transcript = String::new();
    transcript.push_str(&format!("TASK:\n{task}\n\n"));
    transcript.push_str(&format!(
        "CWD: {}\n{nexus}\nBegin. Emit tool JSON lines.\n",
        session.cwd.display()
    ));

    let mut wrote_anything = false;

    for round in 1..=MAX_ROUNDS {
        println!(
            "  {}",
            LumenTheme::muted().paint(format!("── round {round}/{MAX_ROUNDS} ──"))
        );

        let system = system_act(&mind);
        let model = session.watcher_model.clone();
        let provider = session.watcher_provider;
        let endpoint = session.watcher_endpoint.clone();
        let user = transcript.clone();

        let raw = mind_anim::with_helix(&mind, || {
            providers::complete_opts(provider, &model, &system, &user, &endpoint, GenOpts::act())
        })
        .map_err(LumenError::Other)?;

        let ops = parse_ops(&raw);
        if ops.is_empty() {
            println!(
                "  {}",
                LumenTheme::warn_style().paint("no tools parsed — showing raw mind output")
            );
            for line in raw.lines().take(12) {
                println!("  {}", LumenTheme::muted().paint(line));
            }
            transcript.push_str(&format!(
                "\nASSISTANT (invalid tools):\n{raw}\n\nEmit valid JSON tool lines only.\n"
            ));
            continue;
        }

        let mut round_report = String::new();
        let mut done = false;

        for op in ops {
            let (label, result) = apply_op(session, &op, &mut wrote_anything)?;
            append_receipt(session, round, &label, &result)?;
            println!(
                "  {} {}",
                LumenTheme::accent().paint(format!("→ {label}")),
                LumenTheme::muted().paint(truncate(&result, 120))
            );
            round_report.push_str(&format!("OP {label}\nRESULT:\n{result}\n\n"));

            if matches!(op, ToolOp::Done { .. } | ToolOp::Fail { .. }) {
                done = true;
                break;
            }

            // Error freeze: if run failed, stop applying more tools this round
            // so the mind sees the failure next turn.
            if matches!(op, ToolOp::Run { .. }) && result.starts_with("EXIT ") {
                let code = parse_exit_code(&result).unwrap_or(1);
                if code != 0 {
                    println!(
                        "  {}",
                        LumenTheme::warn_style()
                            .paint("freeze · error captured · mind will fix surgically")
                    );
                    session.last_act_error = Some(result.clone());
                    break;
                }
            }
        }

        transcript.push_str(&format!(
            "\nASSISTANT TOOLS:\n{raw}\n\nRESULTS:\n{round_report}"
        ));
        if done {
            // Completion is a receipt, not self-validation. The human can
            // promote a result with `phi learn` after reviewing the outcome.
            println!(
                "  {}",
                LumenTheme::success_style().paint(format!("◈ {mind} · act complete"))
            );
            return Ok(());
        }

        transcript
            .push_str("Continue. If there was an error: patch surgically, re-run, then done.\n");
    }

    println!(
        "  {}",
        LumenTheme::warn_style().paint("act hit round limit — stop (no runaway)")
    );
    Ok(())
}

/// Fix the last captured error (or task = "fix last failure").
pub fn run_fix(session: &mut ShellSession, hint: &str) -> LumenResult<()> {
    let err = session
        .last_act_error
        .clone()
        .or_else(|| session.last_cmd_error.clone())
        .unwrap_or_else(|| "no captured error — describe the failure in the task".into());
    let task = if hint.trim().is_empty() {
        format!("Fix this error surgically and re-verify:\n{err}")
    } else {
        format!("{hint}\n\nError context:\n{err}")
    };
    run_task(session, &task)
}

fn ensure_ready(session: &mut ShellSession) -> LumenResult<()> {
    if session.watcher_provider == crate::providers::ProviderKind::Off {
        session.watcher_provider = crate::providers::ProviderKind::Ollama;
        session.watcher_model = providers::default_model(session.watcher_provider).into();
        session.config.watcher_provider = "ollama".into();
        session.config.watcher_model = session.watcher_model.clone();
    }
    session.watcher_enabled = true;
    session.config.watcher_enabled = true;
    let _ = session.config.save();
    // Agent authority is independent from the underlying capabilities. Revoking
    // it stops model-directed work without disabling normal shell operations.
    session.permissions.require(Scope::Agent)?;
    // Need filesystem + process for real work.
    session.permissions.require(Scope::Filesystem)?;
    session.permissions.require(Scope::Process)?;
    Ok(())
}

fn maybe_snapshot(session: &ShellSession, label: &str, note: &str) -> LumenResult<()> {
    let store = SnapshotStore::for_workspace(&session.cwd);
    match store.create(&session.cwd, label, note, None) {
        Ok(m) => {
            println!(
                "  {} {}",
                LumenTheme::muted().paint("snapshot"),
                LumenTheme::accent().paint(m.id)
            );
            Ok(())
        }
        Err(e) => Err(LumenError::Other(format!(
            "act refused: safety snapshot failed: {e}"
        ))),
    }
}

#[derive(Debug, Clone)]
enum ToolOp {
    Read {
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

fn parse_ops(raw: &str) -> Vec<ToolOp> {
    let mut ops = Vec::new();
    for line in raw.lines() {
        let line = line.trim().trim_start_matches(['`', '-', '*', '•']).trim();
        if line.is_empty() {
            continue;
        }
        // Allow fenced accidental lines
        if line.starts_with("```") {
            continue;
        }
        // Find JSON object on the line
        let json_str = if let Some(start) = line.find('{') {
            &line[start..]
        } else {
            continue;
        };
        let v: Json = match serde_json::from_str(json_str) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let op = v.get("op").and_then(|o| o.as_str()).unwrap_or("");
        match op {
            "read" => {
                if let Some(p) = v.get("path").and_then(|x| x.as_str()) {
                    ops.push(ToolOp::Read {
                        path: p.to_string(),
                    });
                }
            }
            "write" => {
                if let (Some(p), Some(c)) = (
                    v.get("path").and_then(|x| x.as_str()),
                    v.get("content").and_then(|x| x.as_str()),
                ) {
                    ops.push(ToolOp::Write {
                        path: p.to_string(),
                        content: c.to_string(),
                    });
                }
            }
            "patch" => {
                if let (Some(p), Some(old), Some(new)) = (
                    v.get("path").and_then(|x| x.as_str()),
                    v.get("old").and_then(|x| x.as_str()),
                    v.get("new").and_then(|x| x.as_str()),
                ) {
                    ops.push(ToolOp::Patch {
                        path: p.to_string(),
                        old: old.to_string(),
                        new: new.to_string(),
                    });
                }
            }
            "run" => {
                if let Some(c) = v.get("cmd").and_then(|x| x.as_str()) {
                    ops.push(ToolOp::Run { cmd: c.to_string() });
                }
            }
            "done" => {
                let s = v
                    .get("summary")
                    .and_then(|x| x.as_str())
                    .unwrap_or("done")
                    .to_string();
                ops.push(ToolOp::Done { summary: s });
            }
            "fail" => {
                let s = v
                    .get("reason")
                    .and_then(|x| x.as_str())
                    .unwrap_or("failed")
                    .to_string();
                ops.push(ToolOp::Fail { reason: s });
            }
            _ => {}
        }
    }
    ops
}

fn apply_op(
    session: &mut ShellSession,
    op: &ToolOp,
    wrote: &mut bool,
) -> LumenResult<(String, String)> {
    match op {
        ToolOp::Read { path } => {
            let p = resolve_path(session, path)?;
            let data = fs::read(&p).map_err(|e| LumenError::Other(format!("read: {e}")))?;
            let text = if data.len() > MAX_READ_BYTES {
                let s = String::from_utf8_lossy(&data[..MAX_READ_BYTES]);
                format!("{s}\n… [truncated {} bytes]", data.len())
            } else {
                String::from_utf8_lossy(&data).into_owned()
            };
            Ok((format!("read {}", p.display()), text))
        }
        ToolOp::Write { path, content } => {
            if content.len() > MAX_WRITE_BYTES {
                return Ok((
                    format!("write {path}"),
                    format!("REFUSED: content too large ({} bytes)", content.len()),
                ));
            }
            if is_blocked_path(path) {
                return Ok((format!("write {path}"), "REFUSED: blocked path".into()));
            }
            let p = resolve_path(session, path)?;
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, content)?;
            *wrote = true;
            Ok((
                format!("write {}", p.display()),
                format!("OK wrote {} bytes", content.len()),
            ))
        }
        ToolOp::Patch { path, old, new } => {
            if is_blocked_path(path) {
                return Ok((format!("patch {path}"), "REFUSED: blocked path".into()));
            }
            let p = resolve_path(session, path)?;
            let raw = fs::read_to_string(&p)
                .map_err(|e| LumenError::Other(format!("patch read: {e}")))?;
            if !raw.contains(old) {
                return Ok((
                    format!("patch {}", p.display()),
                    "FAIL: old snippet not found (make old exact)".into(),
                ));
            }
            let count = raw.matches(old).count();
            if count != 1 {
                return Ok((
                    format!("patch {}", p.display()),
                    format!("FAIL: old snippet matches {count} times — need unique context"),
                ));
            }
            let updated = raw.replacen(old, new, 1);
            if updated.len() > MAX_WRITE_BYTES * 2 {
                return Ok((
                    format!("patch {}", p.display()),
                    "REFUSED: result too large".into(),
                ));
            }
            fs::write(&p, updated)?;
            *wrote = true;
            Ok((format!("patch {}", p.display()), "OK patched 1 site".into()))
        }
        ToolOp::Run { cmd } => {
            if is_blocked_cmd(cmd) {
                return Ok((
                    format!("run {cmd}"),
                    "REFUSED: destructive/blocked command".into(),
                ));
            }
            let t0 = Instant::now();
            let output = run_shell_cmd(session, cmd)?;
            let ms = t0.elapsed().as_millis();
            let code = output.status;
            let body = format!(
                "EXIT {code} ({ms}ms)\nSTDOUT:\n{}\nSTDERR:\n{}",
                truncate(&output.stdout, MAX_RUN_OUTPUT / 2),
                truncate(&output.stderr, MAX_RUN_OUTPUT / 2)
            );
            if code != 0 {
                session.last_act_error = Some(body.clone());
                session.last_cmd_error = Some(body.clone());
            }
            Ok((format!("run `{cmd}`"), body))
        }
        ToolOp::Done { summary } => Ok(("done".into(), summary.clone())),
        ToolOp::Fail { reason } => Ok(("fail".into(), reason.clone())),
    }
}

struct CmdOut {
    status: i32,
    stdout: String,
    stderr: String,
}

fn run_shell_cmd(session: &ShellSession, cmd: &str) -> LumenResult<CmdOut> {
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
        .map_err(|e| LumenError::Other(format!("spawn failed: {e}")))?;
    Ok(CmdOut {
        status: out.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

fn resolve_path(session: &ShellSession, path: &str) -> LumenResult<PathBuf> {
    let p = PathBuf::from(path);
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(LumenError::Other(
            "act path refused: parent traversal".into(),
        ));
    }
    let root = fs::canonicalize(&session.cwd)
        .map_err(|e| LumenError::Other(format!("workspace resolve: {e}")))?;
    let candidate = if p.is_absolute() { p } else { root.join(p) };
    let checked = if candidate.exists() {
        fs::canonicalize(&candidate).map_err(|e| LumenError::Other(format!("path resolve: {e}")))?
    } else {
        let parent = candidate
            .parent()
            .ok_or_else(|| LumenError::Other("invalid path".into()))?;
        let canonical_parent = fs::canonicalize(parent)
            .map_err(|e| LumenError::Other(format!("parent must already exist: {e}")))?;
        canonical_parent.join(
            candidate
                .file_name()
                .ok_or_else(|| LumenError::Other("invalid file name".into()))?,
        )
    };
    if !checked.starts_with(&root) {
        return Err(LumenError::Other(
            "act path refused: outside workspace".into(),
        ));
    }
    Ok(checked)
}

fn is_blocked_path(path: &str) -> bool {
    let l = path.to_lowercase().replace('\\', "/");
    l.contains("/.ssh/")
        || l.ends_with(".ssh/id_rsa")
        || l.contains("/etc/passwd")
        || l.contains("sam.exe")
}

fn is_blocked_cmd(cmd: &str) -> bool {
    let l = cmd.to_lowercase();
    let bad = [
        "rm -rf /",
        "rm -rf /*",
        "format ",
        "mkfs",
        "del /s /q c:",
        "rd /s /q c:",
        "shutdown",
        "reboot",
        "git push --force",
        "git reset --hard",
        ":(){:|:&};:",
        "dd if=",
        "remove-item -recurse -force c:",
    ];
    if bad.iter().any(|b| l.contains(b)) {
        return true;
    }
    // Shell execution is verification-only. File mutation happens through the
    // sandboxed write/patch tools, never through an opaque command string.
    let separators = [
        ">",
        "|",
        "&&",
        ";",
        "set-content",
        "out-file",
        "remove-item",
        "del ",
        "copy ",
        "move ",
    ];
    if separators.iter().any(|s| l.contains(s)) {
        return true;
    }
    let head = l.split_whitespace().next().unwrap_or("");
    !matches!(
        head,
        "cargo" | "rustc" | "rg" | "git" | "dir" | "type" | "where" | "ollama"
    )
}

fn append_receipt(session: &ShellSession, round: usize, op: &str, result: &str) -> LumenResult<()> {
    let dir = crate::config::Config::data_dir()?.join("autonomy");
    fs::create_dir_all(&dir)?;
    let path = dir.join("receipts.jsonl");
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let status = if result.starts_with("REFUSED")
        || result.starts_with("FAIL")
        || result.starts_with("EXIT 1")
    {
        "rejected"
    } else {
        "observed"
    };
    let row = serde_json::json!({
        "id": uuid::Uuid::new_v4().to_string(),
        "at": chrono::Utc::now(),
        "round": round,
        "workspace": session.cwd,
        "operation": truncate(op, 500),
        "status": status,
        "result": truncate(result, 1000),
    });
    writeln!(file, "{row}")?;
    Ok(())
}

fn parse_exit_code(result: &str) -> Option<i32> {
    result
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("EXIT "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|code| code.parse::<i32>().ok())
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let prefix: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{prefix}…")
    }
}

/// Capture last command error for `phi fix` (called from REPL on failures).
pub fn note_cmd_error(session: &mut ShellSession, cmd: &str, err: &str) {
    let text = format!("cmd: {cmd}\n{err}");
    session.last_cmd_error = Some(truncate(&text, MAX_RUN_OUTPUT));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_declared_json_tools() {
        let ops = parse_ops("noise\n{\"op\":\"read\",\"path\":\"src/lib.rs\"}\n{\"op\":\"done\",\"summary\":\"ok\"}");
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[0], ToolOp::Read { .. }));
        assert!(matches!(ops[1], ToolOp::Done { .. }));
    }

    #[test]
    fn verification_command_gate_rejects_shell_mutation() {
        assert!(!is_blocked_cmd("cargo test"));
        assert!(!is_blocked_cmd("git diff"));
        assert!(is_blocked_cmd("cargo test && del src\\lib.rs"));
        assert!(is_blocked_cmd("powershell -c Get-ChildItem"));
    }

    #[test]
    fn parse_exit_code_parses_only_first_token() {
        assert_eq!(
            parse_exit_code("EXIT 0 (73ms)\nSTDOUT:\nSTDERR:\n"),
            Some(0)
        );
        assert_eq!(
            parse_exit_code("EXIT 1 (12ms)\nSTDOUT:\nSTDERR:\n"),
            Some(1)
        );
        assert_eq!(
            parse_exit_code("EXIT 101 (5ms)\nSTDOUT:\nSTDERR:\n"),
            Some(101)
        );
        assert_eq!(parse_exit_code("EXIT 0\nSTDOUT:\nSTDERR:\n"), Some(0));
        assert_eq!(
            parse_exit_code("EXIT 42 (0ms)\nSTDOUT:\nSTDERR:\n"),
            Some(42)
        );
        assert_eq!(
            parse_exit_code("EXIT -1 (1ms)\nSTDOUT:\nSTDERR:\n"),
            Some(-1)
        );
        assert_eq!(parse_exit_code("EXIT abc (1ms)\nSTDOUT:\nSTDERR:\n"), None);
        assert_eq!(parse_exit_code("STDOUT:\nSTDERR:\n"), None);
    }

    #[test]
    fn freeze_gate_treats_exit_0_as_success() {
        let result = "EXIT 0 (73ms)\nSTDOUT:\nhello\nSTDERR:\n";
        assert_eq!(parse_exit_code(result), Some(0));
        assert!(parse_exit_code(result).unwrap_or(1) == 0);
    }

    #[test]
    fn freeze_gate_treats_nonzero_as_failure() {
        assert_eq!(
            parse_exit_code("EXIT 1 (12ms)\nSTDOUT:\nSTDERR:\n"),
            Some(1)
        );
        assert_eq!(
            parse_exit_code("EXIT 101 (5ms)\nSTDOUT:\nSTDERR:\n"),
            Some(101)
        );
        assert_ne!(
            parse_exit_code("EXIT 1 (12ms)\nSTDOUT:\nSTDERR:\n").unwrap_or(0),
            0
        );
        assert_ne!(
            parse_exit_code("EXIT 101 (5ms)\nSTDOUT:\nSTDERR:\n").unwrap_or(0),
            0
        );
    }
}

/// Run a bounded recursive evolution loop.
///
/// This is intentionally finite. Each cycle re-enters the existing surgical
/// act path, which creates a safety snapshot and records operation receipts.
/// A cycle stops immediately when act mode records a failure.
pub fn run_recursive_task(session: &mut ShellSession, task: &str) -> LumenResult<()> {
    const MAX_EVOLUTION_CYCLES: usize = 3;
    let mind = session.mind_name();

    println!(
        "  {}",
        LumenTheme::heading().paint(format!(
            "NEMO {mind} - governed recursive evolution - {MAX_EVOLUTION_CYCLES} cycles maximum"
        ))
    );

    for cycle in 1..=MAX_EVOLUTION_CYCLES {
        session.last_act_error = None;
        println!(
            "  {}",
            LumenTheme::accent().paint(format!(
                "== evolution cycle {cycle}/{MAX_EVOLUTION_CYCLES} =="
            ))
        );

        let cycle_task = format!(
            r#"GOVERNED SELF-IMPROVEMENT DIRECTIVE

Primary objective:
{task}

Cycle:
{cycle}/{MAX_EVOLUTION_CYCLES}

Required method:
1. Read the repository state, relevant source, tests, AGENTS.md, and existing Cortex guidance.
2. Identify exactly one highest-value improvement connected to the objective.
3. State the falsifiable success condition internally before mutation.
4. Make the smallest reversible change.
5. Run formatting, focused tests, then broader validation when affordable.
6. On any failure, freeze, inspect evidence, repair once, and re-run.
7. Preserve existing permissions, security boundaries, snapshots, audit trails, and API-key secrecy.
8. Never weaken tests or silence warnings merely to pass.
9. Never modify the recursion ceiling or grant yourself permissions.
10. Finish with a concise evidence-based receipt. A model assertion is not validation.

Do not begin another independent feature in this cycle."#
        );

        run_task(session, &cycle_task)?;

        if session.last_act_error.is_some() {
            println!(
                "  {}",
                LumenTheme::warn_style().paint(
                    "recursive evolution stopped because a validation or tool failure was captured"
                )
            );
            break;
        }
    }

    println!(
        "  {}",
        LumenTheme::success_style()
            .paint("governed recursion complete - human review required before durable learning")
    );
    Ok(())
}
