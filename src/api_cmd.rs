//! `api` and `phi` builtins — provider menu + mind-watch control.

use crate::commands::{Command, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::keystore::{self, KeySlot};
use crate::learning::FeedbackKind;
use crate::providers::{self, ProviderKind};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;
use crate::watcher::{self, WatchTrigger};

pub fn register_api_commands(reg: &mut CommandRegistry) {
    reg.register(Box::new(PhiCmd));
    reg.register(Box::new(ApiCmd));
    reg.register(Box::new(PerciCmd));
}

/// Direct Perci interconnect — local Bitwork mind beside Lumen.
struct PerciCmd;
impl Command for PerciCmd {
    fn name(&self) -> &str {
        "perci"
    }
    fn aliases(&self) -> &[&str] {
        &["bitwork"]
    }
    fn summary(&self) -> &str {
        "Local Perci mind — associative weights, train staging, status"
    }
    fn help(&self) -> &str {
        "perci                 status (in-tree LumenShell/perci)\n\
         perci on|use          Perci-only answers (tool mode · not hybrid)\n\
         perci hybrid on|off   Phase 3: classify → local or escalate to full mind\n\
         perci ask <q>         one-shot through Perci weights\n\
         perci classify <q>    Phase 2: domain label + score (JSON)\n\
         perci train           stage approved Lumen receipts for weight rebuild\n\
         perci path            print home / binary / weights\n\
         \n\
         Perci is a local Bitwork tool (200 MiB), not a full mind. Hybrid uses it\n\
         as first-hop; PHI/NEMO/GROK handle code, failures, and deep work."
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            crate::perci_bridge::print_status();
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "status" | "st" => {
                crate::perci_bridge::print_status();
            }
            "on" | "use" | "enable" => {
                if !crate::perci_bridge::probe_ready() {
                    crate::perci_bridge::print_status();
                    return Ok(CommandOutput::err(1, "Perci not ready"));
                }
                s.watcher_provider = ProviderKind::Perci;
                s.watcher_model = providers::default_model(ProviderKind::Perci).into();
                s.watcher_enabled = true;
                s.config.watcher_provider = "perci".into();
                s.config.watcher_model = s.watcher_model.clone();
                s.config.watcher_enabled = true;
                persist_watcher(s);
                println!(
                    "{} {}  {}",
                    LumenTheme::success_style().paint("mind ="),
                    LumenTheme::aloe_bold().paint("PERCI"),
                    LumenTheme::muted().paint("tool-only · offline (prefer: api hybrid)")
                );
            }
            "hybrid" => {
                let sub = args.get(1).map(|s| s.as_str()).unwrap_or("on");
                match sub {
                    "on" | "true" | "1" | "enable" => {
                        s.config.perci_hybrid = true;
                        if s.watcher_provider == ProviderKind::Perci {
                            // Hybrid needs a full mind behind Perci — default Ollama.
                            s.watcher_provider = ProviderKind::Ollama;
                            s.watcher_model =
                                providers::default_model(ProviderKind::Ollama).into();
                            s.config.watcher_provider = "ollama".into();
                            s.config.watcher_model = s.watcher_model.clone();
                        }
                        s.watcher_enabled = true;
                        s.config.watcher_enabled = true;
                        persist_watcher(s);
                        println!(
                            "{} {}",
                            LumenTheme::success_style().paint("hybrid on"),
                            LumenTheme::muted().paint(
                                "Perci classifies → local tool or escalate to full mind"
                            )
                        );
                    }
                    "off" | "false" | "0" | "disable" => {
                        s.config.perci_hybrid = false;
                        persist_watcher(s);
                        println!(
                            "{}",
                            LumenTheme::muted().paint("hybrid off · full mind only (no Perci hop)")
                        );
                    }
                    "status" | "st" => {
                        println!(
                            "hybrid={}  provider={}  perci={}",
                            s.config.perci_hybrid,
                            s.watcher_provider.as_str(),
                            if crate::perci_bridge::probe_ready() {
                                "ready"
                            } else {
                                "miss"
                            }
                        );
                    }
                    other => {
                        return Ok(CommandOutput::err(
                            1,
                            format!("perci hybrid on|off|status — not '{other}'"),
                        ));
                    }
                }
            }
            "classify" | "route" => {
                let q = args[1..].join(" ");
                if q.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "perci classify <text>"));
                }
                match crate::perci_bridge::classify(&q) {
                    Ok(c) => {
                        let path = if c.prefers_local() {
                            "local-ok"
                        } else {
                            "escalate"
                        };
                        println!(
                            "{} {}  score={} overlap={}  → {}",
                            LumenTheme::heading().paint("domain"),
                            LumenTheme::aloe_bold().paint(&c.label),
                            c.score,
                            c.overlap,
                            LumenTheme::muted().paint(path)
                        );
                    }
                    Err(e) => return Ok(CommandOutput::err(1, e)),
                }
            }
            "ask" | "q" => {
                let q = args[1..].join(" ");
                if q.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "perci ask <question>"));
                }
                match crate::perci_bridge::ask(&q) {
                    Ok(text) => {
                        s.last_mind_exchange = Some((q.clone(), text.clone()));
                        println!("{}", LumenTheme::aloe_style().paint(text));
                    }
                    Err(e) => {
                        return Ok(CommandOutput::err(1, e));
                    }
                }
            }
            "train" | "export" | "stage" => {
                let path = crate::perci_bridge::export_training_staging()?;
                println!(
                    "{} {}",
                    LumenTheme::success_style().paint("staged"),
                    LumenTheme::body().paint(path.display().to_string())
                );
                println!(
                    "{}",
                    LumenTheme::muted().paint(
                        "review/redact → rebuild in Perci: python scripts/build_weights.py"
                    )
                );
            }
            "path" | "home" | "where" => {
                match crate::perci_bridge::discover() {
                    Some(inst) => {
                        println!("PERCI_HOME={}", inst.home.display());
                        println!("PERCI_BIN={}", inst.binary.display());
                        println!("PERCI_WEIGHTS={}", inst.weights.display());
                    }
                    None => {
                        return Ok(CommandOutput::err(
                            1,
                            "Perci not discovered — set PERCI_HOME",
                        ));
                    }
                }
            }
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
            }
            other => {
                // Bare question: `perci who are you`
                let q = std::iter::once(other.to_string())
                    .chain(args[1..].iter().cloned())
                    .collect::<Vec<_>>()
                    .join(" ");
                match crate::perci_bridge::ask(&q) {
                    Ok(text) => {
                        s.last_mind_exchange = Some((q, text.clone()));
                        println!("{}", LumenTheme::aloe_style().paint(text));
                    }
                    Err(e) => return Ok(CommandOutput::err(1, e)),
                }
            }
        }
        Ok(CommandOutput::ok())
    }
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
    if kind == FeedbackKind::Good || kind == FeedbackKind::Correction {
        let _ = s.cortex.remember(
            crate::cortex_mem::EventKind::Insight,
            if kind == FeedbackKind::Correction {
                feedback
            } else {
                &response
            },
            "human-approved",
            vec!["approved".into(), "phi-good".into()],
        );
        // Grow Nexus: candidate procedural lesson from human-approved exchange.
        if let Ok(root) = crate::forge_bridge::paths::discover_repository_root(&s.cwd) {
            match crate::procedural::ingest_feedback_lesson(
                &root,
                &prompt,
                if kind == FeedbackKind::Correction {
                    feedback
                } else {
                    &response
                },
                s.watcher_provider.as_str(),
                &s.watcher_model,
            ) {
                Ok(Some(id)) => {
                    println!(
                        "{} {}",
                        LumenTheme::aloe_style().paint("nexus lesson candidate"),
                        LumenTheme::muted().paint(id)
                    );
                }
                Ok(None) => {}
                Err(e) => {
                    eprintln!(
                        "  {}",
                        LumenTheme::muted().paint(format!("lesson ingest skipped: {e}"))
                    );
                }
            }
        }
    }
    println!(
        "{} {}",
        LumenTheme::success_style().paint("learning receipt"),
        LumenTheme::muted().paint(&receipt_id[..8.min(receipt_id.len())])
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("next: perci train  ·  align  ·  evolve")
    );
    Ok(())
}

/// Make sure a real provider is selected before talking to the mind.
fn ensure_mind_ready(s: &mut ShellSession) {
    s.watcher_enabled = true;
    if s.watcher_provider == ProviderKind::Off {
        // Prefer GROK → NEMO → Ollama when bootstrapping.
        let full = providers::prefer_full_mind(ProviderKind::Off);
        s.watcher_provider = full;
        s.watcher_model = providers::default_model(full).into();
        s.config.watcher_provider = s.watcher_provider.as_str().into();
        s.config.watcher_model = s.watcher_model.clone();
    }
    s.config.watcher_enabled = true;
    persist_watcher(s);
    if !providers::provider_ready(s.watcher_provider) {
        eprintln!(
            "  {}",
            LumenTheme::warn_style().paint(providers::preflight_hint(s.watcher_provider))
        );
    }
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
        "Mind presets: NEMO · GROK · PHI · hybrid combos · Perci · keys"
    }
    fn help(&self) -> &str {
        "api                         list presets + key readiness\n\
         api presets                 same as list\n\
         api nemo | hybrid-nemo      NEMO full mind / Perci+NEMO\n\
         api grok | hybrid-grok      GROK full mind / Perci+GROK\n\
         api phi  | hybrid-phi       local PHI / Perci+PHI\n\
         api hybrid                  Perci hop; keep current full mind\n\
         api perci | off             tool-only / mind off\n\
         api model <name>            override model id on current preset\n\
         api key                     key status (NEMO + GROK slots)\n\
         api key openrouter save     durable NEMO key\n\
         api key xai save            durable GROK key\n\
         api endpoint <url>          Ollama base URL\n\
         \n\
         Options stay open: switch presets anytime; keys persist in keystore."
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            print_api_menu(s);
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "list" | "ls" | "menu" | "presets" | "preset" => {
                print_api_menu(s);
            }
            "key" | "token" | "keys" => {
                return handle_api_key(&args[1..], s);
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
                println!("{}", self.help());
            }
            other => {
                // Named presets first (nemo, hybrid-nemo, grok, phi, …)
                if let Some(preset) = providers::find_preset(other) {
                    return activate_preset(preset, s);
                }
                let kind = ProviderKind::parse(other).ok_or_else(|| {
                    LumenError::InvalidArgs(format!(
                        "unknown preset '{other}' — try: api nemo · hybrid-nemo · grok · hybrid-grok · phi · hybrid · perci · off"
                    ))
                })?;
                // Fallback: bare provider → default preset for that backend
                let fallback = match kind {
                    ProviderKind::OpenRouter => "nemo",
                    ProviderKind::Xai => "grok",
                    ProviderKind::Ollama => "phi",
                    ProviderKind::Perci => "perci",
                    ProviderKind::Off => "off",
                };
                if let Some(preset) = providers::find_preset(fallback) {
                    return activate_preset(preset, s);
                }
                return Ok(CommandOutput::err(1, format!("unknown preset '{other}'")));
            }
        }
        Ok(CommandOutput::ok())
    }
}

fn activate_preset(
    preset: &providers::MindPreset,
    s: &mut ShellSession,
) -> LumenResult<CommandOutput> {
    // Special: api hybrid keeps current full mind
    if preset.id == "hybrid" {
        let full = providers::prefer_full_mind(s.watcher_provider);
        if matches!(
            s.watcher_provider,
            ProviderKind::Perci | ProviderKind::Off
        ) || !matches!(
            s.watcher_provider,
            ProviderKind::Ollama | ProviderKind::OpenRouter | ProviderKind::Xai
        ) {
            s.watcher_provider = full;
            s.watcher_model = providers::default_model(full).into();
            s.config.watcher_provider = full.as_str().into();
            s.config.watcher_model = s.watcher_model.clone();
        }
        s.config.perci_hybrid = true;
        s.watcher_enabled = true;
        s.config.watcher_enabled = true;
        persist_watcher(s);
        print_preset_active(s, "hybrid", true);
        return Ok(CommandOutput::ok());
    }

    let kind = preset.kind;

    if kind == ProviderKind::OpenRouter && !providers::has_openrouter_key() {
        println!(
            "{}",
            LumenTheme::warn_style().paint(providers::preflight_hint(ProviderKind::OpenRouter))
        );
        if crate::tty::stdin_is_tty() {
            prompt_and_store_key(KeySlot::OpenRouter, true)?;
        } else {
            // Still select the NEMO preset so intent is saved; chat preflights until key exists.
            apply_preset_config(preset, s);
            persist_watcher(s);
            print_preset_active(s, preset.id, false);
            return Ok(CommandOutput::err(
                1,
                providers::preflight_hint(ProviderKind::OpenRouter),
            ));
        }
    }
    if kind == ProviderKind::Xai && !providers::has_xai_key() {
        println!(
            "{}",
            LumenTheme::warn_style().paint(providers::preflight_hint(ProviderKind::Xai))
        );
        if crate::tty::stdin_is_tty() {
            prompt_and_store_key(KeySlot::Xai, true)?;
        } else {
            apply_preset_config(preset, s);
            persist_watcher(s);
            print_preset_active(s, preset.id, false);
            return Ok(CommandOutput::err(
                1,
                providers::preflight_hint(ProviderKind::Xai),
            ));
        }
    }
    if kind == ProviderKind::Perci && !crate::perci_bridge::probe_ready() {
        crate::perci_bridge::print_status();
        return Ok(CommandOutput::err(
            1,
            "Perci not ready — cd perci; cargo build --release",
        ));
    }

    apply_preset_config(preset, s);
    persist_watcher(s);
    print_preset_active(s, preset.id, true);
    Ok(CommandOutput::ok())
}

fn apply_preset_config(preset: &providers::MindPreset, s: &mut ShellSession) {
    let kind = preset.kind;
    s.watcher_provider = kind;
    s.config.watcher_provider = kind.as_str().into();
    if kind == ProviderKind::Off {
        s.watcher_enabled = false;
        s.config.watcher_enabled = false;
    } else {
        s.watcher_enabled = true;
        s.config.watcher_enabled = true;
        if !preset.model.is_empty() {
            s.watcher_model = preset.model.into();
            s.config.watcher_model = preset.model.into();
        }
    }
    if let Some(h) = preset.hybrid {
        s.config.perci_hybrid = h;
    }
}

fn print_preset_active(s: &ShellSession, preset_id: &str, ok: bool) {
    let mind = s.mind_name();
    let hybrid = s.config.perci_hybrid
        && s.watcher_provider != ProviderKind::Off
        && s.watcher_provider != ProviderKind::Perci;
    let mark = if ok {
        LumenTheme::success_style().paint("api →")
    } else {
        LumenTheme::warn_style().paint("api →")
    };
    println!(
        "{} preset {} · {} · model {} · voice {} · hybrid {}",
        mark,
        LumenTheme::accent().paint(preset_id),
        LumenTheme::body().paint(s.watcher_provider.label()),
        LumenTheme::muted().paint(s.watcher_model.as_str()),
        LumenTheme::aloe_bold().paint(mind.as_str()),
        if hybrid {
            LumenTheme::aloe_style().paint("on")
        } else {
            LumenTheme::muted().paint("off")
        }
    );
    if s.watcher_provider != ProviderKind::Off {
        println!(
            "  {}",
            LumenTheme::muted().paint(
                "Options open: api nemo · hybrid-nemo · grok · hybrid-grok · phi · hybrid · perci"
            )
        );
        if !providers::provider_ready(s.watcher_provider) {
            println!(
                "  {}",
                LumenTheme::warn_style().paint(providers::preflight_hint(s.watcher_provider))
            );
        }
    }
}

fn handle_api_key(args: &[String], _s: &mut ShellSession) -> LumenResult<CommandOutput> {
    if args.is_empty() {
        print_key_status();
        return Ok(CommandOutput::ok());
    }
    let a0 = args[0].to_lowercase();
    // Legacy: `api key clear` → openrouter session clear + durable optional
    if a0 == "clear" && args.len() == 1 {
        providers::clear_openrouter_session_key();
        providers::clear_xai_session_key();
        let _ = keystore::clear_key(KeySlot::OpenRouter);
        let _ = keystore::clear_key(KeySlot::Xai);
        println!(
            "{}",
            LumenTheme::muted().paint("cleared session + keystore keys (openrouter + xai)")
        );
        return Ok(CommandOutput::ok());
    }
    // Legacy: `api key` with no slot used to prompt openrouter session — support `api key save`
    if matches!(a0.as_str(), "save" | "session") {
        let durable = a0 == "save";
        prompt_and_store_key(KeySlot::OpenRouter, durable)?;
        return Ok(CommandOutput::ok());
    }

    let slot = KeySlot::parse(&a0).ok_or_else(|| {
        LumenError::InvalidArgs(
            "api key <openrouter|xai|grok> save|session|clear  ·  api key  (status)".into(),
        )
    })?;
    let action = args
        .get(1)
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "status".into());
    match action.as_str() {
        "status" | "st" => {
            let (st, detail) = keystore::status_for(slot);
            println!(
                "{} {}  {}",
                LumenTheme::heading().paint(slot.as_str()),
                if st == "ready" {
                    LumenTheme::success_style().paint(st)
                } else {
                    LumenTheme::warn_style().paint(st)
                },
                LumenTheme::muted().paint(detail)
            );
        }
        "save" | "store" | "durable" => {
            prompt_and_store_key(slot, true)?;
        }
        "session" | "temp" | "ram" => {
            prompt_and_store_key(slot, false)?;
        }
        "clear" | "rm" | "delete" => {
            match slot {
                KeySlot::OpenRouter => providers::clear_openrouter_session_key(),
                KeySlot::Xai => providers::clear_xai_session_key(),
            }
            let removed = keystore::clear_key(slot)?;
            println!(
                "{} {} ({})",
                LumenTheme::success_style().paint("cleared"),
                slot.label(),
                if removed {
                    "session + keystore"
                } else {
                    "session (no keystore entry)"
                }
            );
        }
        other => {
            return Ok(CommandOutput::err(
                1,
                format!("unknown key action '{other}' — save|session|clear|status"),
            ));
        }
    }
    Ok(CommandOutput::ok())
}

fn print_key_status() {
    println!(
        "{} {}",
        LumenTheme::heading().paint("API keys"),
        LumenTheme::muted().paint("(never in config/Cortex/git)")
    );
    for slot in [KeySlot::Xai, KeySlot::OpenRouter] {
        let (st, detail) = keystore::status_for(slot);
        println!(
            "  {}  {}  {}",
            LumenTheme::accent().paint(slot.as_str()),
            if st == "ready" {
                LumenTheme::success_style().paint(st)
            } else {
                LumenTheme::warn_style().paint(st)
            },
            LumenTheme::muted().paint(detail)
        );
    }
    println!(
        "  {}",
        LumenTheme::muted().paint(format!("store {}", keystore::store_path_display()))
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("api key xai save  ·  api key openrouter save  ·  api grok")
    );
}

fn prompt_and_store_key(slot: KeySlot, durable: bool) -> LumenResult<()> {
    println!("{}", LumenTheme::heading().paint(slot.label()));
    println!(
        "  {}",
        LumenTheme::muted().paint(if durable {
            "Paste key (hidden). Saved under ~/.lumenshell/secrets — not config, Cortex, history, or git."
        } else {
            "Paste key (hidden). Session only — dies when Lumen exits."
        })
    );
    let key = rpassword::prompt_password(format!("  {} key: ", slot.as_str()))
        .map_err(|e| LumenError::Other(format!("could not read key: {e}")))?;
    let key = key.trim().to_string();
    if key.is_empty() {
        return Err(LumenError::InvalidArgs("API key cannot be empty".into()));
    }
    match slot {
        KeySlot::OpenRouter => providers::set_openrouter_session_key(key.clone()),
        KeySlot::Xai => providers::set_xai_session_key(key.clone()),
    }
    if durable {
        keystore::save_key(slot, &key)?;
        println!(
            "{} {}",
            LumenTheme::success_style().paint("saved durable"),
            LumenTheme::muted().paint(keystore::store_path_display())
        );
    } else {
        println!(
            "{}",
            LumenTheme::success_style().paint("loaded in session memory only")
        );
    }
    Ok(())
}

fn print_api_menu(s: &ShellSession) {
    let mind = s.mind_name();
    let hybrid = s.config.perci_hybrid
        && s.watcher_provider != ProviderKind::Off
        && s.watcher_provider != ProviderKind::Perci;
    let active_id = providers::active_preset_id(
        s.watcher_provider,
        &s.watcher_model,
        hybrid,
    )
    .unwrap_or("—");

    println!("{}", LumenTheme::heading().paint("Mind presets"));
    println!(
        "  {}",
        LumenTheme::muted().paint(
            "Keep options open — switch anytime. Keys stay in keystore; presets only change mind path."
        )
    );
    println!();
    println!(
        "  {}",
        LumenTheme::muted().paint(format!(
            "{:<14} {:<8} {}",
            "PRESET", "VOICE", "PATH"
        ))
    );
    for p in providers::mind_presets() {
        if p.id == "hybrid" {
            continue; // shown in footer; not a fixed voice
        }
        let mark = if p.id == active_id { "▸" } else { " " };
        let ready = match p.kind {
            ProviderKind::Off => true,
            k => providers::provider_ready(k),
        };
        let ready_s = if ready {
            LumenTheme::success_style().paint("ready")
        } else {
            LumenTheme::warn_style().paint("setup")
        };
        let hy = match p.hybrid {
            Some(true) => "hybrid",
            Some(false) => "direct",
            None => "—",
        };
        println!(
            "  {} {:<12} {:<8} {}  {}  {}",
            LumenTheme::accent().paint(mark),
            LumenTheme::body().paint(p.id),
            LumenTheme::aloe_style().paint(p.voice),
            ready_s,
            LumenTheme::muted().paint(hy),
            LumenTheme::muted().paint(p.blurb)
        );
    }
    println!();
    println!(
        "  {} {}  {} {} / {}  hybrid={}",
        LumenTheme::muted().paint("active:"),
        LumenTheme::accent().paint(active_id),
        LumenTheme::muted().paint("voice"),
        LumenTheme::aloe_bold().paint(mind),
        LumenTheme::body().paint(s.watcher_model.as_str()),
        if hybrid { "on" } else { "off" }
    );
    println!(
        "  {}",
        LumenTheme::muted().paint(
            "api nemo · hybrid-nemo · grok · hybrid-grok · phi · hybrid-phi · hybrid · perci · off"
        )
    );
    println!(
        "  {}",
        LumenTheme::muted().paint("api key openrouter save  ·  api key xai save  ·  api key")
    );
}
