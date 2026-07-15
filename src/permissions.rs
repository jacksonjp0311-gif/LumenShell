//! System permission gate — ask first, then interconnect.
//!
//! Empty Enter accepts defaults so you never fight the prompt.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::{self, LumenTheme};
use crate::tty;

/// What part of the local system an action may reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Permit an AI agent to plan and invoke otherwise granted capabilities.
    Agent,
    Filesystem,
    Desktop,
    Network,
    Process,
    System,
}

impl Scope {
    pub const ALL: [Scope; 6] = [
        Scope::Agent,
        Scope::Filesystem,
        Scope::Desktop,
        Scope::Network,
        Scope::Process,
        Scope::System,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Agent => "agent",
            Scope::Filesystem => "filesystem",
            Scope::Desktop => "desktop",
            Scope::Network => "network",
            Scope::Process => "process",
            Scope::System => "system",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Scope::Agent => "Agent mode",
            Scope::Filesystem => "Filesystem",
            Scope::Desktop => "Desktop",
            Scope::Network => "Network",
            Scope::Process => "Process",
            Scope::System => "System",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Scope::Agent => "Allow governed AI planning and tool use (other scopes still apply)",
            Scope::Filesystem => "Read and write files and folders on this machine",
            Scope::Desktop => "Access your desktop (paths, shortcuts, open targets)",
            Scope::Network => "Local network and connectivity (ping, LAN, hosts)",
            Scope::Process => "Run external programs and background jobs",
            Scope::System => "Host identity, OS details, and environment",
        }
    }

    pub fn parse(s: &str) -> Option<Scope> {
        match s.to_lowercase().as_str() {
            "agent" | "agents" | "autonomy" | "autonomous" | "act" => Some(Scope::Agent),
            "filesystem" | "fs" | "files" | "disk" => Some(Scope::Filesystem),
            "desktop" | "desk" => Some(Scope::Desktop),
            "network" | "net" | "lan" => Some(Scope::Network),
            "process" | "proc" | "exec" | "run" => Some(Scope::Process),
            "system" | "sys" | "host" => Some(Scope::System),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grant {
    Allow,
    Deny,
    Ask,
}

impl Grant {
    pub fn as_str(self) -> &'static str {
        match self {
            Grant::Allow => "allow",
            Grant::Deny => "deny",
            Grant::Ask => "ask",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionStore {
    /// Separate authority gate for autonomous/model-directed tool use.
    #[serde(default = "default_ask")]
    pub agent: Grant,
    pub filesystem: Grant,
    pub desktop: Grant,
    pub network: Grant,
    pub process: Grant,
    pub system: Grant,
    #[serde(default = "default_true")]
    pub ask_on_entry: bool,
    #[serde(default)]
    pub entry_completed: bool,
}

fn default_true() -> bool {
    true
}

fn default_ask() -> Grant {
    Grant::Ask
}

impl Default for PermissionStore {
    fn default() -> Self {
        Self {
            agent: Grant::Ask,
            filesystem: Grant::Allow,
            desktop: Grant::Ask,
            network: Grant::Ask,
            process: Grant::Ask,
            system: Grant::Ask,
            ask_on_entry: true,
            entry_completed: false,
        }
    }
}

impl PermissionStore {
    pub fn path() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("permissions.json"))
    }

    pub fn load() -> LumenResult<Self> {
        Config::ensure_dirs()?;
        let path = Self::path()?;
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            let store: PermissionStore = serde_json::from_str(&raw)
                .map_err(|e| LumenError::Other(format!("permissions parse: {e}")))?;
            Ok(store)
        } else {
            let store = PermissionStore::default();
            store.save()?;
            Ok(store)
        }
    }

    pub fn save(&self) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let path = Self::path()?;
        let raw = serde_json::to_string_pretty(self)
            .map_err(|e| LumenError::Other(format!("permissions serialize: {e}")))?;
        fs::write(path, raw)?;
        Ok(())
    }

    pub fn get(&self, scope: Scope) -> Grant {
        match scope {
            Scope::Agent => self.agent,
            Scope::Filesystem => self.filesystem,
            Scope::Desktop => self.desktop,
            Scope::Network => self.network,
            Scope::Process => self.process,
            Scope::System => self.system,
        }
    }

    pub fn set(&mut self, scope: Scope, grant: Grant) {
        match scope {
            Scope::Agent => self.agent = grant,
            Scope::Filesystem => self.filesystem = grant,
            Scope::Desktop => self.desktop = grant,
            Scope::Network => self.network = grant,
            Scope::Process => self.process = grant,
            Scope::System => self.system = grant,
        }
    }

    pub fn is_allowed(&self, scope: Scope) -> bool {
        self.get(scope) == Grant::Allow
    }

    pub fn allow_all(&mut self) {
        for s in Scope::ALL {
            self.set(s, Grant::Allow);
        }
    }

    pub fn deny_all(&mut self) {
        for s in Scope::ALL {
            self.set(s, Grant::Deny);
        }
    }
}

#[derive(Debug, Clone)]
pub struct Permissions {
    pub store: PermissionStore,
    pub interactive: bool,
}

impl Permissions {
    pub fn load() -> LumenResult<Self> {
        Ok(Self {
            store: PermissionStore::load()?,
            interactive: false,
        })
    }

    pub fn save(&self) -> LumenResult<()> {
        self.store.save()
    }

    pub fn require(&mut self, scope: Scope) -> LumenResult<()> {
        match self.store.get(scope) {
            Grant::Allow => Ok(()),
            Grant::Deny => Err(LumenError::Governance(format!(
                "permission denied: {} - run 'perm grant {}' to allow",
                scope.as_str(),
                scope.as_str()
            ))),
            Grant::Ask => {
                if !self.interactive || !tty::stdin_is_tty() {
                    return Err(LumenError::Governance(format!(
                        "permission '{}' not granted - run: perm grant {}",
                        scope.as_str(),
                        scope.as_str()
                    )));
                }
                // Enter = yes (default allow when asked just-in-time)
                let ok = prompt_yes_no(
                    &format!("Allow {}?\n  {}", scope.label(), scope.describe()),
                    true,
                )?;
                if ok {
                    self.store.set(scope, Grant::Allow);
                    let _ = self.save();
                    println!(
                        "  {}",
                        LumenTheme::success_style().paint(format!("granted: {}", scope.as_str()))
                    );
                    Ok(())
                } else {
                    self.store.set(scope, Grant::Deny);
                    let _ = self.save();
                    Err(LumenError::Governance(format!(
                        "permission denied: {}",
                        scope.as_str()
                    )))
                }
            }
        }
    }

    pub fn check(&self, scope: Scope) -> Grant {
        self.store.get(scope)
    }

    pub fn grant(&mut self, scope: Scope) -> LumenResult<()> {
        self.store.set(scope, Grant::Allow);
        self.save()
    }

    pub fn revoke(&mut self, scope: Scope) -> LumenResult<()> {
        self.store.set(scope, Grant::Deny);
        self.save()
    }

    pub fn reset_ask(&mut self, scope: Scope) -> LumenResult<()> {
        self.store.set(scope, Grant::Ask);
        self.save()
    }

    pub fn print_table(&self) {
        theme::print_box(
            "System permissions",
            &[
                "Ask first. Grant only what you need to interconnect.",
                "Press Enter at prompts to accept the default.",
            ],
        );
        for scope in Scope::ALL {
            let g = self.store.get(scope);
            let style = match g {
                Grant::Allow => LumenTheme::success_style(),
                Grant::Deny => LumenTheme::error_style(),
                Grant::Ask => LumenTheme::warn_style(),
            };
            println!(
                "  {}  {}  {}",
                LumenTheme::accent().paint(format!("{:<12}", scope.label())),
                style.paint(format!("{:<6}", g.as_str())),
                LumenTheme::muted().paint(scope.describe())
            );
        }
        println!(
            "  {} {}",
            LumenTheme::muted().paint("ask on entry:"),
            LumenTheme::body().paint(self.store.ask_on_entry.to_string())
        );
        println!(
            "  {}",
            LumenTheme::muted()
                .paint("perm grant <scope> | perm revoke <scope> | perm ask-entry on|off")
        );
    }
}

/// Interactive entry wizard. **Enter alone = allow all + don't ask next time.**
pub fn run_entry_permission_wizard(perms: &mut Permissions) -> LumenResult<()> {
    // Never hang on pipes / non-TTY.
    if !tty::stdin_is_tty() {
        if !perms.store.entry_completed {
            // Safe defaults for automation: keep filesystem, leave rest as stored.
            perms.store.entry_completed = true;
            let _ = perms.save();
        }
        print_grant_summary(perms);
        return Ok(());
    }

    // Already done and user said stop asking → just summary.
    if perms.store.entry_completed && !perms.store.ask_on_entry {
        print_grant_summary(perms);
        return Ok(());
    }

    // Already completed once and all scopes decided → Enter-friendly skip.
    if perms.store.entry_completed && Scope::ALL.iter().all(|s| perms.store.get(*s) != Grant::Ask) {
        print_grant_summary(perms);
        println!(
            "  {}",
            LumenTheme::muted().paint("Tip: perm ask-entry on  to show this wizard again")
        );
        return Ok(());
    }

    println!();
    theme::print_box(
        "Permission gate",
        &[
            "LumenShell interconnects desktop, network, and tools.",
            "Press Enter to allow all and continue (recommended).",
            "Or type: A=all  C=choose  S=skip  K=keep",
        ],
    );
    println!();
    for scope in Scope::ALL {
        let current = perms.store.get(scope);
        println!(
            "  {}  {}  {}",
            LumenTheme::accent().paint(format!("{:<12}", scope.label())),
            match current {
                Grant::Allow => LumenTheme::success_style().paint("allow"),
                Grant::Deny => LumenTheme::error_style().paint("deny "),
                Grant::Ask => LumenTheme::warn_style().paint("ask  "),
            },
            LumenTheme::muted().paint(scope.describe())
        );
    }
    println!();
    print!(
        "  {}",
        LumenTheme::accent().paint("[Enter]=allow all and go  ·  A/C/S/K: ")
    );
    let _ = io::stdout().flush();

    let mut buf = String::new();
    if io::stdin().read_line(&mut buf).is_err() {
        // Broken stdin — do not hang forever
        perms.store.allow_all();
        perms.store.ask_on_entry = false;
        perms.store.entry_completed = true;
        let _ = perms.save();
        print_grant_summary(perms);
        return Ok(());
    }
    let choice = buf.trim().to_lowercase();

    match choice.as_str() {
        // Empty Enter = full allow (what users want)
        "" | "a" | "all" | "y" | "yes" => {
            perms.store.allow_all();
            println!(
                "  {}",
                LumenTheme::success_style().paint("All scopes granted. Welcome in.")
            );
        }
        "c" | "custom" | "choose" => {
            for scope in Scope::ALL {
                let ok = prompt_yes_no(
                    &format!("Allow {}? ({})", scope.label(), scope.describe()),
                    true, // Enter = allow
                )?;
                perms
                    .store
                    .set(scope, if ok { Grant::Allow } else { Grant::Deny });
            }
        }
        "s" | "skip" | "n" | "no" => {
            for scope in Scope::ALL {
                if perms.store.get(scope) == Grant::Ask {
                    perms.store.set(scope, Grant::Deny);
                }
            }
            println!(
                "  {}",
                LumenTheme::warn_style().paint("Undecided scopes denied. Use: perm grant <scope>")
            );
        }
        "k" | "keep" => {
            println!("  {}", LumenTheme::muted().paint("Keeping current grants."));
        }
        other => {
            // Unknown keystrokes: still don't block — allow all
            println!(
                "  {}",
                LumenTheme::muted().paint(format!(
                    "Got '{other}' — granting all so you can keep moving."
                ))
            );
            perms.store.allow_all();
        }
    }

    // Default: do NOT re-ask every launch (Enter = no)
    let again = prompt_yes_no("Show this gate every time you open LumenShell?", false)?;
    perms.store.ask_on_entry = again;
    perms.store.entry_completed = true;
    perms.save()?;

    print_grant_summary(perms);
    Ok(())
}

fn print_grant_summary(perms: &Permissions) {
    let allowed: Vec<&str> = Scope::ALL
        .iter()
        .filter(|s| perms.store.is_allowed(**s))
        .map(|s| s.as_str())
        .collect();
    if allowed.is_empty() {
        println!(
            "  {}  {}",
            LumenTheme::accent().paint("ACCESS"),
            LumenTheme::muted().paint("core only · run perm to connect capabilities")
        );
    } else {
        let agent = match perms.check(Scope::Agent) {
            Grant::Allow => LumenTheme::success_style().paint("agent:on"),
            Grant::Deny => LumenTheme::error_style().paint("agent:off"),
            Grant::Ask => LumenTheme::warn_style().paint("agent:ask"),
        };
        let capabilities = allowed
            .into_iter()
            .filter(|scope| *scope != "agent")
            .collect::<Vec<_>>()
            .join(" · ");
        println!(
            "  {}  {}  {}  {}",
            LumenTheme::accent().paint("ACCESS"),
            agent,
            LumenTheme::muted().paint("│"),
            LumenTheme::success_style().paint(capabilities)
        );
    }
}

/// Read a yes/no. Empty input returns `default_yes`. Never panics.
fn prompt_yes_no(question: &str, default_yes: bool) -> LumenResult<bool> {
    if !tty::stdin_is_tty() {
        return Ok(default_yes);
    }
    let hint = if default_yes { "Y/n" } else { "y/N" };
    print!(
        "  {} [{}] ",
        LumenTheme::body().paint(question),
        LumenTheme::muted().paint(hint)
    );
    let _ = io::stdout().flush();
    let mut buf = String::new();
    if io::stdin().read_line(&mut buf).is_err() {
        return Ok(default_yes);
    }
    let ans = buf.trim().to_lowercase();
    if ans.is_empty() {
        return Ok(default_yes);
    }
    Ok(matches!(ans.as_str(), "y" | "yes" | "a" | "allow" | "1"))
}

/// Map a command name to required scopes (empty = always allowed).
pub fn scopes_for_command(name: &str) -> Vec<Scope> {
    match name {
        "help" | "about" | "mission" | "exit" | "quit" | "q" | "clear" | "cls" | "history"
        | "set" | "alias" | "theme" | "protocol" | "agent-help" | "perm" | "permissions"
        | "perms" | "status" | "prefs" | "echo" | "pwd" => {
            vec![]
        }
        "cd" | "ls" | "dir" | "which" => vec![Scope::Filesystem],
        "exec" | "jobs" | "job" | "serve" | "stop" | "forge" | "rna" | "align" | "nexus"
        | "aware" | "flow" | "conductor" | "lflow" | "drive" | "daily" | "morning" | "board"
        | "quest" | "research" | "lab" | "horizon" | "constitution" | "charter" | "law"
        | "selfmod" | "self-mod" | "h4" => vec![Scope::Process],
        "env" => vec![Scope::System],
        "install" | "setup" | "desktop-icon" => vec![Scope::Desktop],
        "audit" => vec![],
        "plugins" | "plugin" => vec![Scope::Filesystem],
        "agent" | "agents" | "channel" => vec![],
        "sys" | "system" | "host" => vec![Scope::System],
        "net" | "network" | "ping" | "scan" => vec![Scope::Network],
        "desktop" | "desk" => vec![Scope::Desktop],
        "mesh" | "connect" | "interconnect" | "link" => vec![],
        "repeat" | "for" | "while" | "each" | "loop" | "break" | "continue" => {
            vec![]
        }
        "setvar" | "var" | "let" | "vars" | "sleep" | "inc" | "dec" | "loops" | "loop-help" => {
            vec![]
        }
        "pulse" | "map" | "discover" | "caps" | "capabilities" | "evolve" | "inventory" | "inv"
        | "remember" | "recall" | "forget" | "note" | "ctx" | "context" | "recipe" | "recipes"
        | "playbook" | "pin" | "jump" | "z" | "go" | "todo" | "project" | "proj" | "last"
        | "table" | "get" | "where" | "filter" | "count" | "wc" | "json" | "time" | "mind"
        | "phi" | "watcher" | "api" | "provider" | "cortex" | "hippo" | "hippocampus"
        | "providers" | "models" | "caps-tools" | "perci" | "bitwork" => vec![],
        "find" | "tree" | "search" | "grep" | "rg" | "cat" | "read" | "type" | "write"
        | "mkdir" | "rm" | "del" | "cp" | "copy" | "mv" | "move" | "touch" | "stat" | "head"
        | "snapshot" | "snap" | "checkpoint" | "revert" | "rollback" | "restore" => {
            vec![Scope::Filesystem]
        }
        "procs" | "ps" => vec![Scope::Process],
        "http" | "curl" | "fetch" => vec![Scope::Network],
        _ => vec![Scope::Process],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_permission_files_migrate_agent_to_ask() {
        let json = r#"{
            "filesystem":"allow", "desktop":"deny", "network":"deny",
            "process":"allow", "system":"ask", "ask_on_entry":false,
            "entry_completed":true
        }"#;
        let store: PermissionStore = serde_json::from_str(json).unwrap();
        assert_eq!(store.agent, Grant::Ask);
        assert_eq!(store.filesystem, Grant::Allow);
    }

    #[test]
    fn agent_scope_has_explicit_aliases() {
        assert_eq!(Scope::parse("autonomy"), Some(Scope::Agent));
        assert_eq!(Scope::Agent.as_str(), "agent");
    }
}
