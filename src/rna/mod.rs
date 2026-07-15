//! Governed RNA transcript stream — temporary mission expression.
//!
//! RNA is temporary by default, authority-frozen, workspace-bound, and never
//! auto-promotes into Cortex. Durable source mutation requires Forge.

mod codon;
mod decay;
mod model;
mod ribosome;
mod splice;
mod trace;
pub(crate) mod transcript;
mod translate;

pub use model::{Codon, RnaStatus, RnaTranscript};

use crate::commands::{Command as LumenCommand, CommandOutput, CommandRegistry};
use crate::error::LumenResult;
use crate::forge_bridge::paths::discover_repository_root;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(RnaCmd));
}

struct RnaCmd;

impl LumenCommand for RnaCmd {
    fn name(&self) -> &str {
        "rna"
    }
    fn summary(&self) -> &str {
        "Governed RNA transcript stream (temporary mission expression)"
    }
    fn help(&self) -> &str {
        "rna transcribe <MISSION>  create a temporary mission transcript\n\
         rna show                  show active transcript\n\
         rna splice                splice bridge context into transcript\n\
         rna translate             execute bounded codon sequence\n\
         rna translate cancel      cancel translation\n\
         rna trace                 print real DNA/RNA/PROTEIN stream events\n\
         rna decay                 remove temporary payload; keep receipt\n\
         rna help                  this text\n\
         \n\
         RNA is temporary, expires automatically, cannot mutate Cortex,\n\
         cannot change its own authority, and cannot bypass Forge permissions."
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!("{}", self.help());
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "help" | "-h" | "--help" => {
                println!("{}", self.help());
                Ok(CommandOutput::ok())
            }
            "transcribe" => {
                let mission = args[1..].join(" ");
                if mission.trim().is_empty() {
                    return Ok(CommandOutput::err(1, "rna transcribe <MISSION>"));
                }
                cmd_transcribe(session, mission.trim())
            }
            "show" => cmd_show(session),
            "splice" => cmd_splice(session),
            "translate" => {
                let cancel = args
                    .get(1)
                    .map(|s| s == "cancel" || s == "--cancel")
                    .unwrap_or(false);
                cmd_translate(session, cancel)
            }
            "trace" => cmd_trace(session),
            "decay" => cmd_decay(session),
            other => Ok(CommandOutput::err(
                1,
                format!("unknown rna subcommand: {other}"),
            )),
        }
    }
}

fn cmd_transcribe(session: &mut ShellSession, mission: &str) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let _ = crate::nexus::record_touch(
        session,
        crate::nexus::TouchSurface::Rna,
        mission,
        "rna transcribe",
    );
    let t = transcript::transcribe(&repo, mission)?;
    println!("{}", LumenTheme::heading().paint("RNA transcribed"));
    for ev in &t.stream {
        println!("  {:7} {:12} {}", ev.layer, ev.verb, ev.detail);
    }
    println!("  id       {}", t.transcript_id);
    println!("  expires  {}", t.expires_at.to_rfc3339());
    println!("  ops      {}", t.operations.len());
    Ok(CommandOutput::ok())
}

fn cmd_show(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    trace::show(&repo)?;
    Ok(CommandOutput::ok())
}

fn cmd_splice(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let t = splice::splice(&repo)?;
    if let Some(ev) = t.stream.last() {
        println!("  {:7} {:12} {}", ev.layer, ev.verb, ev.detail);
    }
    println!("  provenance  {} records", t.provenance.len());
    println!("  packets     {}", t.bridge_packet_ids.join(", "));
    Ok(CommandOutput::ok())
}

fn cmd_translate(session: &mut ShellSession, cancel: bool) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let t = translate::translate(&repo, cancel)?;
    println!("RNA translation · {}", t.status.as_str());
    if let Some(sum) = &t.translation_summary {
        println!("  summary  {sum}");
    }
    if t.status == model::RnaStatus::Failed {
        return Ok(CommandOutput::err(1, "RNA translation failed"));
    }
    Ok(CommandOutput::ok())
}

fn cmd_trace(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    trace::trace(&repo)?;
    Ok(CommandOutput::ok())
}

fn cmd_decay(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let receipt = decay::decay(&repo)?;
    println!("RNA decayed · receipt {}", receipt.receipt_id);
    println!(
        "  ops  ok={} failed={} denied={}",
        receipt.ops_succeeded, receipt.ops_failed, receipt.ops_denied
    );
    Ok(CommandOutput::ok())
}
