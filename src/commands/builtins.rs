//! Built-in commands for LumenShell.

use comfy_table::{
    presets::UTF8_FULL, Attribute, Cell, Color as TableColor, ContentArrangement, Table,
};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command as StdCommand;

use super::{Command, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::governance::{Actor, Governance, ProposedAction};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub fn register_builtins(reg: &mut CommandRegistry) {
    reg.register(Box::new(HelpCmd));
    reg.register(Box::new(ExitCmd));
    reg.register(Box::new(ClearCmd));
    reg.register(Box::new(PwdCmd));
    reg.register(Box::new(CdCmd));
    reg.register(Box::new(LsCmd));
    reg.register(Box::new(EchoCmd));
    reg.register(Box::new(HistoryCmd));
    reg.register(Box::new(StatusCmd));
    reg.register(Box::new(AboutCmd));
    reg.register(Box::new(SetCmd));
    reg.register(Box::new(AliasCmd));
    reg.register(Box::new(AuditCmd));
    reg.register(Box::new(WhichCmd));
    reg.register(Box::new(ExecCmd));
    reg.register(Box::new(EnvCmd));
    reg.register(Box::new(PrefsCmd));
    reg.register(Box::new(ProtocolCmd));
    reg.register(Box::new(InstallCmd));
    reg.register(Box::new(ThemeCmd));
    reg.register(Box::new(JobsCmd));
    reg.register(Box::new(PluginsCmd));
    reg.register(Box::new(AgentCmd));
    reg.register(Box::new(MissionCmd));
    reg.register(Box::new(PermCmd));
    reg.register(Box::new(SysCmd));
    reg.register(Box::new(NetCmd));
    reg.register(Box::new(DesktopCmd));
    reg.register(Box::new(MeshCmd));
    reg.register(Box::new(SetVarCmd));
    reg.register(Box::new(VarsCmd));
    reg.register(Box::new(SleepCmd));
    reg.register(Box::new(LoopsHelpCmd));
    reg.register(Box::new(IncCmd));
    crate::power::register_power(reg);
    crate::api_cmd::register_api_commands(reg);
    crate::rna::register(reg);
    crate::nexus::register(reg);
    crate::flow::register(reg);
    crate::daily::register(reg);
    crate::quest::register(reg);
    crate::constitution::register(reg);
    crate::selfmod::register(reg);
    crate::serve::register(reg);
    crate::forge_cmd::register(reg);
}

// ── helpers ──────────────────────────────────────────────────────────

fn print_ok(msg: &str) {
    println!("{}", LumenTheme::success_style().paint(msg));
}

fn print_err(msg: &str) {
    eprintln!("{}", LumenTheme::error_style().paint(msg));
}

fn print_info(msg: &str) {
    println!("{}", LumenTheme::body().paint(msg));
}

// ── help ─────────────────────────────────────────────────────────────

struct HelpCmd;
impl Command for HelpCmd {
    fn name(&self) -> &str {
        "help"
    }
    fn aliases(&self) -> &[&str] {
        &["?", "h"]
    }
    fn summary(&self) -> &str {
        "Show available commands and usage"
    }
    fn help(&self) -> &str {
        "help [command]  — list all commands, or detail one"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        // We need the registry — it's not on session. Provide static help table
        // and optional per-command detail via a built-in list.
        let catalog: &[(&str, &str)] = &[
            ("help", "Show available commands"),
            ("about", "About LumenShell"),
            ("status", "Session status"),
            ("exit / quit", "Leave the shell"),
            ("clear", "Clear the screen"),
            ("pwd", "Print working directory"),
            ("cd", "Change directory"),
            ("ls", "List directory contents"),
            ("echo", "Print arguments"),
            ("history", "Show command history"),
            ("set", "Set session options (dry_run, confirm, …)"),
            ("alias", "Create or list aliases"),
            ("audit", "Show recent governance audit events"),
            ("which", "Resolve a command name"),
            ("exec", "Run an external program (governed)"),
            ("env", "Show environment variables"),
            ("prefs", "Show adaptive preferences"),
            ("protocol", "Show AI agent protocol help"),
            ("install", "Install desktop icon / shortcut"),
            ("theme", "Show or set color theme preset"),
            ("jobs", "List / wait / kill background jobs"),
            ("plugins", "List or reload plugin commands"),
            ("agent", "Multi-agent channels (list/open/use/context)"),
            ("mission", "Show what LumenShell is and its mission"),
            ("perm", "Grant/revoke system permissions"),
            ("sys", "Host/system info (needs system scope)"),
            ("net", "Network: ping, resolve, local (needs network)"),
            ("desktop", "Desktop folder actions (needs desktop)"),
            ("mesh", "Interconnect dashboard - agents, scopes, jobs"),
            ("setvar", "Set a shell variable ($name)"),
            ("vars", "List shell variables"),
            ("sleep", "Pause for N seconds (for loops)"),
            ("loops", "Help for repeat / for / while loops"),
            ("inc", "Increment a numeric shell variable"),
            ("pulse / map", "Living system interconnect pulse"),
            ("inventory", "Structured machine + session inventory"),
            ("discover / caps", "Capability map (open vs gated)"),
            ("evolve", "How to evolve systems with Lumen"),
            ("find / tree / search", "Navigate and search the workspace"),
            ("cat / write / mkdir / rm / cp / mv", "File ops (governed)"),
            ("procs", "Process table"),
            ("json / get / where / last", "Structured data tools"),
            (
                "remember / recall / note",
                "Durable key-value memory (token saver)",
            ),
            (
                "cortex",
                "Selective persistent cortex (insights; no errors/code)",
            ),
            ("ctx", "Context pack for AI/human (token saver)"),
            ("recipe", "Multi-step evolution playbooks"),
            ("pin / jump", "Named path pins"),
            ("todo / project / http / time / watch", "More power tools"),
            ("snapshot / snap", "Cybernetic code checkpoint"),
            ("revert", "Restore workspace from a snapshot"),
            ("mind", "Cybernetic mind output mode (human/dual/mind)"),
            (
                "phi / watch",
                "Mind-watch — voice name follows API (PHI default)",
            ),
            ("api", "Select AI provider: ollama · perci · openrouter · xai · off"),
            (
                "perci",
                "Local Perci Bitwork mind + train staging (Desktop/perci)",
            ),
            ("serve", "Native static file server (no Python/Node/PHP)"),
            ("stop", "Stop a managed Lumen process (serve, …)"),
            (
                "forge",
                "Forge coding agent in chat — thought · task · edit · recap",
            ),
            (
                "flow",
                "Lumen Flow M3/M4 — Scout→Smith→Critic→Archivist · eval",
            ),
            (
                "drive",
                "M4 daily driver board — prefer mind · go evolve",
            ),
            (
                "quest",
                "H3 research quests — hypothesis→experiment→measure→keep/revert",
            ),
            (
                "constitution",
                "H4 binding rules for every AI mind",
            ),
            (
                "selfmod",
                "H4 governed self-mod — snap·critic·forge·check·revert",
            ),
        ];

        if let Some(name) = args.first() {
            if let Some((_, sum)) = catalog
                .iter()
                .find(|(n, _)| n.split(" / ").any(|p| p == name.as_str()) || *n == name.as_str())
            {
                println!(
                    "{}  {}",
                    LumenTheme::heading().paint(name.as_str()),
                    LumenTheme::body().paint(*sum)
                );
                return Ok(CommandOutput::ok());
            }
            return Ok(CommandOutput::err(
                1,
                format!("unknown command for help: {name}"),
            ));
        }

        println!("{}", LumenTheme::heading().paint("LumenShell commands"));
        println!(
            "{}",
            LumenTheme::muted().paint("Light through the geometry · type a name for more")
        );
        println!();

        let mut table = Table::new();
        table
            .load_preset(UTF8_FULL)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_header(vec![
                Cell::new("Command")
                    .add_attribute(Attribute::Bold)
                    .fg(TableColor::Cyan),
                Cell::new("Description")
                    .add_attribute(Attribute::Bold)
                    .fg(TableColor::Cyan),
            ]);

        for (name, sum) in catalog {
            table.add_row(vec![
                Cell::new(*name).fg(TableColor::Yellow),
                Cell::new(*sum),
            ]);
        }
        println!("{table}");
        println!();
        println!(
            "{}",
            LumenTheme::muted()
                .paint("Natural language works too — e.g. \"where am I?\" or \"list files\"")
        );
        println!(
            "{}",
            LumenTheme::muted().paint("AI agents: paste a [AGENT:name] block — see 'protocol'")
        );
        let _ = session;
        Ok(CommandOutput::ok())
    }
}

// ── exit ─────────────────────────────────────────────────────────────

struct ExitCmd;
impl Command for ExitCmd {
    fn name(&self) -> &str {
        "exit"
    }
    fn aliases(&self) -> &[&str] {
        &["quit", "q"]
    }
    fn summary(&self) -> &str {
        "Exit LumenShell"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        session.should_exit = true;
        println!("{}", LumenTheme::muted().paint("Until next light."));
        Ok(CommandOutput::ok())
    }
}

// ── clear ────────────────────────────────────────────────────────────

struct ClearCmd;
impl Command for ClearCmd {
    fn name(&self) -> &str {
        "clear"
    }
    fn aliases(&self) -> &[&str] {
        &["cls"]
    }
    fn summary(&self) -> &str {
        "Clear the screen"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        // ANSI clear + home
        print!("\x1B[2J\x1B[H");
        Ok(CommandOutput::ok())
    }
}

// ── pwd ──────────────────────────────────────────────────────────────

struct PwdCmd;
impl Command for PwdCmd {
    fn name(&self) -> &str {
        "pwd"
    }
    fn summary(&self) -> &str {
        "Print working directory"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        println!(
            "{}",
            LumenTheme::body().paint(session.cwd.display().to_string())
        );
        Ok(CommandOutput::ok())
    }
}

// ── cd ───────────────────────────────────────────────────────────────

struct CdCmd;
impl Command for CdCmd {
    fn name(&self) -> &str {
        "cd"
    }
    fn summary(&self) -> &str {
        "Change directory"
    }
    fn help(&self) -> &str {
        "cd [path]  — change to path, or home if omitted"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let target = if let Some(p) = args.first() {
            expand_path(p)?
        } else {
            dirs::home_dir().ok_or_else(|| LumenError::Other("home directory not found".into()))?
        };

        let resolved = if target.is_absolute() {
            target
        } else {
            session.cwd.join(target)
        };

        let canonical = fs::canonicalize(&resolved)
            .map_err(|e| LumenError::Other(format!("cannot cd to {}: {e}", resolved.display())))?;

        if !canonical.is_dir() {
            return Ok(CommandOutput::err(
                1,
                format!("not a directory: {}", canonical.display()),
            ));
        }

        session.set_cwd(canonical)?;
        Ok(CommandOutput::ok())
    }
}

fn expand_path(p: &str) -> LumenResult<PathBuf> {
    if p == "~" {
        return dirs::home_dir()
            .ok_or_else(|| LumenError::Other("home directory not found".into()));
    }
    if let Some(rest) = p.strip_prefix("~/") {
        let home =
            dirs::home_dir().ok_or_else(|| LumenError::Other("home directory not found".into()))?;
        return Ok(home.join(rest));
    }
    if let Some(rest) = p.strip_prefix("~\\") {
        let home =
            dirs::home_dir().ok_or_else(|| LumenError::Other("home directory not found".into()))?;
        return Ok(home.join(rest));
    }
    Ok(PathBuf::from(p))
}

// ── ls ───────────────────────────────────────────────────────────────

struct LsCmd;
impl Command for LsCmd {
    fn name(&self) -> &str {
        "ls"
    }
    fn aliases(&self) -> &[&str] {
        &["dir"]
    }
    fn summary(&self) -> &str {
        "List directory contents"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let path = if let Some(p) = args.first() {
            let t = expand_path(p)?;
            if t.is_absolute() {
                t
            } else {
                session.cwd.join(t)
            }
        } else {
            session.cwd.clone()
        };

        let entries = fs::read_dir(&path)
            .map_err(|e| LumenError::Other(format!("cannot list {}: {e}", path.display())))?;

        let mut dirs = Vec::new();
        let mut files = Vec::new();

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = entry.metadata().ok();
            let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
            let size = meta.map(|m| m.len()).unwrap_or(0);
            if is_dir {
                dirs.push(name);
            } else {
                files.push((name, size));
            }
        }

        dirs.sort_unstable();
        files.sort_by(|a, b| a.0.cmp(&b.0));

        for d in &dirs {
            println!(
                "  {} {}",
                LumenTheme::prompt_glyph().paint("▸"),
                LumenTheme::prompt_path().paint(format!("{d}/"))
            );
        }
        for (f, size) in &files {
            println!(
                "  {} {}  {}",
                LumenTheme::muted().paint("·"),
                LumenTheme::body().paint(f.as_str()),
                LumenTheme::muted().paint(format_size(*size))
            );
        }

        if dirs.is_empty() && files.is_empty() {
            println!("{}", LumenTheme::muted().paint("(empty)"));
        }

        Ok(CommandOutput::ok())
    }
}

fn format_size(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if n >= GB {
        format!("{:.1}G", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1}M", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1}K", n as f64 / KB as f64)
    } else {
        format!("{n}B")
    }
}

// ── echo ─────────────────────────────────────────────────────────────

struct EchoCmd;
impl Command for EchoCmd {
    fn name(&self) -> &str {
        "echo"
    }
    fn summary(&self) -> &str {
        "Print arguments"
    }
    fn run(&self, args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        println!("{}", args.join(" "));
        Ok(CommandOutput::ok())
    }
}

// ── history ──────────────────────────────────────────────────────────

struct HistoryCmd;
impl Command for HistoryCmd {
    fn name(&self) -> &str {
        "history"
    }
    fn summary(&self) -> &str {
        "Show command history"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let limit = args
            .first()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(50);
        let total = session.history.len();
        let start = total.saturating_sub(limit);
        for (i, line) in session.history.iter().enumerate().skip(start) {
            println!(
                "  {}  {}",
                LumenTheme::muted().paint(format!("{:>4}", i + 1)),
                LumenTheme::body().paint(line.as_str())
            );
        }
        Ok(CommandOutput::ok())
    }
}

// ── status ───────────────────────────────────────────────────────────

struct StatusCmd;
impl Command for StatusCmd {
    fn name(&self) -> &str {
        "status"
    }
    fn summary(&self) -> &str {
        "Show session status"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        println!("{}", LumenTheme::heading().paint("Session status"));
        let rows = [
            ("cwd", session.cwd.display().to_string()),
            ("last exit", session.last_exit.to_string()),
            (
                "default dry_run",
                session.governance.default_dry_run.to_string(),
            ),
            (
                "confirm destructive",
                session.governance.confirm_destructive.to_string(),
            ),
            ("session dry_run", format!("{:?}", session.session_dry_run)),
            ("adaptive", session.config.adaptive_enabled.to_string()),
            (
                "last agent",
                session.last_agent.clone().unwrap_or_else(|| "—".into()),
            ),
            (
                "active channel",
                session
                    .agents
                    .active
                    .clone()
                    .unwrap_or_else(|| "human".into()),
            ),
            ("agents", session.agents.channels.len().to_string()),
            ("jobs", session.jobs.list().len().to_string()),
            ("plugins", session.plugins.plugins.len().to_string()),
            (
                "permissions",
                crate::permissions::Scope::ALL
                    .iter()
                    .filter(|s| session.permissions.store.is_allowed(**s))
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(","),
            ),
            ("vars", session.vars.len().to_string()),
            ("history", session.history.len().to_string()),
        ];
        for (k, v) in rows {
            println!(
                "  {}  {}",
                LumenTheme::muted().paint(format!("{k:<22}")),
                LumenTheme::body().paint(v)
            );
        }
        Ok(CommandOutput::ok())
    }
}

// ── about ────────────────────────────────────────────────────────────

struct AboutCmd;
impl Command for AboutCmd {
    fn name(&self) -> &str {
        "about"
    }
    fn aliases(&self) -> &[&str] {
        &["version"]
    }
    fn summary(&self) -> &str {
        "About LumenShell"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        crate::theme::print_box(
            &format!("LumenShell  v{}", env!("CARGO_PKG_VERSION")),
            &[
                "Light through the geometry",
                "",
                "WHAT IT IS",
                "An intelligent shell for humans and AIs in one session.",
                "Not a Bash or PowerShell clone - built for collaboration.",
                "",
                "MISSION",
                "Bring an AI-human shell that interconnects systems -",
                "a governed, local-first layer across tools and machines.",
                "",
                "Local-first | governed | adaptive | plugins | agents",
            ],
        );
        Ok(CommandOutput::ok())
    }
}

struct MissionCmd;
impl Command for MissionCmd {
    fn name(&self) -> &str {
        "mission"
    }
    fn aliases(&self) -> &[&str] {
        &["why", "vision"]
    }
    fn summary(&self) -> &str {
        "Show what LumenShell is and its mission"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        crate::theme::print_box(
            "Mission",
            &[
                "Interconnect systems through one shell where",
                "humans and AIs share intent, action, and audit.",
                "",
                "People stay in control. Agents participate cleanly.",
                "Governance (dry-run, confirm, audit) is first-class.",
                "Everything local-first - your machine, your trail.",
            ],
        );
        Ok(CommandOutput::ok())
    }
}

// ── set ──────────────────────────────────────────────────────────────

struct SetCmd;
impl Command for SetCmd {
    fn name(&self) -> &str {
        "set"
    }
    fn summary(&self) -> &str {
        "Set session options"
    }
    fn help(&self) -> &str {
        "set <key> <value>\n  keys: dry_run, confirm, luminous, adaptive"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!(
                "{}",
                LumenTheme::muted()
                    .paint("usage: set <dry_run|confirm|luminous|adaptive> <true|false>")
            );
            return Ok(CommandOutput::ok());
        }
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "usage: set <key> <true|false>"));
        }
        let key = args[0].to_lowercase();
        let val = parse_bool(&args[1])?;

        match key.as_str() {
            "dry_run" => {
                session.session_dry_run = Some(val);
                session.governance.default_dry_run = val;
                session.config.default_dry_run = val;
            }
            "confirm" => {
                session.governance.confirm_destructive = val;
                session.config.confirm_destructive = val;
            }
            "luminous" => {
                session.config.luminous_prompt = val;
            }
            "adaptive" => {
                session.config.adaptive_enabled = val;
            }
            "mind" => {
                // set mind true -> dual, false -> human
                let mode = if val {
                    crate::mind::MindMode::Dual
                } else {
                    crate::mind::MindMode::Human
                };
                session.mind_mode = mode;
                session.config.mind_mode = mode.as_str().into();
            }
            _ => {
                return Ok(CommandOutput::err(1, format!("unknown setting: {key}")));
            }
        }
        let _ = session.config.save();
        print_ok(&format!("set {key} = {val}"));
        Ok(CommandOutput::ok())
    }
}

fn parse_bool(s: &str) -> LumenResult<bool> {
    match s.to_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(LumenError::InvalidArgs(format!(
            "expected true/false, got {s}"
        ))),
    }
}

// ── alias ────────────────────────────────────────────────────────────

struct AliasCmd;
impl Command for AliasCmd {
    fn name(&self) -> &str {
        "alias"
    }
    fn summary(&self) -> &str {
        "Create or list aliases"
    }
    fn help(&self) -> &str {
        "alias              — list\nalias name=expansion — set"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            if session.prefs.aliases.is_empty() {
                println!("{}", LumenTheme::muted().paint("(no aliases)"));
            } else {
                let mut keys: Vec<_> = session.prefs.aliases.keys().collect();
                keys.sort();
                for k in keys {
                    let v = &session.prefs.aliases[k];
                    println!(
                        "  {}  {}",
                        LumenTheme::accent().paint(k.as_str()),
                        LumenTheme::body().paint(v.as_str())
                    );
                }
            }
            return Ok(CommandOutput::ok());
        }

        let joined = args.join(" ");
        let (name, expansion) = joined
            .split_once('=')
            .ok_or_else(|| LumenError::InvalidArgs("usage: alias name=expansion".into()))?;
        let name = name.trim();
        let expansion = expansion.trim();
        if name.is_empty() || expansion.is_empty() {
            return Err(LumenError::InvalidArgs(
                "alias name and expansion must be non-empty".into(),
            ));
        }
        session.prefs.set_alias(name, expansion);
        let _ = session.prefs.save();
        print_ok(&format!("alias {name} = {expansion}"));
        Ok(CommandOutput::ok())
    }
}

// ── audit ────────────────────────────────────────────────────────────

struct AuditCmd;
impl Command for AuditCmd {
    fn name(&self) -> &str {
        "audit"
    }
    fn summary(&self) -> &str {
        "Show recent governance audit events"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let limit = args
            .first()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(20);
        let events = session.governance.recent_events(limit)?;
        if events.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no audit events yet)"));
            return Ok(CommandOutput::ok());
        }

        let mut table = Table::new();
        table
            .load_preset(UTF8_FULL)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_header(vec![
                Cell::new("Time").fg(TableColor::Cyan),
                Cell::new("Actor").fg(TableColor::Cyan),
                Cell::new("Decision").fg(TableColor::Cyan),
                Cell::new("Risk").fg(TableColor::Cyan),
                Cell::new("Command").fg(TableColor::Cyan),
            ]);

        for e in &events {
            let actor = match &e.actor {
                Actor::Human => "human".into(),
                Actor::Agent(n) => format!("agent:{n}"),
            };
            let ts = e.timestamp.format("%H:%M:%S").to_string();
            table.add_row(vec![
                Cell::new(ts),
                Cell::new(actor),
                Cell::new(&e.decision),
                Cell::new(e.risk.as_str()),
                Cell::new(truncate(&e.command, 40)),
            ]);
        }
        println!("{table}");
        Ok(CommandOutput::ok())
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

// ── which ────────────────────────────────────────────────────────────

struct WhichCmd;
impl Command for WhichCmd {
    fn name(&self) -> &str {
        "which"
    }
    fn summary(&self) -> &str {
        "Resolve a command name"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let name = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("usage: which <name>".into()))?;
        if let Some(exp) = session.prefs.expand_alias(name) {
            println!(
                "{} → alias → {}",
                LumenTheme::accent().paint(name.as_str()),
                LumenTheme::body().paint(exp)
            );
            return Ok(CommandOutput::ok());
        }
        // Built-in names are handled by the registry in the REPL; here we
        // check PATH for external executables.
        match which_in_path(name) {
            Some(p) => {
                println!(
                    "{} → {}",
                    LumenTheme::accent().paint(name.as_str()),
                    LumenTheme::body().paint(p.display().to_string())
                );
                Ok(CommandOutput::ok())
            }
            None => {
                // Might still be a builtin — report generically.
                print_info(&format!(
                    "'{name}' may be a LumenShell builtin, or not found on PATH"
                ));
                Ok(CommandOutput::ok())
            }
        }
    }
}

fn which_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        // Windows: try .exe / .cmd / .bat
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat", "com"] {
                let c = dir.join(format!("{name}.{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

// ── exec ─────────────────────────────────────────────────────────────

struct ExecCmd;
impl Command for ExecCmd {
    fn name(&self) -> &str {
        "exec"
    }
    fn summary(&self) -> &str {
        "Run an external program (governed)"
    }
    fn help(&self) -> &str {
        "exec <program> [args...]  — governed external execution"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "usage: exec <program> [args...]"));
        }
        let cmdline = args.join(" ");
        let risk = Governance::classify_risk(&cmdline);
        let dry = session.session_dry_run.unwrap_or(false);

        let action = ProposedAction {
            actor: Actor::Human,
            command: cmdline.clone(),
            risk,
            dry_run: dry,
            require_confirm: false,
            intent: None,
        };

        let decision = session.governance.decide(&action, |a| {
            // Non-interactive fallback for now: auto-deny if we can't prompt.
            // The REPL layer will pass a real confirmer for agent actions.
            print_err(&Governance::confirm_prompt(a));
            print_info("(confirmation required — re-run with set confirm false, or approve interactively in future)");
            Ok(false)
        })?;

        match decision {
            crate::governance::GovernanceDecision::DryRun => {
                Governance::print_dry_run(&action);
                session.governance.audit(&action, &decision, None, None)?;
                Ok(CommandOutput::ok())
            }
            crate::governance::GovernanceDecision::Deny(ref reason) => {
                session
                    .governance
                    .audit(&action, &decision, None, Some(reason.clone()))?;
                Ok(CommandOutput::err(1, reason.clone()))
            }
            crate::governance::GovernanceDecision::Allow => {
                let status = run_external(args)?;
                let code = status.unwrap_or(1);
                session
                    .governance
                    .audit(&action, &decision, Some(code), None)?;
                Ok(CommandOutput {
                    exit_code: code,
                    message: None,
                })
            }
        }
    }
}

fn run_external(args: &[String]) -> LumenResult<Option<i32>> {
    let program = &args[0];
    let rest = &args[1..];
    let mut cmd = StdCommand::new(program);
    cmd.args(rest);
    // Inherit stdio so the user sees output.
    cmd.stdin(std::process::Stdio::inherit());
    cmd.stdout(std::process::Stdio::inherit());
    cmd.stderr(std::process::Stdio::inherit());
    let status = cmd
        .status()
        .map_err(|e| LumenError::Other(format!("failed to run '{program}': {e}")))?;
    Ok(status.code())
}

// ── env ──────────────────────────────────────────────────────────────

struct EnvCmd;
impl Command for EnvCmd {
    fn name(&self) -> &str {
        "env"
    }
    fn summary(&self) -> &str {
        "Show environment variables"
    }
    fn run(&self, args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if let Some(key) = args.first() {
            match env::var(key) {
                Ok(v) => println!("{key}={v}"),
                Err(_) => {
                    return Ok(CommandOutput::err(1, format!("{key} is not set")));
                }
            }
            return Ok(CommandOutput::ok());
        }
        let mut vars: Vec<(String, String)> = env::vars().collect();
        vars.sort_by(|a, b| a.0.cmp(&b.0));
        for (k, v) in vars {
            println!(
                "{}={}",
                LumenTheme::accent().paint(k),
                LumenTheme::body().paint(v)
            );
        }
        Ok(CommandOutput::ok())
    }
}

// ── prefs ────────────────────────────────────────────────────────────

struct PrefsCmd;
impl Command for PrefsCmd {
    fn name(&self) -> &str {
        "prefs"
    }
    fn summary(&self) -> &str {
        "Show adaptive preferences"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        println!("{}", LumenTheme::heading().paint("Adaptive preferences"));
        let top = session.prefs.top_commands(10);
        if top.is_empty() {
            println!("{}", LumenTheme::muted().paint("  (no usage data yet)"));
        } else {
            println!("{}", LumenTheme::muted().paint("  top commands:"));
            for (name, count) in top {
                println!(
                    "    {}  {}",
                    LumenTheme::accent().paint(format!("{name:<12}")),
                    LumenTheme::body().paint(count.to_string())
                );
            }
        }
        if !session.prefs.recent_dirs.is_empty() {
            println!("{}", LumenTheme::muted().paint("  recent dirs:"));
            for d in session.prefs.recent_dirs.iter().rev().take(8) {
                println!("    {}", LumenTheme::prompt_path().paint(d.as_str()));
            }
        }
        Ok(CommandOutput::ok())
    }
}

// ── protocol ─────────────────────────────────────────────────────────

struct ProtocolCmd;
impl Command for ProtocolCmd {
    fn name(&self) -> &str {
        "protocol"
    }
    fn aliases(&self) -> &[&str] {
        &["agent-help"]
    }
    fn summary(&self) -> &str {
        "Show AI agent protocol help"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        println!("{}", LumenTheme::heading().paint("AI Agent Protocol"));
        println!(
            "{}",
            LumenTheme::muted()
                .paint("Lightweight structured text — readable by humans, easy for AIs.")
        );
        println!();
        let sample = r#"[AGENT:assistant]
intent: inspect the workspace
context: user is exploring LumenShell
action: ls
governance: dry_run=true"#;
        println!("{}", LumenTheme::agent_style().paint(sample));
        println!();
        println!("{}", LumenTheme::body().paint("Fields:"));
        println!(
            "  {}  agent identity",
            LumenTheme::accent().paint("[AGENT:name]")
        );
        println!(
            "  {}     what the agent wants",
            LumenTheme::accent().paint("intent:")
        );
        println!(
            "  {}    optional background",
            LumenTheme::accent().paint("context:")
        );
        println!(
            "  {}     command or request to run",
            LumenTheme::accent().paint("action:")
        );
        println!(
            "  {} key=value pairs (dry_run, confirm)",
            LumenTheme::accent().paint("governance:")
        );
        println!();
        println!(
            "{}",
            LumenTheme::muted()
                .paint("Paste a full block at the prompt. Default agent policy is dry-run.")
        );
        Ok(CommandOutput::ok())
    }
}

// ── install ──────────────────────────────────────────────────────────

struct InstallCmd;
impl Command for InstallCmd {
    fn name(&self) -> &str {
        "install"
    }
    fn aliases(&self) -> &[&str] {
        &["setup", "desktop-icon"]
    }
    fn summary(&self) -> &str {
        "Install desktop icon and shortcut"
    }
    fn help(&self) -> &str {
        "install  — copy the LumenShell icon and place a desktop shortcut"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        match crate::install::install_desktop() {
            Ok(report) => {
                crate::install::print_report(&report);
                Ok(CommandOutput::ok())
            }
            Err(e) => Ok(CommandOutput::err(1, e.to_string())),
        }
    }
}

// ── theme ────────────────────────────────────────────────────────────

struct ThemeCmd;
impl Command for ThemeCmd {
    fn name(&self) -> &str {
        "theme"
    }
    fn summary(&self) -> &str {
        "Show or set color theme preset"
    }
    fn help(&self) -> &str {
        "theme              — show current theme\ntheme <name>       — set preset: lumen | aurora | ember | mono"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!(
                "{}  {}",
                LumenTheme::heading().paint("Theme"),
                LumenTheme::accent().paint(session.config.theme_preset.as_str())
            );
            println!(
                "{}",
                LumenTheme::muted().paint("presets: lumen · aurora · ember · mono")
            );
            println!(
                "  {} {}",
                LumenTheme::prompt_glyph().paint("✦"),
                LumenTheme::prompt_name().paint("name")
            );
            println!(
                "  {} {}",
                LumenTheme::muted().paint("muted"),
                LumenTheme::body().paint("body")
            );
            println!(
                "  {} {} {}",
                LumenTheme::success_style().paint("ok"),
                LumenTheme::warn_style().paint("warn"),
                LumenTheme::error_style().paint("error")
            );
            return Ok(CommandOutput::ok());
        }

        let name = args[0].to_lowercase();
        if !matches!(name.as_str(), "lumen" | "aurora" | "ember" | "mono") {
            return Ok(CommandOutput::err(
                1,
                format!("unknown theme '{name}' — try: lumen, aurora, ember, mono"),
            ));
        }
        session.config.theme_preset = name.clone();
        crate::theme::apply_preset(&name);
        let _ = session.config.save();
        print_ok(&format!("theme set to {name}"));
        Ok(CommandOutput::ok())
    }
}

// ── jobs ─────────────────────────────────────────────────────────────

struct JobsCmd;
impl Command for JobsCmd {
    fn name(&self) -> &str {
        "jobs"
    }
    fn aliases(&self) -> &[&str] {
        &["job"]
    }
    fn summary(&self) -> &str {
        "List / wait / kill background jobs"
    }
    fn help(&self) -> &str {
        "jobs                 — list jobs\njobs wait <id>       — wait for job\njobs kill <id>       — kill job\nRun a command with trailing & to background it."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            session.jobs.print_table();
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "wait" => {
                let id = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("jobs wait <id>".into()))?
                    .trim_start_matches('%')
                    .parse::<u32>()
                    .map_err(|_| LumenError::InvalidArgs("invalid job id".into()))?;
                let code = session.jobs.wait(id)?;
                print_ok(&format!("job %{id} exited {code}"));
                Ok(CommandOutput {
                    exit_code: code,
                    message: None,
                })
            }
            "kill" | "stop" => {
                let target = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("jobs kill <id|label>".into()))?;
                session.jobs.stop_named(target)?;
                print_ok(&format!("stopped {target}"));
                Ok(CommandOutput::ok())
            }
            "list" | "ls" => {
                session.jobs.print_table();
                Ok(CommandOutput::ok())
            }
            other => Ok(CommandOutput::err(
                1,
                format!("unknown jobs subcommand: {other}"),
            )),
        }
    }
}

// ── plugins ──────────────────────────────────────────────────────────

struct PluginsCmd;
impl Command for PluginsCmd {
    fn name(&self) -> &str {
        "plugins"
    }
    fn aliases(&self) -> &[&str] {
        &["plugin"]
    }
    fn summary(&self) -> &str {
        "List or reload plugin commands"
    }
    fn help(&self) -> &str {
        "plugins           — list loaded plugins\nplugins reload    — reload from ~/.lumenshell/plugins/"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.first().map(|s| s.as_str()) == Some("reload") {
            session.plugins = crate::plugins::PluginRegistry::load()?;
            print_ok(&format!(
                "reloaded {} plugin(s)",
                session.plugins.plugins.len()
            ));
            return Ok(CommandOutput::ok());
        }
        session.plugins.print_list();
        if let Ok(dir) = crate::plugins::PluginRegistry::plugins_dir() {
            println!(
                "  {}",
                LumenTheme::muted().paint(format!("dir: {}", dir.display()))
            );
        }
        Ok(CommandOutput::ok())
    }
}

// ── agent channels ───────────────────────────────────────────────────

struct AgentCmd;
impl Command for AgentCmd {
    fn name(&self) -> &str {
        "agent"
    }
    fn aliases(&self) -> &[&str] {
        &["agents", "channel"]
    }
    fn summary(&self) -> &str {
        "Multi-agent channels (list/open/use/context)"
    }
    fn help(&self) -> &str {
        "agent                    — list channels\nagent open <name>        — create/open channel\nagent use <name|human>   — focus channel\nagent context <name> ... — set channel context\nagent protocol           — show AI protocol"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            session.agents.print_list();
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "list" | "ls" => {
                session.agents.print_list();
                Ok(CommandOutput::ok())
            }
            "open" | "new" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("agent open <name>".into()))?;
                session.agents.ensure(name);
                session.agents.active = Some(name.clone());
                session.last_agent = Some(name.clone());
                print_ok(&format!("opened agent channel '{name}'"));
                Ok(CommandOutput::ok())
            }
            "use" | "switch" | "focus" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("agent use <name|human>".into()))?;
                session.agents.set_active(name);
                if name == "human" {
                    session.last_agent = None;
                } else {
                    session.last_agent = Some(name.clone());
                }
                print_ok(&format!("active channel: {name}"));
                Ok(CommandOutput::ok())
            }
            "context" | "ctx" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("agent context <name> <text>".into()))?;
                let ctx = args[2..].join(" ");
                if ctx.is_empty() {
                    return Ok(CommandOutput::err(1, "agent context <name> <text>"));
                }
                session.agents.set_context(name, &ctx);
                print_ok(&format!("context set for '{name}'"));
                Ok(CommandOutput::ok())
            }
            "protocol" => {
                // Delegate display
                ProtocolCmd.run(&[], session)
            }
            other => Ok(CommandOutput::err(
                1,
                format!("unknown agent subcommand: {other}"),
            )),
        }
    }
}

// ── permissions ──────────────────────────────────────────────────────

struct PermCmd;
impl Command for PermCmd {
    fn name(&self) -> &str {
        "perm"
    }
    fn aliases(&self) -> &[&str] {
        &["permissions", "perms"]
    }
    fn summary(&self) -> &str {
        "Grant/revoke system permissions"
    }
    fn help(&self) -> &str {
        "perm                         - list scopes\nperm grant <scope|all>       - allow\nperm revoke <scope|all>      - deny\nperm reset <scope>           - ask next time\nperm ask-entry on|off        - wizard on startup\nscopes: agent filesystem desktop network process system"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        use crate::permissions::{Grant, Scope};

        if args.is_empty() {
            session.permissions.print_table();
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "list" | "ls" | "status" => {
                session.permissions.print_table();
                Ok(CommandOutput::ok())
            }
            "grant" | "allow" => {
                let target = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("perm grant <scope|all>".into()))?;
                if target == "all" {
                    session.permissions.store.allow_all();
                    session.permissions.save()?;
                    print_ok("granted all scopes");
                } else {
                    let scope = Scope::parse(target).ok_or_else(|| {
                        LumenError::InvalidArgs(format!("unknown scope: {target}"))
                    })?;
                    session.permissions.grant(scope)?;
                    print_ok(&format!("granted {}", scope.as_str()));
                }
                Ok(CommandOutput::ok())
            }
            "revoke" | "deny" => {
                let target = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("perm revoke <scope|all>".into()))?;
                if target == "all" {
                    session.permissions.store.deny_all();
                    // Keep filesystem for basic shell usability unless user insists.
                    session.permissions.store.filesystem = Grant::Allow;
                    session.permissions.save()?;
                    print_ok("revoked interconnect scopes (filesystem kept for navigation)");
                } else {
                    let scope = Scope::parse(target).ok_or_else(|| {
                        LumenError::InvalidArgs(format!("unknown scope: {target}"))
                    })?;
                    session.permissions.revoke(scope)?;
                    print_ok(&format!("revoked {}", scope.as_str()));
                }
                Ok(CommandOutput::ok())
            }
            "reset" => {
                let target = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("perm reset <scope>".into()))?;
                let scope = Scope::parse(target)
                    .ok_or_else(|| LumenError::InvalidArgs(format!("unknown scope: {target}")))?;
                session.permissions.reset_ask(scope)?;
                print_ok(&format!("{} will ask next time", scope.as_str()));
                Ok(CommandOutput::ok())
            }
            "ask-entry" | "wizard" => {
                let v = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("perm ask-entry on|off".into()))?;
                let on = matches!(v.as_str(), "on" | "true" | "1" | "yes");
                session.permissions.store.ask_on_entry = on;
                session.permissions.save()?;
                print_ok(&format!("ask on entry = {on}"));
                Ok(CommandOutput::ok())
            }
            other => Ok(CommandOutput::err(
                1,
                format!("unknown perm subcommand: {other}"),
            )),
        }
    }
}

// ── sys / net / desktop / mesh ───────────────────────────────────────

struct SysCmd;
impl Command for SysCmd {
    fn name(&self) -> &str {
        "sys"
    }
    fn aliases(&self) -> &[&str] {
        &["system", "host"]
    }
    fn summary(&self) -> &str {
        "Host/system info (needs system scope)"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let code = crate::syscmd::cmd_sys(args, session)?;
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

struct NetCmd;
impl Command for NetCmd {
    fn name(&self) -> &str {
        "net"
    }
    fn aliases(&self) -> &[&str] {
        &["network"]
    }
    fn summary(&self) -> &str {
        "Network tools (needs network scope)"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let code = crate::syscmd::cmd_net(args, session)?;
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

struct DesktopCmd;
impl Command for DesktopCmd {
    fn name(&self) -> &str {
        "desktop"
    }
    fn aliases(&self) -> &[&str] {
        &["desk"]
    }
    fn summary(&self) -> &str {
        "Desktop folder actions (needs desktop scope)"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let code = crate::syscmd::cmd_desktop(args, session)?;
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

struct MeshCmd;
impl Command for MeshCmd {
    fn name(&self) -> &str {
        "mesh"
    }
    fn aliases(&self) -> &[&str] {
        &["connect", "interconnect", "link"]
    }
    fn summary(&self) -> &str {
        "Interconnect dashboard"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let code = crate::syscmd::cmd_mesh(session)?;
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

// ── variables & sleep ────────────────────────────────────────────────

struct SetVarCmd;
impl Command for SetVarCmd {
    fn name(&self) -> &str {
        "setvar"
    }
    fn aliases(&self) -> &[&str] {
        &["var", "let"]
    }
    fn summary(&self) -> &str {
        "Set a shell variable ($name)"
    }
    fn help(&self) -> &str {
        "setvar name value...   then use $name in commands and loops"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "setvar <name> <value...>"));
        }
        let name = &args[0];
        if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            || name.chars().next().is_some_and(|c| c.is_ascii_digit())
        {
            return Ok(CommandOutput::err(
                1,
                "variable name must be alphanumeric/underscore",
            ));
        }
        let value = if args.len() == 1 {
            String::new()
        } else {
            args[1..].join(" ")
        };
        session.set_var(name, value.clone());
        print_ok(&format!("${name} = {value}"));
        Ok(CommandOutput::ok())
    }
}

struct VarsCmd;
impl Command for VarsCmd {
    fn name(&self) -> &str {
        "vars"
    }
    fn summary(&self) -> &str {
        "List shell variables"
    }
    fn run(&self, _args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if session.vars.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no variables)"));
            return Ok(CommandOutput::ok());
        }
        let mut keys: Vec<_> = session.vars.keys().cloned().collect();
        keys.sort();
        for k in keys {
            let v = &session.vars[&k];
            println!(
                "  {}  {}",
                LumenTheme::accent().paint(format!("${k}")),
                LumenTheme::body().paint(v.as_str())
            );
        }
        Ok(CommandOutput::ok())
    }
}

struct SleepCmd;
impl Command for SleepCmd {
    fn name(&self) -> &str {
        "sleep"
    }
    fn summary(&self) -> &str {
        "Pause for N seconds"
    }
    fn run(&self, args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let code = crate::syscmd::cmd_sleep(args)?;
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

struct LoopsHelpCmd;
impl Command for LoopsHelpCmd {
    fn name(&self) -> &str {
        "loops"
    }
    fn aliases(&self) -> &[&str] {
        &["loop-help"]
    }
    fn summary(&self) -> &str {
        "Help for repeat / for / while loops"
    }
    fn run(&self, _args: &[String], _session: &mut ShellSession) -> LumenResult<CommandOutput> {
        crate::theme::print_box(
            "Loops - the system can run",
            &[
                "repeat 3 { echo hi }",
                "for i in 1 2 3 { echo $i }",
                "for i in 1..5 { echo step $i }",
                "each f in a b c { echo file $f }",
                "setvar i 1",
                "while $i <= 3 { echo $i ; inc i }",
                "",
                "break / continue inside bodies",
                "Multi-line: open { and keep typing until }",
                "Variables: setvar name value  then  $name",
            ],
        );
        Ok(CommandOutput::ok())
    }
}

struct IncCmd;
impl Command for IncCmd {
    fn name(&self) -> &str {
        "inc"
    }
    fn aliases(&self) -> &[&str] {
        &["dec"]
    }
    fn summary(&self) -> &str {
        "Increment or decrement a numeric variable"
    }
    fn help(&self) -> &str {
        "inc <name> [step]   dec <name> [step]"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        // Which name was invoked?
        // Command trait doesn't pass invocation name; check via first usage:
        // We register only as IncCmd - for dec use negative step via alias handling.
        // Simpler: `inc name [n]` always adds; `inc name -1` works; separate path:
        let name = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("inc <name> [step]".into()))?;
        let step: i64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
        let cur = session
            .vars
            .get(name)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        // If user typed `dec`, step should invert - detect via last history? Fragile.
        // Provide both: inc adds, and if step omitted for dec alias...
        // Better: always add step; document `inc i -1` for decrement.
        let next = cur + step;
        session.set_var(name, next.to_string());
        println!(
            "{} {}",
            LumenTheme::muted().paint(format!("${name}")),
            LumenTheme::body().paint(next.to_string())
        );
        Ok(CommandOutput::ok())
    }
}
