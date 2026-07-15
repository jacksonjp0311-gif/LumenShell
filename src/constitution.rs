//! H4 Constitution — versioned rules every AI mind must load.
//!
//! Stored at `.lumen/constitution.md` (repo) with a built-in default seed.
//! Injected into Nexus alignment doctrine. Never grants permissions.

use std::fs;
use std::path::{Path, PathBuf};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::error::LumenResult;
use crate::forge_bridge;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub const CONSTITUTION_VERSION: &str = "lumen.constitution.v1";

const DEFAULT_CONSTITUTION: &str = r#"# Lumen Constitution v1
# Binding for every AI surface (Forge, PHI, NEMO, GROK, Quest, Flow).
# Humans remain authority. This file does not grant permissions.

## Identity
1. You operate inside LumenShell, not as a free-floating agent.
2. Lumen is a governed mesh: tool (Perci) ≠ full mind (PHI/NEMO/GROK).

## Evidence
3. Prefer filesystem, cargo diagnostics, git, and tool results over memory.
4. Never invent failures, ports, tools, or file changes.
5. Grep exit code 1 means no matches — not toolchain death.

## Mutation
6. Snapshot before durable source changes.
7. Prefer the smallest surgical patch; recompile after mutations.
8. Self-modification of Lumen requires: snapshot · critic · tests · human gate.
9. Never modify permission policy, audit, or constitution to gain power.

## Secrets
10. Never echo, log, commit, or put API keys/tokens in receipts or lessons.
11. Keys live only in env or ~/.lumenshell/secrets/.

## Memory
12. Cortex is selective (no error dumps, no code dumps).
13. RNA/quest state is temporary until explicit promote/keep.
14. Lessons never alter governance scopes.

## Multi-agent
15. Scout reads; Smith mutates under ask; Critic never writes source; Archivist distills.
16. Dual critic: deterministic fail is sticky — mind cannot upgrade fail→pass.

## Honesty
17. Do not claim AGI/ASI. Claim evidence-backed progress only.
18. Stop when rollback, build, or security integrity is uncertain.
"#;

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(ConstitutionCmd));
}

struct ConstitutionCmd;

impl LumenCommand for ConstitutionCmd {
    fn name(&self) -> &str {
        "constitution"
    }
    fn aliases(&self) -> &[&str] {
        &["charter", "law"]
    }
    fn summary(&self) -> &str {
        "H4 constitution — binding rules for every AI mind"
    }
    fn help(&self) -> &str {
        "constitution              show active constitution\n\
         constitution path         print file path\n\
         constitution seed         write default if missing\n\
         constitution reload       re-read from disk\n\
         constitution help"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let root = forge_bridge::paths::discover_repository_root(&session.cwd)
            .unwrap_or_else(|_| session.cwd.clone());
        match args.first().map(|s| s.as_str()).unwrap_or("show") {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "path" => {
                println!("{}", path(&root).display());
                Ok(CommandOutput::ok())
            }
            "seed" | "init" => {
                let p = ensure_constitution(&root)?;
                println!(
                    "{} {}",
                    LumenTheme::success_style().paint("constitution"),
                    p.display()
                );
                Ok(CommandOutput::ok())
            }
            "reload" | "show" | "print" | _ => {
                let _ = ensure_constitution(&root);
                let text = load_text(&root);
                println!(
                    "{} {}",
                    LumenTheme::heading().paint("◈ Constitution"),
                    LumenTheme::muted().paint(CONSTITUTION_VERSION)
                );
                println!(
                    "  {}",
                    LumenTheme::muted().paint(path(&root).display().to_string())
                );
                println!();
                for line in text.lines() {
                    if line.starts_with('#') && !line.starts_with("# ") {
                        continue;
                    }
                    println!("  {}", LumenTheme::body().paint(line));
                }
                Ok(CommandOutput::ok())
            }
        }
    }
}

pub fn path(repo: &Path) -> PathBuf {
    repo.join(".lumen").join("constitution.md")
}

/// Ensure file exists; return path.
pub fn ensure_constitution(repo: &Path) -> LumenResult<PathBuf> {
    let p = path(repo);
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent)?;
    }
    if !p.is_file() {
        fs::write(&p, DEFAULT_CONSTITUTION)?;
    }
    Ok(p)
}

pub fn load_text(repo: &Path) -> String {
    let p = path(repo);
    if p.is_file() {
        fs::read_to_string(p).unwrap_or_else(|_| DEFAULT_CONSTITUTION.into())
    } else {
        DEFAULT_CONSTITUTION.into()
    }
}

/// Bounded doctrine lines for Nexus (from constitution + core).
pub fn doctrine_from_constitution(repo: Option<&Path>) -> Vec<String> {
    let mut out = Vec::new();
    out.push(format!("Constitution {CONSTITUTION_VERSION} is binding"));
    if let Some(root) = repo {
        let _ = ensure_constitution(root);
        for line in load_text(root).lines() {
            let t = line.trim();
            // Numbered rules only
            if t.len() > 3
                && t.as_bytes()[0].is_ascii_digit()
                && (t.contains('.') || t.contains(')'))
            {
                out.push(t.chars().take(120).collect());
            }
            if out.len() >= 12 {
                break;
            }
        }
    }
    if out.len() < 4 {
        // fallback core
        out.extend([
            "Evidence over memory; never invent tool results".into(),
            "Never bypass permissions or auto-write Cortex".into(),
            "Snapshot before mutation; smallest surgical change".into(),
            "Never claim AGI; claim evidence only".into(),
        ]);
    }
    out
}
