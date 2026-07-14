//! Core REPL — Windows-reliable by default (plain Enter works).
//!
//! Reedline "fancy" mode is opt-in via `LUMEN_FANCY=1` or `set fancy true`.

mod completer;
mod highlighter;

use reedline::{
    default_emacs_keybindings, ColumnarMenu, Emacs, FileBackedHistory, KeyCode, KeyModifiers,
    MenuBuilder, Reedline, ReedlineEvent, ReedlineMenu, Signal,
};
use std::io::{self, Write};
use std::path::PathBuf;

use crate::commands::{
    interpret_natural_language_rich, looks_like_natural_language, tokenize, CommandOutput,
    CommandRegistry,
};
use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::governance::{Actor, Governance, GovernanceDecision, ProposedAction};
use crate::jobs::strip_background;
use crate::loops::{
    detect_flow, eval_condition, expand_vars, looks_like_loop, needs_more_lines, parse_loop,
    split_body, Flow, LoopForm,
};
use crate::nl::{looks_like_path_or_exe, looks_like_question};
use crate::parse_input::{is_blank_or_comment, strip_comments};
use crate::permissions::{self, scopes_for_command};
use crate::pipeline::{self, has_pipeline_syntax};
use crate::prompt::LumenPrompt;
use crate::protocol::{looks_like_agent_protocol, parse_agent_message};
use crate::resolve::{
    classify_failure, evidence_missing_executable, needs_phi_interpretation, resolve_tokens,
    try_local_recovery, ExecEvidence, ResolvedKind,
};
use crate::shell::ShellSession;
use crate::theme::{self, LumenTheme};
use crate::tty;

use completer::LumenCompleter;
use highlighter::LumenHighlighter;

/// Simple line mode for pipes / non-TTY (never hang on reedline).
pub fn run_simple_lines(session: &mut ShellSession) -> LumenResult<()> {
    theme::apply_preset(&session.config.theme_preset);
    let registry = CommandRegistry::default();
    session.permissions.interactive = false;
    let _ = permissions::run_entry_permission_wizard(&mut session.permissions);

    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        if session.should_exit {
            break;
        }
        line.clear();
        let n = stdin.read_line(&mut line)?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim_end_matches(['\r', '\n']).trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        session.push_history(trimmed.clone());
        run_line_safe(&trimmed, session, &registry);
    }
    Ok(())
}

/// Interactive shell entry.
pub fn run_repl(session: &mut ShellSession) -> LumenResult<()> {
    theme::apply_preset(&session.config.theme_preset);
    let registry = CommandRegistry::default();
    theme::print_banner(env!("CARGO_PKG_VERSION"));

    session.permissions.interactive = true;
    if let Err(e) = permissions::run_entry_permission_wizard(&mut session.permissions) {
        eprintln!(
            "{}",
            LumenTheme::warn_style().paint(format!("permission wizard: {e}"))
        );
    }

    crate::watcher::print_cortex_pulse(session);
    println!();

    // Default: basic line reader (reliable on Windows cmd / PowerShell / WT).
    // Fancy reedline only if requested.
    let fancy =
        session.config.fancy_repl || std::env::var("LUMEN_FANCY").ok().as_deref() == Some("1");

    let result = if fancy {
        run_fancy_repl(session, &registry)
    } else {
        run_basic_repl(session, &registry)
    };

    // Always leave the console usable.
    let _ = crossterm::terminal::disable_raw_mode();

    if session.config.adaptive_enabled {
        let _ = session.prefs.save();
    }
    let _ = session.config.save();
    let _ = session.permissions.save();
    result
}

/// Rock-solid REPL: print prompt, read line, Enter submits. No raw mode.
fn run_basic_repl(session: &mut ShellSession, registry: &CommandRegistry) -> LumenResult<()> {
    let stdin = io::stdin();
    let mut block_buf = String::new();
    let mut line = String::new();

    loop {
        if session.should_exit {
            break;
        }

        // Prompt on stderr so it still shows when stdout is redirected,
        // and never deadlocks a piped parent that only drains stdout late.
        if block_buf.is_empty() {
            print_basic_prompt(session);
        } else {
            eprint!("...> ");
            let _ = io::stderr().flush();
        }

        // CRITICAL: do NOT hold StdinLock across process_line / forge prompts.
        // Nested io::stdin().read_line() (forge allow-tool, perm asks) would
        // deadlock forever if we kept stdin locked for the whole REPL loop.
        line.clear();
        let n = match stdin.read_line(&mut line) {
            Ok(n) => n,
            Err(e) => {
                eprintln!(
                    "{}",
                    LumenTheme::error_style().paint(format!("input error: {e}"))
                );
                break;
            }
        };
        if n == 0 {
            // EOF (Ctrl+Z Enter on Windows)
            println!();
            println!("{}", LumenTheme::muted().paint("Until next light."));
            break;
        }

        // Normalize Windows newlines
        let chunk = line.replace('\r', "");
        let chunk = chunk.trim_end_matches('\n').to_string();

        // Empty Enter
        if block_buf.is_empty() && chunk.trim().is_empty() {
            continue;
        }

        // Multi-line paste in one buffer (some terminals)
        if block_buf.is_empty()
            && chunk.contains('\n')
            && !needs_more_lines(&chunk)
            && !looks_like_agent_protocol(chunk.trim())
            && !looks_like_loop(chunk.trim())
        {
            for part in chunk.lines() {
                let t = part.trim();
                if t.is_empty() {
                    continue;
                }
                session.push_history(t.to_string());
                run_line_safe(t, session, registry);
                if session.should_exit {
                    break;
                }
            }
            continue;
        }

        if block_buf.is_empty() {
            block_buf = chunk;
        } else {
            block_buf.push('\n');
            block_buf.push_str(&chunk);
        }

        if needs_more_lines(&block_buf) {
            continue;
        }

        let complete = std::mem::take(&mut block_buf);
        let trimmed = complete.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        session.push_history(trimmed.clone());
        run_line_safe(&trimmed, session, registry);
    }
    Ok(())
}

fn print_basic_prompt(session: &ShellSession) {
    // Living face: mind glyph + brand + voice name + status triangle.
    // Pure in-memory — no I/O, no measurable latency.
    crate::prompt::print_basic(session);
}

/// Optional reedline mode (can be flaky on some Windows consoles).
fn run_fancy_repl(session: &mut ShellSession, registry: &CommandRegistry) -> LumenResult<()> {
    let history_path = history_file_path()?;
    let history = match FileBackedHistory::with_file(session.config.history_limit, history_path) {
        Ok(h) => h,
        Err(e) => {
            eprintln!(
                "{}",
                LumenTheme::warn_style()
                    .paint(format!("fancy history failed ({e}) — using basic mode"))
            );
            return run_basic_repl(session, registry);
        }
    };

    let mut cmd_names: Vec<String> = registry.names().into_iter().map(str::to_string).collect();
    cmd_names.extend(session.plugins.names());
    let mut completer = LumenCompleter::new(cmd_names.clone());
    completer.set_aliases(session.prefs.aliases.keys().cloned().collect());
    let highlighter = LumenHighlighter::new(cmd_names);

    let mut keybindings = default_emacs_keybindings();
    keybindings.add_binding(
        KeyModifiers::CONTROL,
        KeyCode::Char('c'),
        ReedlineEvent::CtrlC,
    );

    let edit_mode = Box::new(Emacs::new(keybindings));
    let completion_menu = Box::new(ColumnarMenu::default().with_name("completion_menu"));

    let mut line_editor = Reedline::create()
        .with_history(Box::new(history))
        .with_completer(Box::new(completer))
        .with_highlighter(Box::new(highlighter))
        .with_edit_mode(edit_mode)
        .with_menu(ReedlineMenu::EngineCompleter(completion_menu));

    let mut block_buf = String::new();

    loop {
        if session.should_exit {
            break;
        }

        let prompt = LumenPrompt::from_session(session);

        match line_editor.read_line(&prompt) {
            Ok(Signal::Success(buffer)) => {
                let line = buffer.replace('\r', "");
                if block_buf.is_empty() && line.trim().is_empty() {
                    continue;
                }
                if block_buf.is_empty() {
                    block_buf = line;
                } else {
                    block_buf.push('\n');
                    block_buf.push_str(&line);
                }
                if needs_more_lines(&block_buf) {
                    continue;
                }
                let complete = std::mem::take(&mut block_buf);
                let trimmed = complete.trim().to_string();
                if trimmed.is_empty() {
                    continue;
                }
                session.push_history(trimmed.clone());
                run_line_safe(&trimmed, session, registry);
            }
            Ok(Signal::CtrlC) => {
                let _ = crossterm::terminal::disable_raw_mode();
                block_buf.clear();
                println!("{}", LumenTheme::muted().paint("^C"));
            }
            Ok(Signal::CtrlD) => {
                println!();
                println!("{}", LumenTheme::muted().paint("Until next light."));
                break;
            }
            Err(err) => {
                let _ = crossterm::terminal::disable_raw_mode();
                eprintln!(
                    "{}",
                    LumenTheme::warn_style().paint(format!(
                        "fancy editor failed ({err}) — switching to basic Enter mode"
                    ))
                );
                return run_basic_repl(session, registry);
            }
        }
    }
    let _ = crossterm::terminal::disable_raw_mode();
    Ok(())
}

fn run_line_safe(line: &str, session: &mut ShellSession, registry: &CommandRegistry) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        process_line(line, session, registry)
    }));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let msg = e.to_string();
            eprintln!("{}", LumenTheme::error_style().paint(&msg));
            session.last_exit = 1;
            if msg.contains("not found") || msg.contains("CommandNotFound") {
                session.last_exit = 127;
                // Deterministic classification only — PHI runs later with evidence if needed.
                let name = msg
                    .strip_prefix("command not found: ")
                    .unwrap_or("?")
                    .to_string();
                let cwd_name = session.prompt_dir.clone();
                let evidence =
                    evidence_missing_executable(line, &cwd_name, &name, &session.caps);
                report_failure(session, &evidence);
            }
        }
        Err(_) => {
            let _ = crossterm::terminal::disable_raw_mode();
            eprintln!(
                "{}",
                LumenTheme::error_style()
                    .paint("command panicked — shell still running. Try another command.")
            );
            session.last_exit = 101;
        }
    }
}

fn history_file_path() -> LumenResult<PathBuf> {
    Config::ensure_dirs()?;
    Ok(Config::data_dir()?.join("history.txt"))
}

/// Process one input line (human command, NL, loop, pipeline, or agent protocol).
///
/// Order: parse → ignore blank/comments → resolve → execute → classify →
/// local recovery → PHI only when interpretation is needed.
pub fn process_line(
    line: &str,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<()> {
    // Fast path: blank / comment-only — never PHI, never history noise for comments.
    if is_blank_or_comment(line) {
        session.last_exit = 0;
        session.skip_next_reflect = true;
        session.last_evidence = None;
        return Ok(());
    }

    let cleaned = strip_comments(line);
    if cleaned.trim().is_empty() {
        session.last_exit = 0;
        session.skip_next_reflect = true;
        session.last_evidence = None;
        return Ok(());
    }

    let result = process_line_inner(&cleaned, session, registry);
    let _ = drain_pending(session, registry);

    // Refresh prompt VCS cache after each real command (still in-memory for next paint).
    session.refresh_prompt_vcs();

    // PHI: chat replies + post-command reflect (never executes).
    let forced = session.pending_watch_trigger.take();
    let skip = std::mem::take(&mut session.skip_next_reflect);

    if !skip {
        // Local recovery may already have suppressed PHI for routine failures.
        let suppress_from_evidence = session
            .last_evidence
            .as_ref()
            .map(|ev| {
                let local = try_local_recovery(ev, &session.caps);
                !needs_phi_interpretation(ev, local.as_ref())
            })
            .unwrap_or(false);

        let trigger = forced.unwrap_or_else(|| {
            if session.last_exit == 127 {
                crate::watcher::WatchTrigger::Failure
            } else if session.last_exit != 0 {
                crate::watcher::WatchTrigger::AfterCommand
            } else {
                crate::watcher::WatchTrigger::AfterCommand
            }
        });

        let chatty = trigger.is_chat_public();
        let should_phi = if suppress_from_evidence
            && matches!(
                trigger,
                crate::watcher::WatchTrigger::Failure | crate::watcher::WatchTrigger::Unknown
            ) {
            false
        } else {
            result.is_ok()
                || matches!(
                    trigger,
                    crate::watcher::WatchTrigger::Unknown
                        | crate::watcher::WatchTrigger::Failure
                        | crate::watcher::WatchTrigger::UnmappedNl
                        | crate::watcher::WatchTrigger::Chat
                        | crate::watcher::WatchTrigger::Manual
                )
        };

        if should_phi {
            crate::watcher::reflect(session, &cleaned, session.last_exit, trigger);
        }
        // Keep prompt triangle solid after a chat reply
        if chatty {
            session.last_exit = 0;
        }
    }

    result
}

fn drain_pending(session: &mut ShellSession, registry: &CommandRegistry) -> LumenResult<()> {
    while let Some(mut steps) = session.pending_recipe_steps.take() {
        if steps.is_empty() {
            break;
        }
        let step = steps.remove(0);
        if !steps.is_empty() {
            session.pending_recipe_steps = Some(steps);
        }
        println!(
            "{} {}",
            LumenTheme::muted().paint(">>"),
            LumenTheme::accent().paint(&step)
        );
        process_line_inner(&step, session, registry)?;
        if session.should_exit {
            break;
        }
    }
    if let Some(start) = session.pending_time_start.take() {
        let elapsed = start.elapsed();
        println!(
            "{} {:?}",
            LumenTheme::muted().paint("time:"),
            LumenTheme::accent().paint(format!("{elapsed:?}"))
        );
    }
    Ok(())
}

fn process_line_inner(
    line: &str,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<()> {
    session.last_evidence = None;

    if is_blank_or_comment(line) {
        session.last_exit = 0;
        return Ok(());
    }

    if looks_like_agent_protocol(line) {
        return handle_agent(line, session, registry);
    }

    if looks_like_loop(line) && line.contains('{') {
        return run_loop(line, session, registry);
    }

    let expanded_line = expand_vars(line, &session.vars);

    // PowerShell pasted into Lumen by mistake — do not PHI or "command not found" spam.
    if crate::nl::looks_like_powershell(&expanded_line) {
        eprintln!(
            "{}",
            LumenTheme::warn_style().paint(
                "that's PowerShell, not Lumen. Open Windows PowerShell/Terminal for scripts,"
            )
        );
        eprintln!(
            "{}",
            LumenTheme::muted().paint(
                "or run one-shots:  exec powershell -NoProfile -Command \"...\""
            )
        );
        eprintln!(
            "{}",
            LumenTheme::muted().paint(
                "Lumen examples:  git status   ·   forge <task>   ·   ls   ·   phi <question>"
            )
        );
        session.last_exit = 1;
        session.skip_next_reflect = true;
        return Ok(());
    }

    // ── Natural language ─────────────────────────────────────────────
    // Shell-first for real commands; chat/questions go to PHI (not "command not found").
    if looks_like_question(&expanded_line) || looks_like_natural_language(&expanded_line) {
        if let Some(intent) = interpret_natural_language_rich(&expanded_line) {
            // Only auto-run action-like intents.
            let head = intent.tokens.first().map(|s| s.as_str()).unwrap_or("");
            let is_action = matches!(
                head,
                "pwd"
                    | "ls"
                    | "cd"
                    | "mkdir"
                    | "which"
                    | "pulse"
                    | "status"
                    | "clear"
                    | "install"
                    | "protocol"
                    | "audit"
                    | "prefs"
                    | "history"
                    | "set"
                    | "mission"
                    | "help"
                    | "about"
                    | "serve"
                    | "forge"
            );
            if is_action {
                println!(
                    "{} {}",
                    LumenTheme::muted().paint("->"),
                    LumenTheme::accent().paint(intent.explanation.as_str())
                );
                session.skip_next_reflect = true;
                return dispatch_work(&intent.tokens.join(" "), session, registry);
            }
        }

        // Questions / conversational NL → PHI chat (never invent a shell failure).
        if looks_like_question(&expanded_line) || is_conversational_nl(&expanded_line) {
            println!(
                "{} {}",
                LumenTheme::muted().paint("→"),
                LumenTheme::aloe_style().paint(format!("{} (chat)", session.mind_name()))
            );
            session.pending_watch_trigger = Some(crate::watcher::WatchTrigger::Chat);
            session.last_exit = 0;
            session.last_evidence = None;
            // Reflect runs at end of process_line with Chat trigger.
            return Ok(());
        }
    }

    dispatch_work(&expanded_line, session, registry)
}

/// Multi-word English that is not a path/command-shaped token.
fn is_conversational_nl(line: &str) -> bool {
    let t = line.trim();
    if crate::nl::looks_like_powershell(t) || crate::nl::looks_like_shell_code(t) {
        return false;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.len() < 2 {
        return false;
    }
    // Path / flag / url shaped → shell
    if t.contains('\\') || t.contains('/') || t.starts_with('-') || t.contains("://") {
        return false;
    }
    let first = words[0].to_lowercase();
    // Builtins, git/cargo/etc. stay shell (never PHI).
    if crate::nl::is_command_like_head(&first) {
        return false;
    }
    // "did that work", "thanks a lot", etc.
    looks_like_natural_language(t) || looks_like_question(t)
}

/// Execute a resolved shell work string (command / pipeline / external).
fn dispatch_work(
    work_in: &str,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<()> {
    let work = work_in.to_string();

    if let Some(flow) = detect_flow(&work) {
        return match flow {
            Flow::Break | Flow::Continue => {
                if session.loop_depth == 0 {
                    Err(LumenError::Other(
                        "break/continue only valid inside a loop".into(),
                    ))
                } else {
                    session.last_exit = match flow {
                        Flow::Break => 250,
                        Flow::Continue => 251,
                        Flow::Next => 0,
                    };
                    Ok(())
                }
            }
            Flow::Next => Ok(()),
        };
    }

    let (work, background) = strip_background(&work);

    if has_pipeline_syntax(&work) {
        if background {
            return Err(LumenError::Other(
                "background & not supported on pipelines yet".into(),
            ));
        }
        let mut pipeline = pipeline::parse_pipeline(&work)?;
        for stage in &mut pipeline.stages {
            if let Some(exp) = session.prefs.expand_alias(&stage.tokens[0]) {
                let mut expanded = tokenize(exp);
                if !expanded.is_empty() {
                    let rest = stage.tokens[1..].to_vec();
                    expanded.extend(rest);
                    stage.tokens = expanded;
                }
            }
            for scope in scopes_for_command(&stage.tokens[0]) {
                session.permissions.require(scope)?;
            }
        }
        let code = pipeline::run_pipeline(&pipeline, session, registry)?;
        session.last_exit = code;
        if code == 0 {
            if let Some(first) = pipeline.stages.first() {
                session.record_command_use(&first.tokens[0]);
            }
        }
        return Ok(());
    }

    let mut tokens = tokenize(&work);
    if tokens.is_empty() {
        session.last_exit = 0;
        return Ok(());
    }

    // Classify before alias expansion (alias is its own resolution kind).
    let pre = resolve_tokens(&tokens, registry, session);

    if let Some(exp) = session.prefs.expand_alias(&tokens[0]) {
        let mut expanded = tokenize(exp);
        if expanded.is_empty() {
            return Ok(());
        }
        let rest = tokens[1..].to_vec();
        expanded.extend(rest);
        tokens = expanded;
    }

    let cmd_name = tokens[0].clone();
    let args = tokens[1..].to_vec();

    let tokens = if let Some(expanded) = session.plugins.expand(&cmd_name, &args) {
        println!(
            "{} {}",
            LumenTheme::muted().paint("-> plugin"),
            LumenTheme::accent().paint(expanded.join(" "))
        );
        expanded
    } else {
        tokens
    };
    let cmd_name = tokens[0].clone();
    let args = tokens[1..].to_vec();

    // Re-resolve after alias/plugin expansion.
    let resolution = resolve_tokens(&tokens, registry, session);
    let _ = pre; // kept for future mind diagnostics

    for scope in scopes_for_command(&cmd_name) {
        session.permissions.require(scope)?;
    }

    if background {
        if registry.get(&cmd_name).is_some() {
            return Err(LumenError::Other(
                "cannot background a builtin - use an external program with &".into(),
            ));
        }
        if matches!(
            resolution.kind,
            ResolvedKind::MissingExecutable { .. }
        ) {
            let cwd_name = session.prompt_dir.clone();
            let evidence =
                evidence_missing_executable(&tokens.join(" "), &cwd_name, &cmd_name, &session.caps);
            report_failure(session, &evidence);
            session.last_exit = 127;
            return Ok(());
        }
        session
            .permissions
            .require(crate::permissions::Scope::Process)?;
        let id = session.jobs.spawn_background(&tokens)?;
        println!(
            "{} {}",
            LumenTheme::success_style().paint(format!("[{id}]")),
            LumenTheme::muted().paint(tokens.join(" "))
        );
        session.last_exit = 0;
        return Ok(());
    }

    if registry.get(&cmd_name).is_some() {
        match registry.dispatch(&cmd_name, &args, session) {
            Ok(out) => {
                if out.exit_code != 0 {
                    let msg = out.message.clone();
                    let ft = classify_failure(out.exit_code, msg.as_deref(), None);
                    let evidence = ExecEvidence {
                        command: tokens.join(" "),
                        cwd: session.prompt_dir.clone(),
                        exit_code: out.exit_code,
                        failure_type: Some(ft),
                        missing_executable: None,
                        available_equivalents: Vec::new(),
                        stderr_snippet: msg.clone(),
                        verified_notes: vec![format!("builtin exit {}", out.exit_code)],
                    };
                    finish_output(session, &cmd_name, out);
                    // Local recovery for known patterns; do not invent causes.
                    if let Some(rec) = try_local_recovery(&evidence, &session.caps) {
                        for line in &rec.lines {
                            eprintln!("{}", LumenTheme::muted().paint(line));
                        }
                        if rec.suppress_phi {
                            session.skip_next_reflect = true;
                        }
                    }
                    session.last_evidence = Some(evidence);
                } else {
                    finish_output(session, &cmd_name, out);
                }
            }
            Err(e) => {
                let message = e.to_string();
                eprintln!("{}", LumenTheme::error_style().paint(&message));
                crate::act::note_cmd_error(session, &cmd_name, &message);
                let code = if matches!(e, LumenError::CommandNotFound(_)) {
                    127
                } else {
                    1
                };
                session.last_exit = code;
                let missing = if code == 127 {
                    Some(cmd_name.as_str())
                } else {
                    None
                };
                let ft = classify_failure(code, Some(&message), missing);
                let evidence = ExecEvidence {
                    command: tokens.join(" "),
                    cwd: session.prompt_dir.clone(),
                    exit_code: code,
                    failure_type: Some(ft),
                    missing_executable: missing.map(|s| s.to_string()),
                    available_equivalents: missing
                        .map(|m| session.caps.equivalents_for(m))
                        .unwrap_or_default(),
                    stderr_snippet: Some(message),
                    verified_notes: vec!["classified by Lumen".into()],
                };
                if code == 127 {
                    report_failure(session, &evidence);
                } else {
                    session.last_evidence = Some(evidence);
                }
            }
        }
        return Ok(());
    }

    // Deterministic missing-executable path (no OS spawn, no PHI invention).
    if let ResolvedKind::MissingExecutable { name } = &resolution.kind {
        if !looks_like_path_or_exe(name) {
            let cwd_name = session.prompt_dir.clone();
            let evidence =
                evidence_missing_executable(&tokens.join(" "), &cwd_name, name, &session.caps);
            report_failure(session, &evidence);
            session.last_exit = 127;
            return Ok(());
        }
    }

    // External program (paths / PATH)
    session
        .permissions
        .require(crate::permissions::Scope::Process)?;
    run_as_external(&tokens, session)?;
    if session.last_exit != 0 {
        let code = session.last_exit;
        if code == 127 {
            let cwd_name = session.prompt_dir.clone();
            let evidence = evidence_missing_executable(
                &tokens.join(" "),
                &cwd_name,
                &cmd_name,
                &session.caps,
            );
            report_failure(session, &evidence);
        } else {
            let ft = classify_failure(code, None, None);
            let evidence = ExecEvidence {
                command: tokens.join(" "),
                cwd: session.prompt_dir.clone(),
                exit_code: code,
                failure_type: Some(ft),
                missing_executable: None,
                available_equivalents: Vec::new(),
                stderr_snippet: None,
                verified_notes: vec![format!("exit code {code}")],
            };
            crate::act::note_cmd_error(
                session,
                &tokens.join(" "),
                &format!("external command exited with {code}"),
            );
            session.last_evidence = Some(evidence);
        }
    }
    Ok(())
}

/// Print classified failure + local recovery; store evidence.
fn report_failure(session: &mut ShellSession, evidence: &ExecEvidence) {
    if let Some(name) = &evidence.missing_executable {
        eprintln!(
            "{}",
            LumenTheme::error_style().paint(format!("command not found: {name}"))
        );
    }
    if let Some(ft) = evidence.failure_type {
        eprintln!(
            "{}",
            LumenTheme::muted().paint(format!("failure: {}", ft.as_str()))
        );
    }
    if let Some(rec) = try_local_recovery(evidence, &session.caps) {
        for line in &rec.lines {
            if line.starts_with("command not found:") {
                continue; // already printed
            }
            eprintln!("{}", LumenTheme::muted().paint(line));
        }
        if let Some(s) = &rec.suggest {
            eprintln!(
                "{} {}",
                LumenTheme::muted().paint("suggest:"),
                LumenTheme::accent().paint(s)
            );
        }
        if rec.suppress_phi {
            session.skip_next_reflect = true;
        }
    }
    crate::act::note_cmd_error(
        session,
        &evidence.command,
        &evidence.compact_json(),
    );
    session.last_evidence = Some(evidence.clone());
}

fn run_loop(line: &str, session: &mut ShellSession, registry: &CommandRegistry) -> LumenResult<()> {
    let form = parse_loop(line)?;
    session.loop_depth += 1;
    let result = execute_loop_form(form, session, registry);
    session.loop_depth = session.loop_depth.saturating_sub(1);
    result
}

fn execute_loop_form(
    form: LoopForm,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<()> {
    const MAX_ITERS: u32 = 10_000;
    let mut iters = 0u32;

    match form {
        LoopForm::Repeat { count, body } => {
            for i in 1..=count {
                iters += 1;
                if iters > MAX_ITERS {
                    return Err(LumenError::Other("loop iteration limit".into()));
                }
                session.set_var("i", i.to_string());
                session.set_var("index", i.to_string());
                match run_body(&body, session, registry)? {
                    Flow::Break => break,
                    Flow::Continue | Flow::Next => {}
                }
            }
        }
        LoopForm::For { var, items, body } => {
            for (idx, item) in items.iter().enumerate() {
                iters += 1;
                if iters > MAX_ITERS {
                    return Err(LumenError::Other("loop iteration limit".into()));
                }
                session.set_var(&var, item.clone());
                session.set_var("item", item.clone());
                session.set_var("index", (idx + 1).to_string());
                session.set_var("i", (idx + 1).to_string());
                match run_body(&body, session, registry)? {
                    Flow::Break => break,
                    Flow::Continue | Flow::Next => {}
                }
            }
        }
        LoopForm::While { condition, body } => loop {
            iters += 1;
            if iters > MAX_ITERS {
                return Err(LumenError::Other("loop iteration limit".into()));
            }
            if !eval_condition(&condition, &session.vars)? {
                break;
            }
            match run_body(&body, session, registry)? {
                Flow::Break => break,
                Flow::Continue | Flow::Next => {}
            }
        },
    }
    session.last_exit = 0;
    Ok(())
}

fn run_body(
    body: &str,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<Flow> {
    for stmt in split_body(body) {
        if let Some(flow) = detect_flow(&stmt) {
            return Ok(flow);
        }
        process_line(&stmt, session, registry)?;
        match session.last_exit {
            250 => return Ok(Flow::Break),
            251 => return Ok(Flow::Continue),
            _ => {}
        }
        if session.should_exit {
            return Ok(Flow::Break);
        }
    }
    Ok(Flow::Next)
}

fn finish_output(session: &mut ShellSession, cmd_name: &str, out: CommandOutput) {
    if let Some(msg) = out.message {
        if out.exit_code == 0 {
            if !msg.is_empty() {
                println!("{}", LumenTheme::body().paint(msg));
            }
        } else {
            eprintln!("{}", LumenTheme::error_style().paint(msg));
        }
    }
    session.last_exit = out.exit_code;
    if out.exit_code == 0 {
        session.record_command_use(cmd_name);
    }
}

fn handle_agent(
    line: &str,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<()> {
    let msg = parse_agent_message(line)?;
    session.last_agent = Some(msg.agent.clone());
    session
        .agents
        .record(&msg.agent, msg.intent.clone(), msg.action.clone());
    if let Some(ref ctx) = msg.context {
        if !ctx.is_empty() {
            session.agents.set_context(&msg.agent, ctx);
        }
    }

    println!(
        "{} {}",
        LumenTheme::agent_style().paint(format!("agent:{}", msg.agent)),
        LumenTheme::muted().paint(msg.intent.clone().unwrap_or_else(|| "(no intent)".into()))
    );

    let action_str = msg
        .action
        .clone()
        .ok_or_else(|| LumenError::Protocol("agent message missing 'action:' field".into()))?;

    let dry = msg
        .dry_run()
        .or(session.session_dry_run)
        .unwrap_or(session.governance.default_dry_run);

    let require_confirm = msg.require_confirm().unwrap_or(false);
    let risk = Governance::classify_risk(&action_str);

    let proposed = ProposedAction {
        actor: Actor::Agent(msg.agent.clone()),
        command: action_str.clone(),
        risk,
        dry_run: dry,
        require_confirm,
        intent: msg.intent.clone(),
    };

    let decision = session
        .governance
        .decide(&proposed, |a| interactive_confirm(a))?;

    match &decision {
        GovernanceDecision::DryRun => {
            Governance::print_dry_run(&proposed);
            let tokens = tokenize(&action_str);
            if !tokens.is_empty() {
                println!(
                    "  {} {}",
                    LumenTheme::muted().paint("would run:"),
                    LumenTheme::accent().paint(tokens.join(" "))
                );
            }
            session.governance.audit(&proposed, &decision, None, None)?;
            session.last_exit = 0;
        }
        GovernanceDecision::Deny(ref reason) => {
            eprintln!("{}", LumenTheme::error_style().paint(reason.as_str()));
            session
                .governance
                .audit(&proposed, &decision, None, Some(reason.clone()))?;
            session.last_exit = 1;
        }
        GovernanceDecision::Allow => {
            process_line_inner(&action_str, session, registry)?;
            session
                .governance
                .audit(&proposed, &decision, Some(session.last_exit), None)?;
        }
    }
    Ok(())
}

fn interactive_confirm(action: &ProposedAction) -> LumenResult<bool> {
    if !tty::stdin_is_tty() {
        return Ok(false);
    }
    print!(
        "{}",
        LumenTheme::warn_style().paint(Governance::confirm_prompt(action))
    );
    let _ = io::stdout().flush();
    let mut buf = String::new();
    io::stdin().read_line(&mut buf)?;
    let ans = buf.trim().to_lowercase();
    // Empty Enter = no (safe default for destructive)
    Ok(ans == "y" || ans == "yes")
}

fn run_as_external(tokens: &[String], session: &mut ShellSession) -> LumenResult<()> {
    if tokens.is_empty() {
        return Ok(());
    }
    let cmdline = tokens.join(" ");
    let risk = Governance::classify_risk(&cmdline);
    let dry = session.session_dry_run.unwrap_or(false);

    if risk == crate::governance::RiskLevel::Destructive || dry {
        let action = ProposedAction {
            actor: Actor::Human,
            command: cmdline.clone(),
            risk,
            dry_run: dry,
            require_confirm: risk == crate::governance::RiskLevel::Destructive
                && session.governance.confirm_destructive,
            intent: None,
        };
        let decision = session
            .governance
            .decide(&action, |a| interactive_confirm(a))?;
        match decision {
            GovernanceDecision::DryRun => {
                Governance::print_dry_run(&action);
                session.governance.audit(&action, &decision, None, None)?;
                session.last_exit = 0;
                return Ok(());
            }
            GovernanceDecision::Deny(ref reason) => {
                session
                    .governance
                    .audit(&action, &decision, None, Some(reason.clone()))?;
                session.last_exit = 1;
                eprintln!("{}", LumenTheme::error_style().paint(reason.as_str()));
                return Ok(());
            }
            GovernanceDecision::Allow => {
                let code = spawn_external(tokens)?;
                session
                    .governance
                    .audit(&action, &decision, Some(code), None)?;
                session.last_exit = code;
                return Ok(());
            }
        }
    }

    let code = spawn_external(tokens)?;
    session.last_exit = code;
    if code == 0 {
        session.record_command_use(&tokens[0]);
    }
    Ok(())
}

fn spawn_external(tokens: &[String]) -> LumenResult<i32> {
    use std::path::Path;
    use std::process::Command;

    let program = &tokens[0];
    let args = &tokens[1..];

    // Windows scripts need their native host. Keep this explicit so a script
    // produces its real exit status for PHI's observer instead of being routed
    // as chat or relying on fragile file associations.
    #[cfg(windows)]
    let mut cmd = {
        let p = Path::new(program);
        let extension = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        if extension.eq_ignore_ascii_case("cmd") || extension.eq_ignore_ascii_case("bat") {
            let mut c = Command::new("cmd");
            c.arg("/C");
            c.arg(program);
            c.args(args);
            c
        } else if extension.eq_ignore_ascii_case("ps1") {
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
            c.arg(program);
            c.args(args);
            c
        } else {
            let mut c = Command::new(program);
            c.args(args);
            c
        }
    };

    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new(program);
        c.args(args);
        c
    };

    cmd.stdin(std::process::Stdio::inherit());
    cmd.stdout(std::process::Stdio::inherit());
    cmd.stderr(std::process::Stdio::inherit());

    match cmd.status() {
        Ok(status) => {
            // Map common shells' "not found" if they bubble as 127.
            Ok(status.code().unwrap_or(1))
        }
        Err(e) => {
            if e.kind() == io::ErrorKind::NotFound {
                // Caller classifies + reports; avoid inventing causes here.
                Ok(127)
            } else if e.kind() == io::ErrorKind::PermissionDenied {
                Err(LumenError::Other(format!(
                    "permission denied: {program}"
                )))
            } else {
                Err(LumenError::Other(format!("failed to run '{program}': {e}")))
            }
        }
    }
}
