//! Mind-watch — observes commands AND replies to questions.
//!
//! Never executes shell actions. Voice name follows the selected API/model
//! (PHI for local phi*, GROK for xAI, etc.). Output is cybernetic aloe green
//! with a top→bottom cascade (optional; `phi instant` skips animation).

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::providers::{self, ProviderKind};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

fn system_reflect(mind: &str) -> String {
    format!(
        r#"You are {mind} inside LumenShell — observe only, never execute.
{align}
Reply in 2-3 short lines max:
1) what happened (one clause)
2) one useful insight
3) one real next command: help, pulse, align, snapshot, find, ctx, cortex, ls, api, phi, serve
No markdown. No code fences. No "As an AI". Use CORTEX MEMORY and NEXUS if relevant.
NEVER invent failure causes (ports, permissions, missing modules) unless EVIDENCE lists them.
NEVER invent commands that require software not in AVAILABLE TOOLS.
Prefer built-in `serve` for static files — never python3 -m http_server or npx install --global serve."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

fn system_chat(mind: &str) -> String {
    format!(
        r#"You are {mind}, the companion mind inside LumenShell (face: ◈ ✦ Lumen · {mind} ▸).
The human is talking to YOU at the shell prompt — answer the question. Do NOT dump a command table.
{align}
Facts:
- Lumen = next-gen human+AI shell. Tagline: Light through the geometry. Not Bash or PowerShell.
- You OBSERVE and ADVISE. You never execute shell actions yourself.
- You CAN see a LIVE GLANCE each turn (cwd, scopes, a few files). Use it when they ask about their system.
- To read more: suggest real commands — ls, cat <file>, find <name>, pulse, align, inventory, mesh, sys, tree.
- Capabilities: navigate files, snapshots/revert, cortex memory, recipes, governed net/desktop/process, nexus alignment.
- Key commands: help, pulse, align, ls, cat, find, snapshot, cortex, api, phi, forge, rna, exit.
- "who are you" → you are {mind} in Lumen; brief + one next step.
- CORTEX MEMORY is durable — use it; never invent past facts.
- NEXUS ALIGNMENT is the shared contract for every AI that touches Lumen.
- Never say you are a generic chatbot. Never invent a command named "intent".
2-4 short lines. No markdown fences. Calm cybernetic voice."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

fn system_unknown(mind: &str) -> String {
    format!(
        r#"You are {mind} in LumenShell. Input is not a built-in command.
{align}
If it's English/a question: answer in 2-3 short lines and suggest help, pulse, align, or cortex.
If it's a typo/program name: one line + suggest help.
Never invent commands. Never claim you ran anything. No markdown.
Use EVIDENCE only — never invent port conflicts or permission errors."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

fn system_failure(mind: &str) -> String {
    format!(
        r#"You are {mind} in LumenShell analyzing a classified command failure.
{align}
You receive JSON EVIDENCE from Lumen. Rules:
1) ONLY restate causes present in EVIDENCE.failure_type / verified_notes.
2) NEVER invent port-in-use, permission denied, or missing modules unless EVIDENCE says so.
3) If failure_type is executable_not_found: say the binary is missing; suggest available_equivalents or built-in `serve` for static servers.
4) NEVER invent invalid commands (python3 -m http_server, npx install --global serve).
5) Prefer real Lumen commands: serve, help, pulse, align, which, caps, forge.
6) 2 short lines max. No markdown. Observe only — never execute."#,
        align = crate::nexus::system_alignment_clause(mind),
    )
}

/// Why the watcher was invoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchTrigger {
    AfterCommand,
    Unknown,
    /// Classified execution failure with structured evidence.
    Failure,
    Chat,
    UnmappedNl,
    Manual,
}

impl WatchTrigger {
    fn label(self) -> &'static str {
        match self {
            Self::AfterCommand => "reflect",
            Self::Unknown => "unknown",
            Self::Failure => "failure",
            Self::Chat | Self::UnmappedNl | Self::Manual => "reply",
        }
    }

    fn is_chat(self) -> bool {
        matches!(self, Self::Chat | Self::UnmappedNl | Self::Manual)
    }

    pub fn is_chat_public(self) -> bool {
        self.is_chat()
    }
}

/// Skip post-command mind noise for meta controls.
pub fn should_skip_line(line: &str) -> bool {
    let t = line.trim().to_lowercase();
    if t.is_empty() {
        return true;
    }
    let head = t.split_whitespace().next().unwrap_or("");
    matches!(
        head,
        "exit"
            | "quit"
            | "q"
            | "clear"
            | "cls"
            | "api"
            | "mind"
            | "cortex"
            | "phi"
            | "watch"
            | "watcher"
            | "help"
            | "about"
            | "status"
            | "theme"
            | "set"
            | "history"
    )
}

fn system_for(trigger: WatchTrigger, mind: &str) -> String {
    match trigger {
        WatchTrigger::AfterCommand => system_reflect(mind),
        WatchTrigger::Unknown => system_unknown(mind),
        WatchTrigger::Failure => system_failure(mind),
        WatchTrigger::Chat | WatchTrigger::UnmappedNl | WatchTrigger::Manual => system_chat(mind),
    }
}

fn build_user_prompt(
    session: &ShellSession,
    line: &str,
    exit: i32,
    trigger: WatchTrigger,
    mind: &str,
) -> String {
    let recent: Vec<String> = session
        .history
        .iter()
        .rev()
        .take(4)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    let cortex = session.cortex.compress_relevant(line, 6);
    let facts: Vec<String> = session
        .memory
        .entries
        .iter()
        .rev()
        .take(3)
        .map(|e| format!("- {}: {}", e.key, truncate_str(&e.value, 60)))
        .collect();
    let facts_block = if facts.is_empty() {
        "(none)".into()
    } else {
        facts.join("\n")
    };

    let glance = live_glance(session);
    let tools = available_tools_block(session);
    let evidence = session
        .last_evidence
        .as_ref()
        .map(|e| e.compact_json())
        .unwrap_or_else(|| "(none)".into());

    // Lightweight nexus for watcher (bounded); full mesh on chat, doctrine-first on failures.
    let _ = crate::nexus::record_touch(
        session,
        crate::nexus::TouchSurface::Watcher,
        line,
        trigger.label(),
    );
    let nexus = crate::nexus::compress_for_ai(session, crate::nexus::TouchSurface::Watcher, line);
    // Keep watcher prompts from ballooning — take head of nexus only
    let nexus_short = nexus.lines().take(28).collect::<Vec<_>>().join("\n");

    if trigger.is_chat() {
        format!(
            "Lumen v{} · mind {mind}\nLIVE GLANCE (what you can see right now):\n{glance}\nAVAILABLE TOOLS:\n{tools}\n{nexus_short}\nCORTEX:\n{cortex}\nFACTS:\n{facts_block}\n\nUser:\n{line}\n\nReply as {mind}. Use LIVE GLANCE when they ask about the system/files. Short. Never suggest tools not listed.",
            env!("CARGO_PKG_VERSION"),
        )
    } else {
        format!(
            "trigger: {} · cmd: {} · exit: {} · mind: {mind}\nEVIDENCE (verified by Lumen — do not invent beyond this):\n{evidence}\nAVAILABLE TOOLS:\n{tools}\nLIVE GLANCE:\n{glance}\n{nexus_short}\nCORTEX:\n{cortex}\nrecent:\n{}\n\nRespond as {mind}, short. Only cite causes present in EVIDENCE.",
            trigger.label(),
            line,
            exit,
            if recent.is_empty() {
                "  (none)".into()
            } else {
                recent
                    .iter()
                    .map(|h| format!("  - {h}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        )
    }
}

fn available_tools_block(session: &ShellSession) -> String {
    let mut lines = vec!["- serve (built-in static server)".into()];
    for name in session.caps.available_names() {
        if let Some(info) = session.caps.get(&name) {
            let ver = info.version.as_deref().unwrap_or("?");
            lines.push(format!("- {name} ({ver})"));
        }
    }
    if lines.len() == 1 {
        lines.push("- (no tracked external tools detected)".into());
    }
    lines.join("\n")
}

/// Lightweight snapshot of the host session for PHI (no balloon).
fn live_glance(session: &ShellSession) -> String {
    use std::fs;

    let scopes: Vec<&str> = crate::permissions::Scope::ALL
        .iter()
        .filter(|s| {
            matches!(
                session.permissions.check(**s),
                crate::permissions::Grant::Allow
            )
        })
        .map(|s| s.as_str())
        .collect();
    let scopes = if scopes.is_empty() {
        "(none granted)".into()
    } else {
        scopes.join(", ")
    };

    let mut files = Vec::new();
    if let Ok(rd) = fs::read_dir(&session.cwd) {
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries.into_iter().take(10) {
            let name = e.file_name().to_string_lossy().into_owned();
            let mark = if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                "/"
            } else {
                ""
            };
            files.push(format!("{name}{mark}"));
        }
    }
    let files = if files.is_empty() {
        "(empty or unreadable)".into()
    } else {
        files.join(", ")
    };

    format!(
        "cwd: {}\nscopes: {scopes}\nentries: {files}\nmind_watch: {}\ncortex_events: {}",
        session.cwd.display(),
        if session.watcher_enabled { "on" } else { "off" },
        session.cortex.events.len(),
    )
}

fn truncate_str(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

/// Scrub model fluff so the aloe block stays clean.
fn clean_mind_text(text: &str) -> String {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut t = line.trim().to_string();
        if t.is_empty() {
            continue;
        }
        // strip common fence / protocol junk
        if t.starts_with("```") || t.starts_with("LUMEN_MIND") || t == "---" {
            continue;
        }
        if t.starts_with("```") {
            continue;
        }
        // drop decorative prompt echoes the model sometimes invents
        if t.contains("✦ Lumen") && t.chars().count() < 24 {
            continue;
        }
        // light cleanup of markdown bold
        t = t.replace("**", "");
        t = t
            .trim_start_matches(['#', '-', '*', '•'])
            .trim()
            .to_string();
        if t.is_empty() {
            continue;
        }
        out.push(t);
        if out.len() >= 6 {
            break;
        }
    }
    out.join("\n")
}

fn with_thinking_buffer<F, T>(label: &str, work: F) -> T
where
    F: FnOnce() -> T + Send,
    T: Send,
{
    // Avoid leaking transient frames into logs, pipes, and test captures.
    if !crate::tty::stderr_is_tty() {
        return work();
    }

    let done = Arc::new(AtomicBool::new(false));
    let flag = done.clone();
    let label = label.to_string();

    let spinner = thread::spawn(move || {
        // Two counter-moving strands form a compact double helix. Unicode
        // escapes keep Windows builds independent of the active code page.
        let frames = [
            "\u{25cf}\u{2572}  \u{2571}\u{25cb}",
            " \u{2572}\u{25cf}\u{25cb}\u{2571} ",
            "  \u{25cb}\u{25cf}  ",
            " \u{2571}\u{25cb}\u{25cf}\u{2572} ",
            "\u{25cb}\u{2571}  \u{2572}\u{25cf}",
            " \u{2571}\u{25cf}\u{25cb}\u{2572} ",
            "  \u{25cf}\u{25cb}  ",
            " \u{2572}\u{25cb}\u{25cf}\u{2571} ",
        ];
        let mut i = 0usize;
        while !flag.load(Ordering::Relaxed) {
            let frame = frames[i % frames.len()];
            eprint!(
                "\r{} {}  synthesizing reply   ",
                LumenTheme::aloe_bold().paint(format!("  {frame} {label}")),
                LumenTheme::muted().paint("")
            );
            let _ = io::stderr().flush();
            thread::sleep(Duration::from_millis(110));
            i += 1;
        }
        eprint!("\r{}\r", " ".repeat(72));
        let _ = io::stderr().flush();
    });

    let result = work();
    done.store(true, Ordering::Relaxed);
    let _ = spinner.join();
    result
}

/// Run mind-watch / chat (blocking, with buffer animation).
pub fn reflect(session: &mut ShellSession, line: &str, exit: i32, trigger: WatchTrigger) {
    let force_awake = matches!(
        trigger,
        WatchTrigger::Manual | WatchTrigger::Chat | WatchTrigger::UnmappedNl
    );

    if session.watcher_provider == ProviderKind::Off {
        if force_awake {
            eprintln!(
                "  {}",
                LumenTheme::warn_style().paint(
                    "mind provider is off — run:  api grok  ·  api hybrid  ·  api ollama"
                )
            );
        }
        return;
    }
    if !session.watcher_enabled && !force_awake {
        return;
    }

    // Preflight cloud minds before building large prompts (skip Perci-only hybrid local path later).
    let needs_full_mind_preflight = matches!(
        session.watcher_provider,
        ProviderKind::OpenRouter | ProviderKind::Xai | ProviderKind::Ollama
    ) && !(session.config.perci_hybrid && crate::perci_bridge::probe_ready());
    if force_awake
        && needs_full_mind_preflight
        && !providers::provider_ready(session.watcher_provider)
    {
        eprintln!(
            "  {}",
            LumenTheme::warn_style().paint(providers::preflight_hint(session.watcher_provider))
        );
        // Still try hybrid local / perci fallback below if hybrid is on.
        if !session.config.perci_hybrid || !crate::perci_bridge::probe_ready() {
            return;
        }
    }

    match trigger {
        WatchTrigger::AfterCommand => {
            if !session.watcher_reflect_always && exit == 0 {
                return;
            }
            if should_skip_line(line) {
                return;
            }
        }
        WatchTrigger::Unknown | WatchTrigger::Failure => {
            if should_skip_line(line) {
                return;
            }
        }
        WatchTrigger::Chat | WatchTrigger::UnmappedNl | WatchTrigger::Manual => {}
    }

    if should_skip_line(line)
        && !matches!(
            trigger,
            WatchTrigger::Manual | WatchTrigger::Chat | WatchTrigger::UnmappedNl
        )
    {
        return;
    }

    let mind = session.mind_name();
    let user = build_user_prompt(session, line, exit, trigger, &mind);
    let system = system_for(trigger, &mind);
    let model = session.watcher_model.clone();
    let provider = session.watcher_provider;
    let endpoint = session.watcher_endpoint.clone();
    let cascade = session.config.mind_cascade;

    // ── Phase 3 hybrid: Perci tool first-hop when full mind is selected ──
    // Perci alone (`api perci`) skips hybrid and answers only via Perci.
    let hybrid_on = session.config.perci_hybrid
        && provider != ProviderKind::Perci
        && provider != ProviderKind::Off
        && crate::perci_bridge::probe_ready();
    let force_deep = matches!(
        trigger,
        WatchTrigger::Failure | WatchTrigger::Unknown
    ) || looks_force_deep_line(line);

    if hybrid_on && matches!(
        trigger,
        WatchTrigger::Chat | WatchTrigger::Manual | WatchTrigger::UnmappedNl | WatchTrigger::AfterCommand
    ) {
        // Classify against the human line (not the whole evidence prompt).
        let route_text = line.trim();
        if !route_text.is_empty() {
            match crate::perci_bridge::hybrid_decide(route_text, force_deep) {
                crate::perci_bridge::HybridDecision::Local { classify, answer } => {
                    let cleaned = clean_mind_text(&answer);
                    if !cleaned.is_empty() {
                        let ms_tag = format!(
                            "perci·{} s={}",
                            classify.label, classify.score
                        );
                        print_hybrid_local(&cleaned, cascade, &ms_tag);
                        session.last_mind_exchange = Some((line.to_string(), cleaned));
                        return;
                    }
                }
                crate::perci_bridge::HybridDecision::Escalate { classify, reason } => {
                    // Soft breadcrumb; full mind continues below.
                    if let Some(c) = &classify {
                        eprintln!(
                            "  {}",
                            LumenTheme::muted().paint(format!(
                                "perci → {} ({} s={}) · escalate: {reason}",
                                c.label, "route", c.score
                            ))
                        );
                    } else {
                        eprintln!(
                            "  {}",
                            LumenTheme::muted()
                                .paint(format!("perci → escalate: {reason}"))
                        );
                    }
                    // Inject domain hint into system for the full mind.
                    let system = if let Some(c) = classify {
                        format!("{system}\n\n{}", crate::perci_bridge::domain_hint(&c))
                    } else {
                        system
                    };
                    return complete_full_mind(
                        session, line, &mind, &system, &user, provider, &model, &endpoint, cascade,
                        trigger,
                    );
                }
            }
        }
    }

    complete_full_mind(
        session, line, &mind, &system, &user, provider, &model, &endpoint, cascade, trigger,
    );
}

fn looks_force_deep_line(line: &str) -> bool {
    let t = line.to_lowercase();
    t.contains("error")
        || t.contains("failed")
        || t.contains("panic")
        || t.contains("cargo check")
        || t.contains("compile")
}

fn complete_full_mind(
    session: &mut ShellSession,
    line: &str,
    mind: &str,
    system: &str,
    user: &str,
    provider: ProviderKind,
    model: &str,
    endpoint: &str,
    cascade: bool,
    trigger: WatchTrigger,
) {
    let t0 = Instant::now();
    let result = with_thinking_buffer(mind, || {
        providers::complete(provider, model, system, user, endpoint)
    });
    let ms = t0.elapsed().as_millis();

    match result {
        Ok(text) => {
            let cleaned = clean_mind_text(&text);
            if cleaned.is_empty() {
                eprintln!(
                    "  {}",
                    LumenTheme::muted().paint(format!("{mind}: (empty reply)"))
                );
                return;
            }
            print_mind_block(mind, &cleaned, trigger, cascade, ms);
            session.last_mind_exchange = Some((line.to_string(), cleaned));
            // Model output never validates itself. `phi good`, `phi correct`,
            // or `phi learn` is the human evidence gate for durable learning.
        }
        Err(e) => {
            // Offline rescue: if full mind fails and Perci is ready, try tool path.
            if crate::perci_bridge::probe_ready() && (trigger.is_chat() || matches!(trigger, WatchTrigger::Manual | WatchTrigger::Unknown)) {
                if let Ok(fallback) = crate::perci_bridge::ask(line) {
                    let cleaned = clean_mind_text(&fallback);
                    if !cleaned.is_empty() && !cleaned.starts_with("Commands:") {
                        eprintln!(
                            "  {}",
                            LumenTheme::warn_style().paint(format!(
                                "{mind} offline · perci tool fallback"
                            ))
                        );
                        print_hybrid_local(&cleaned, cascade, "fallback");
                        session.last_mind_exchange = Some((line.to_string(), cleaned));
                        return;
                    }
                }
            }
            eprintln!(
                "  {} {}",
                LumenTheme::warn_style().paint(format!("{}:", mind.to_lowercase())),
                LumenTheme::muted().paint(e)
            );
            if trigger.is_chat() || matches!(trigger, WatchTrigger::Unknown) {
                eprintln!(
                    "  {}",
                    LumenTheme::muted()
                        .paint("Is Ollama running?  ollama serve  ·  ollama pull phi4-mini  ·  or: api hybrid / perci")
                );
            }
        }
    }
}

fn print_hybrid_local(text: &str, cascade: bool, route_tag: &str) {
    println!();
    println!(
        "  {} {}  {}",
        LumenTheme::aloe_bold().paint("◈ PERCI"),
        LumenTheme::muted().paint("· tool"),
        LumenTheme::muted().paint(route_tag)
    );
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.is_empty())
        .collect();
    if cascade && lines.len() > 1 {
        for (i, line) in lines.iter().enumerate() {
            println!("  {} {}", LumenTheme::aloe_style().paint("│"), line);
            if i + 1 < lines.len() {
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
        }
    } else {
        for line in lines {
            println!("  {} {}", LumenTheme::aloe_style().paint("│"), line);
        }
    }
    println!();
}

fn print_mind_block(mind: &str, text: &str, trigger: WatchTrigger, cascade: bool, ms: u128) {
    println!();
    let tag = if trigger.is_chat() {
        "reply"
    } else {
        trigger.label()
    };
    println!(
        "  {} {}  {}",
        LumenTheme::aloe_bold().paint(format!("◈ {mind}")),
        LumenTheme::muted().paint(format!("· {tag}")),
        LumenTheme::muted().paint(format!("{ms}ms"))
    );

    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.trim_end())
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        println!();
        return;
    }

    if cascade && crate::tty::stdout_is_tty() {
        cascade_vertical(&lines);
    } else {
        let aloe = LumenTheme::aloe_style();
        let rail = nu_ansi_term::Style::new()
            .fg(nu_ansi_term::Color::Rgb(70, 150, 110))
            .paint("│");
        for line in &lines {
            println!("  {rail} {}", aloe.paint(*line));
        }
    }
    println!();
}

/// Top→bottom cascade — snappy (no L→R typewriter).
fn cascade_vertical(lines: &[&str]) {
    let aloe = LumenTheme::aloe_style();
    let aloe_bold = LumenTheme::aloe_bold();
    let rail = nu_ansi_term::Style::new()
        .fg(nu_ansi_term::Color::Rgb(70, 150, 110))
        .paint("│");

    for (i, line) in lines.iter().enumerate() {
        let style = if i + 1 == lines.len() {
            aloe_bold
        } else {
            aloe
        };
        // Soft pre-flash then solid — vertical charge feel
        let dim = nu_ansi_term::Style::new().fg(nu_ansi_term::Color::Rgb(55, 110, 80));
        print!("  {rail} {}", dim.paint(*line));
        let _ = io::stdout().flush();
        thread::sleep(Duration::from_millis(14));
        print!("\r\x1b[2K");
        println!("  {rail} {}", style.paint(*line));
        let _ = io::stdout().flush();
        thread::sleep(Duration::from_millis(22));
    }
}

pub fn print_status(session: &ShellSession) {
    let mind = session.mind_name();
    let on = session.watcher_enabled && session.watcher_provider != ProviderKind::Off;
    println!(
        "{}  {}",
        LumenTheme::heading().paint("Mind watch"),
        if on {
            LumenTheme::success_style().paint("active")
        } else {
            LumenTheme::warn_style().paint("idle")
        }
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("voice   "),
        LumenTheme::aloe_bold().paint(mind.as_str())
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("provider"),
        LumenTheme::accent().paint(session.watcher_provider.label())
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("model   "),
        LumenTheme::body().paint(session.watcher_model.as_str())
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("endpoint"),
        LumenTheme::body().paint(session.watcher_endpoint.as_str())
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("reflect "),
        LumenTheme::body().paint(if session.watcher_reflect_always {
            "every command + explicit asks  (phi errors = shell-first)"
        } else {
            "questions · unknown · errors only  (default · snappy)"
        })
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("cascade "),
        LumenTheme::body().paint(if session.config.mind_cascade {
            "vivid top→bottom  (phi instant = off)"
        } else {
            "instant"
        })
    );
    println!(
        "  {} {} events · selective (no errors / no code)",
        LumenTheme::muted().paint("cortex  "),
        LumenTheme::aloe_style().paint(session.cortex.events.len().to_string())
    );
    println!(
        "  {}",
        LumenTheme::muted()
            .paint("phi <q> · phi on|off · phi always|errors · phi vivid|instant · api · cortex")
    );
}

/// Boot face: one living line after the banner.
pub fn print_cortex_pulse(session: &ShellSession) {
    let n = session.cortex.events.len();
    let mind = session.mind_name();
    let awake = session.watcher_enabled && session.watcher_provider != ProviderKind::Off;
    let face = if awake { "◈" } else { "◌" };
    let face_s = if awake {
        LumenTheme::aloe_bold().paint(face)
    } else {
        LumenTheme::muted().paint(face)
    };
    let voice = if awake {
        LumenTheme::aloe_style().paint(mind.as_str())
    } else {
        LumenTheme::muted().paint("—")
    };
    let mem = if n == 0 {
        LumenTheme::muted().paint("cortex empty".to_string())
    } else {
        LumenTheme::aloe_style().paint(format!("cortex · {n}"))
    };
    let mode = if session.watcher_reflect_always {
        "watch:all"
    } else {
        "watch:smart"
    };
    println!(
        "  {}  {} {}  {}  {}  {}",
        LumenTheme::accent().paint("MIND"),
        face_s,
        LumenTheme::prompt_name().paint("✦ Lumen"),
        voice,
        mem,
        LumenTheme::muted().paint(mode.replace(':', " "))
    );
}
