//! `forge` — coding agent in Lumen chat (Grok Build–style stream + explicit asks).
//!
//! Default path runs **in-process** with thought/task/edit/worked/recap cards.
//! **Write / patch / run require explicit approval** (Enter = allow), like agent CLIs.
//! Use `--yolo` only when you want auto-approve.
//! Use `forge ext …` to shell out to the standalone Desktop/Forge binary.

use std::env;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::forge_stream::ForgeOpts;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(ForgeCmd));
}

struct ForgeCmd;
impl LumenCommand for ForgeCmd {
    fn name(&self) -> &str {
        "forge"
    }
    fn summary(&self) -> &str {
        "Forge coding agent — asks before edit/run (thought · task · recap)"
    }
    fn help(&self) -> &str {
        "forge <task>              code in Lumen (asks before each edit/run)\n\
         forge --yolo <task>       auto-approve tools (like Grok yolo)\n\
         forge code <task>         same as forge <task>\n\
         forge fix [hint]          fix last failure (still asks)\n\
         forge init                initialize Rust-native Forge state\n\
         forge workspace [scan]    show or rescan workspace intelligence\n\
         forge doctor              verify repository and toolchain health\n\
         forge graph               show the cached repository topology\n\
         forge bridge …            cybernetic information bridge (init/scan/query/…)\n\
         forge lessons …           procedural lessons (list/seed/rank/confirm)\n\
         forge skills              list skills (external Forge if present)\n\
         forge ext <args…>         run standalone Desktop/Forge binary\n\
         forge                     show this help\n\
         \n\
         Permissions (default):\n\
           1) session start  [Enter]=start  yolo=auto  n=cancel\n\
           2) each write/patch/run  [Enter]=allow  n=deny  a=allow-all  d=deny-all\n\
         Reads are auto-allowed. Stream: thought · task · read · edit · run · worked · fix · recap · tip · question\n\
         Uses PHI's provider (api ollama|xai|…). Not affiliated with xAI Grok Build."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!("{}", self.help());
            println!();
            println!(
                "  {} {}",
                LumenTheme::muted().paint("example:"),
                LumenTheme::body().paint("forge add a hello note file")
            );
            println!(
                "  {} {}",
                LumenTheme::muted().paint("yolo:   "),
                LumenTheme::body().paint("forge --yolo fix the failing test")
            );
            return Ok(CommandOutput::ok());
        }

        let (opts, rest) = parse_forge_args(args);

        if rest.is_empty() {
            println!("{}", self.help());
            return Ok(CommandOutput::ok());
        }

        match rest[0].as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "init" | "bootstrap" => crate::forge_native::run_init(session),
            "workspace" => crate::forge_native::run_workspace(session, &rest[1..]),
            "doctor" => crate::forge_native::run_doctor(session),
            "graph" => crate::forge_native::run_graph(session),
            "bridge" => crate::forge_bridge::run_bridge(session, &rest[1..]),
            "lessons" | "lesson" => crate::procedural::run_lessons(session, &rest[1..]),
            "skills" => run_external(session, &["skills".into()]),
            "sessions" => run_external(session, &["sessions".into()]),
            "ext" | "external" | "cli" => {
                let tail = &rest[1..];
                if tail.is_empty() {
                    return run_external(session, &[]);
                }
                run_external(session, tail)
            }
            "fix" | "repair" => {
                let hint = rest[1..].join(" ");
                let err = session
                    .last_act_error
                    .clone()
                    .or_else(|| session.last_cmd_error.clone())
                    .unwrap_or_else(|| "describe the failure in the task".into());
                let task = if hint.trim().is_empty() {
                    format!("Fix this error surgically and re-verify:\n{err}")
                } else {
                    format!("{hint}\n\nError context:\n{err}")
                };
                crate::forge_stream::run_coding_session_opts(session, &task, opts)?;
                Ok(CommandOutput::ok())
            }
            "code" | "do" | "act" => {
                let task = rest[1..].join(" ");
                if task.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "forge code <task>"));
                }
                crate::forge_stream::run_coding_session_opts(session, task.trim(), opts)?;
                Ok(CommandOutput::ok())
            }
            "-p" | "--prompt" => {
                let task = rest.get(1).cloned().unwrap_or_default();
                if task.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "forge -p <task>"));
                }
                crate::forge_stream::run_coding_session_opts(session, task.trim(), opts)?;
                Ok(CommandOutput::ok())
            }
            _ => {
                let task = rest.join(" ");
                crate::forge_stream::run_coding_session_opts(session, &task, opts)?;
                Ok(CommandOutput::ok())
            }
        }
    }
}

fn parse_forge_args(args: &[String]) -> (ForgeOpts, Vec<String>) {
    let mut opts = ForgeOpts::default();
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--yolo" | "-y" | "--yes" | "--auto" => {
                opts.yolo = true;
            }
            "--ask-reads" => {
                opts.ask_reads = true;
            }
            "yolo" if i == 0 => {
                // forge yolo <task>
                opts.yolo = true;
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    // If first rest token was eaten as only yolo with no task, rest may still have task
    (opts, rest)
}

fn run_external(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let exe = resolve_forge().ok_or_else(|| {
        LumenError::Other(
            "standalone forge binary not found.\n\
             Build:  cd Desktop\\Forge && cargo build --release\n\
             In-Lumen coding still works:  forge <task>"
                .into(),
        )
    })?;
    println!(
        "{} {}",
        LumenTheme::muted().paint("forge ext"),
        LumenTheme::muted().paint(exe.display().to_string())
    );
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&session.cwd);
    if !args.is_empty() {
        cmd.args(args);
    }
    let status = cmd
        .status()
        .map_err(|e| LumenError::Other(format!("failed to start forge: {e}")))?;
    let _ = io::stdout().flush();
    Ok(CommandOutput {
        exit_code: status.code().unwrap_or(1),
        message: None,
    })
}

fn resolve_forge() -> Option<PathBuf> {
    if let Some(p) = which("forge") {
        return Some(p);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(lumen_root) = exe
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
        {
            for c in [
                lumen_root.parent().map(|d| {
                    d.join("Forge")
                        .join("target")
                        .join("release")
                        .join("forge.exe")
                }),
                lumen_root.parent().map(|d| {
                    d.join("Forge")
                        .join("target")
                        .join("debug")
                        .join("forge.exe")
                }),
            ]
            .into_iter()
            .flatten()
            {
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        for base in [
            home.join("OneDrive").join("Desktop").join("Forge"),
            home.join("Desktop").join("Forge"),
        ] {
            for rel in ["target/release/forge.exe", "target/debug/forge.exe"] {
                let p = base.join(rel);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        let cargo_bin =
            home.join(".cargo")
                .join("bin")
                .join(if cfg!(windows) { "forge.exe" } else { "forge" });
        if cargo_bin.is_file() {
            return Some(cargo_bin);
        }
    }
    None
}

fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let c = dir.join(format!("{name}.{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}
