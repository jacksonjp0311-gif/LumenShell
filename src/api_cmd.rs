//! `api` and `phi` builtins — provider menu + mind-watch control.

use crate::commands::{Command, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::learning::FeedbackKind;
use crate::providers::{self, ProviderKind};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;
use crate::watcher::{self, WatchTrigger};

pub fn register_api_commands(reg: &mut CommandRegistry) {
    reg.register(Box::new(PhiCmd));
    reg.register(Box::new(ApiCmd));
}

struct PhiCmd;
impl Command for PhiCmd {
    fn name(&self) -> &str {
        "phi"
    }
    fn aliases(&self) -> &[&str] {
        &["watch", "watcher"]
    }
    fn summary(&self) -> &str {
        "Mind-watch — observe commands, suggest evolution (name follows API)"
    }
    fn help(&self) -> &str {
        "phi                 status\n\
         phi on|off          enable mind-watch\n\
         phi smart|errors    shell-first — only explicit asks / failures (default)\n\
         phi always          reflect after every command (slower)\n\
         phi vivid|instant   cascade animation on/off\n\
         phi good            approve the last reply\n\
         phi bad <reason>    reject the last reply with a reason\n\
         phi correct <text>  store the preferred answer\n\
         phi learn <fact>    approve a durable Cortex fact\n\
         phi lessons         learning receipt status\n\
         phi train dataset   export approved JSONL examples\n\
         phi act <task>      bounded workspace agent (snapshot + receipts)\n\
         phi recurse <task>  governed three-cycle self-improvement loop\n\
         phi fix [hint]      repair the last captured failure\n\
         phi <question>      ask the active mind (does not execute)"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            watcher::print_status(s);
            return Ok(CommandOutput::ok());
        }
        let mind = s.mind_name();
        match args[0].to_lowercase().as_str() {
            "on" | "enable" | "start" => {
                ensure_mind_ready(s);
                let mind = s.mind_name();
                println!(
                    "{}",
                    LumenTheme::aloe_style().paint(format!(
                        "{mind} mind-watch online · observes, never executes"
                    ))
                );
            }
            "off" | "disable" | "stop" => {
                s.watcher_enabled = false;
                s.config.watcher_enabled = false;
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::muted().paint(format!("{mind} mind-watch offline"))
                );
            }
            "always" | "all" => {
                s.watcher_reflect_always = true;
                s.config.watcher_reflect_always = true;
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::warn_style().paint(format!(
                        "{mind} reflects after every command · slower · phi smart to undo"
                    ))
                );
            }
            "errors" | "error" | "unknown" | "smart" | "snap" | "snappy" => {
                s.watcher_reflect_always = false;
                s.config.watcher_reflect_always = false;
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::aloe_style().paint(format!(
                        "{mind} smart mode · questions + unknown + errors only"
                    ))
                );
            }
            "vivid" | "cascade" | "pretty" => {
                s.config.mind_cascade = true;
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::aloe_style().paint("mind cascade · top→bottom vivid")
                );
            }
            "instant" | "fast" | "plain" => {
                s.config.mind_cascade = false;
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::muted().paint("mind cascade off · instant print")
                );
            }
            "good" => record_feedback(s, FeedbackKind::Good, "approved")?,
            "bad" => record_feedback(s, FeedbackKind::Bad, &args[1..].join(" "))?,
            "correct" | "correction" => {
                let correction = args[1..].join(" ");
                if correction.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "phi correct <preferred answer>"));
                }
                record_feedback(s, FeedbackKind::Correction, &correction)?;
                let _ = s.cortex.remember(
                    crate::cortex_mem::EventKind::Insight,
                    &correction,
                    "human-correction",
                    vec!["approved".into(), "correction".into()],
                );
            }
            "learn" => {
                let fact = args[1..].join(" ");
                if fact.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "phi learn <fact or preference>"));
                }
                let stored = s.cortex.remember(
                    crate::cortex_mem::EventKind::Preference,
                    &fact,
                    "human-approved",
                    vec!["approved".into(), "phi-learn".into()],
                )?;
                println!(
                    "{}",
                    LumenTheme::aloe_style().paint(if stored {
                        "PHI retained the approved lesson"
                    } else {
                        "lesson was duplicate or did not pass memory filters"
                    })
                );
            }
            "lessons" | "feedback" => {
                println!(
                    "{} {}",
                    LumenTheme::heading().paint("PHI learning receipts"),
                    s.learning.receipts.len()
                );
                println!(
                    "  {}",
                    LumenTheme::muted().paint(
                        crate::learning::LearningStore::path()?
                            .display()
                            .to_string()
                    )
                );
            }
            "train" if args.get(1).map(|s| s.as_str()) == Some("dataset") => {
                let path = s.learning.export_jsonl()?;
                println!(
                    "{} {}",
                    LumenTheme::success_style().paint("approved dataset:"),
                    LumenTheme::body().paint(path.display().to_string())
                );
                println!(
                    "  {}",
                    LumenTheme::muted().paint("export only; model weights were not changed")
                );
            }
            "act" | "do" => {
                let task = args[1..].join(" ");
                if task.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "phi act <task>"));
                }
                ensure_mind_ready(s);
                crate::act::run_task(s, &task)?;
                s.skip_next_reflect = true;
            }
            "recurse" | "recursive" | "evolve" | "transcend" => {
                let task = args[1..].join(" ");
                if task.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "phi recurse <task>"));
                }
                ensure_mind_ready(s);
                crate::act::run_recursive_task(s, &task)?;
                s.skip_next_reflect = true;
            }
            "fix" | "repair" => {
                ensure_mind_ready(s);
                crate::act::run_fix(s, &args[1..].join(" "))?;
                s.skip_next_reflect = true;
            }
            "status" | "st" => {
                watcher::print_status(s);
            }
            "help" | "?" => {
                println!("{}", self.help());
            }
            _ => {
                // Manual question — never executes shell.
                ensure_mind_ready(s);
                let q = args.join(" ");
                watcher::reflect(s, &q, 0, WatchTrigger::Manual);
                s.skip_next_reflect = true;
            }
        }
        Ok(CommandOutput::ok())
    }
}

fn record_feedback(s: &mut ShellSession, kind: FeedbackKind, feedback: &str) -> LumenResult<()> {
    let (prompt, response) = s
        .last_mind_exchange
        .clone()
        .ok_or_else(|| LumenError::Other("no completed PHI reply to rate yet".into()))?;
    let receipt_id = s
        .learning
        .record(
            kind,
            &prompt,
            &response,
            feedback,
            s.watcher_provider.as_str(),
            &s.watcher_model,
        )?
        .id
        .clone();
    if kind == FeedbackKind::Good {
        let _ = s.cortex.remember(
            crate::cortex_mem::EventKind::Insight,
            &response,
            "human-approved",
            vec!["approved".into(), "phi-good".into()],
        );
    }
    println!(
        "{} {}",
        LumenTheme::success_style().paint("learning receipt"),
        LumenTheme::muted().paint(&receipt_id[..8])
    );
    Ok(())
}

/// Make sure a real provider is selected before talking to the mind.
fn ensure_mind_ready(s: &mut ShellSession) {
    s.watcher_enabled = true;
    if s.watcher_provider == ProviderKind::Off {
        s.watcher_provider = ProviderKind::Ollama;
        s.watcher_model = providers::default_model(ProviderKind::Ollama).into();
        s.config.watcher_provider = s.watcher_provider.as_str().into();
        s.config.watcher_model = s.watcher_model.clone();
    }
    s.config.watcher_enabled = true;
    persist_watcher(s);
}

/// Persist watcher settings unless a bench/no-save env is set.
fn persist_watcher(s: &ShellSession) {
    if std::env::var("LUMEN_BENCH").is_ok() || std::env::var("LUMEN_NO_SAVE_WATCHER").is_ok() {
        return;
    }
    let _ = s.config.save();
}

struct ApiCmd;
impl Command for ApiCmd {
    fn name(&self) -> &str {
        "api"
    }
    fn aliases(&self) -> &[&str] {
        &["provider", "providers", "models"]
    }
    fn summary(&self) -> &str {
        "Select AI provider (Ollama / OpenRouter / xAI)"
    }
    fn help(&self) -> &str {
        "api                 list providers\napi ollama|openrouter|xai|off\napi model <name>     set model id\napi key [clear]      load/clear OpenRouter key for this session\napi endpoint <url>   set Ollama base URL"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            print_api_menu(s);
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "list" | "ls" | "menu" => {
                print_api_menu(s);
            }
            "key" | "token" => {
                if args.get(1).map(|v| v.as_str()) == Some("clear") {
                    providers::clear_openrouter_session_key();
                    println!(
                        "{}",
                        LumenTheme::muted().paint("OpenRouter session key cleared")
                    );
                } else {
                    prompt_openrouter_key()?;
                }
            }
            "model" => {
                let m = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("api model <name>".into()))?;
                s.watcher_model = m.clone();
                s.config.watcher_model = m.clone();
                persist_watcher(s);
                let mind = s.mind_name();
                println!(
                    "{} {}  {} {}",
                    LumenTheme::success_style().paint("model ="),
                    LumenTheme::body().paint(m.as_str()),
                    LumenTheme::muted().paint("voice"),
                    LumenTheme::aloe_bold().paint(mind)
                );
            }
            "endpoint" | "url" => {
                let u = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("api endpoint <url>".into()))?;
                s.watcher_endpoint = u.clone();
                s.config.watcher_endpoint = u.clone();
                persist_watcher(s);
                println!(
                    "{}",
                    LumenTheme::success_style().paint(format!("endpoint = {u}"))
                );
            }
            "help" => {
                println!(
                    "{}",
                    LumenTheme::muted()
                        .paint("api | api ollama|openrouter|xai|off | api model <name>")
                );
            }
            other => {
                let kind = ProviderKind::parse(other).ok_or_else(|| {
                    LumenError::InvalidArgs(format!(
                        "unknown provider '{other}' — try: ollama · openrouter · xai · off"
                    ))
                })?;
                if kind == ProviderKind::OpenRouter {
                    ensure_openrouter_key()?;
                }
                s.watcher_provider = kind;
                s.config.watcher_provider = kind.as_str().into();
                if kind == ProviderKind::Off {
                    s.watcher_enabled = false;
                    s.config.watcher_enabled = false;
                } else {
                    s.watcher_enabled = true;
                    s.config.watcher_enabled = true;
                    // Reset model to provider default if switching
                    let def = providers::default_model(kind);
                    if !def.is_empty() {
                        s.watcher_model = def.into();
                        s.config.watcher_model = def.into();
                    }
                }
                persist_watcher(s);
                let mind = s.mind_name();
                println!(
                    "{} {} · model {} · voice {}",
                    LumenTheme::success_style().paint("api →"),
                    LumenTheme::accent().paint(kind.label()),
                    LumenTheme::body().paint(s.watcher_model.as_str()),
                    LumenTheme::aloe_bold().paint(mind.as_str())
                );
                if kind != ProviderKind::Off {
                    println!(
                        "  {}",
                        LumenTheme::muted().paint(
                            "Mind-watch observes only — never executes. Cortex memory stays aligned."
                        )
                    );
                }
            }
        }
        Ok(CommandOutput::ok())
    }
}

fn ensure_openrouter_key() -> LumenResult<()> {
    if providers::has_openrouter_key() {
        return Ok(());
    }
    prompt_openrouter_key()
}

fn prompt_openrouter_key() -> LumenResult<()> {
    println!(
        "{}",
        LumenTheme::heading().paint("OpenRouter authentication")
    );
    println!(
        "  {}",
        LumenTheme::muted().paint(
            "Paste your key below. Input is hidden and retained only for this Lumen process."
        )
    );
    let key = rpassword::prompt_password("  OpenRouter key: ")
        .map_err(|e| LumenError::Other(format!("could not read OpenRouter key: {e}")))?;
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(LumenError::InvalidArgs(
            "OpenRouter key cannot be empty".into(),
        ));
    }
    providers::set_openrouter_session_key(key);
    println!(
        "{}",
        LumenTheme::success_style().paint(
            "OpenRouter key loaded in memory - not written to config, Cortex, history, or receipts"
        )
    );
    Ok(())
}

fn print_api_menu(s: &ShellSession) {
    let mind = s.mind_name();
    println!("{}", LumenTheme::heading().paint("API / mind providers"));
    println!(
        "  {}",
        LumenTheme::muted()
            .paint("Pick a backend — shell voice name follows the model (PHI is local default)")
    );
    println!();
    for c in providers::catalog() {
        let active = if c.kind == ProviderKind::Off {
            !s.watcher_enabled || s.watcher_provider == ProviderKind::Off
        } else {
            s.watcher_enabled && s.watcher_provider == c.kind
        };
        let mark = if active { "▸" } else { " " };
        let ready = if c.ready {
            LumenTheme::success_style().paint("ready")
        } else {
            LumenTheme::warn_style().paint("setup")
        };
        let voice = providers::mind_display_name(c.kind, c.model_hint);
        println!(
            "  {} {}  {}  {}  {}  {}",
            LumenTheme::accent().paint(mark),
            LumenTheme::body().paint(format!("{:<12}", c.id)),
            LumenTheme::muted().paint(c.model_hint),
            ready,
            LumenTheme::aloe_style().paint(format!("{voice:<8}")),
            LumenTheme::muted().paint(c.note)
        );
    }
    println!();
    println!(
        "  {} {} / {}  {} {}",
        LumenTheme::muted().paint("active:"),
        LumenTheme::accent().paint(s.watcher_provider.as_str()),
        LumenTheme::body().paint(s.watcher_model.as_str()),
        LumenTheme::muted().paint("voice"),
        LumenTheme::aloe_bold().paint(mind)
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("api ollama | api openrouter | api xai | api off")
    );
}
