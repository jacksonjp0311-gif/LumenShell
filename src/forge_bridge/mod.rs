//! Cybernetic Information Bridge — governed, local-first workspace intelligence.
//!
//! Scans only `git ls-files`, extracts structure without an LLM, ranks
//! deterministically, builds bounded context packets, and promotes to Cortex
//! only on explicit `forge bridge promote`.

mod doctor;
mod extract;
pub(crate) mod model;
mod packet;
pub(crate) mod paths;
mod promote;
mod query;
mod receipts;
mod scan;
mod security;

pub use model::{
    BridgeIndex, BridgeState, ContextPacket, DoctorReport, RankedHit, MAX_PROMPT_RECORDS,
};
pub use packet::try_load_index;
pub use query::{for_prompt, query_index};

use crate::commands::CommandOutput;
use crate::error::LumenResult;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

use paths::{discover_repository_root, ensure_bridge_dirs};
use scan::{load_index, load_state, save_state, scan_repository};

/// Dispatch `forge bridge …` subcommands.
pub fn run_bridge(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    if args.is_empty() {
        print_help();
        return Ok(CommandOutput::ok());
    }
    match args[0].as_str() {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(CommandOutput::ok())
        }
        "init" => cmd_init(session),
        "scan" => cmd_scan(session),
        "status" => cmd_status(session),
        "doctor" => cmd_doctor(session),
        "query" => {
            let q = args[1..].join(" ");
            if q.trim().is_empty() {
                return Ok(CommandOutput::err(1, "forge bridge query <QUERY>"));
            }
            cmd_query(session, q.trim())
        }
        "context" => {
            let q = args[1..].join(" ");
            if q.trim().is_empty() {
                return Ok(CommandOutput::err(1, "forge bridge context <QUERY>"));
            }
            cmd_context(session, q.trim())
        }
        "promote" => {
            let id = args.get(1).map(String::as_str).unwrap_or("").trim();
            if id.is_empty() {
                return Ok(CommandOutput::err(1, "forge bridge promote <PACKET_ID>"));
            }
            cmd_promote(session, id)
        }
        other => Ok(CommandOutput::err(
            1,
            format!("unknown bridge subcommand: {other} (try: forge bridge help)"),
        )),
    }
}

fn print_help() {
    println!(
        "{}",
        LumenTheme::heading().paint("forge bridge — cybernetic information bridge")
    );
    println!(
        "  init                 create bridge storage under .lumen/forge/bridge/\n\
         scan                 reindex tracked files (git ls-files only)\n\
         status               show bridge state and index summary\n\
         doctor               health checks for bridge storage\n\
         query <QUERY>        deterministic weighted ranking\n\
         context <QUERY>      build a bounded provenance packet\n\
         promote <PACKET_ID>  explicit Cortex promotion (never automatic)\n\
         help                 this text"
    );
}

fn cmd_init(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    ensure_bridge_dirs(&repo)?;
    let mut state = load_state(&repo).unwrap_or_default();
    state.initialized = true;
    if state.schema.is_empty() {
        state.schema = model::STATE_SCHEMA.into();
    }
    save_state(&repo, &state)?;
    let _ = receipts::append(
        &repo,
        "bridge.init",
        &format!("root={}", repo.display()),
        None,
        true,
    );
    println!("Bridge initialized");
    println!("  root    {}", repo.display());
    println!("  store   {}", paths::bridge_root(&repo).display());
    println!("  next    forge bridge scan");
    Ok(CommandOutput::ok())
}

fn cmd_scan(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    ensure_bridge_dirs(&repo)?;
    let index = scan_repository(&repo)?;
    println!("Bridge scan complete");
    println!("  scan_id   {}", index.scan_id);
    println!("  documents {}", index.document_count);
    println!("  excluded  {}", index.excluded_count);
    println!("  index     {}", paths::index_path(&repo).display());
    Ok(CommandOutput::ok())
}

fn cmd_status(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = match discover_repository_root(&session.cwd) {
        Ok(r) => r,
        Err(e) => {
            println!("Bridge status: unavailable ({e})");
            return Ok(CommandOutput::ok()); // nonfatal
        }
    };
    let state = load_state(&repo).unwrap_or_default();
    let index = load_index(&repo).ok().flatten();

    println!("Bridge status");
    println!("  root          {}", repo.display());
    println!("  initialized   {}", state.initialized);
    println!(
        "  last_scan     {}",
        state.last_scan_id.as_deref().unwrap_or("(none)")
    );
    println!(
        "  last_scan_at  {}",
        state
            .last_scan_at
            .map(|t| t.to_rfc3339())
            .unwrap_or_else(|| "(none)".into())
    );
    println!("  documents     {}", state.document_count);
    println!("  excluded      {}", state.excluded_count);
    println!("  packets       {}", state.packet_count);
    println!(
        "  last_query    {}",
        state.last_query.as_deref().unwrap_or("(none)")
    );
    if let Some(idx) = index {
        println!("  index_docs    {}", idx.document_count);
        println!("  schema        {}", idx.schema);
    } else {
        println!("  index         (missing — run forge bridge scan)");
    }
    Ok(CommandOutput::ok())
}

fn cmd_doctor(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let report = doctor::run_doctor(&repo)?;
    println!("Bridge doctor — {}", report.status);
    for check in &report.checks {
        let mark = match check.status.as_str() {
            "pass" => "[OK]",
            "warn" => "[WARN]",
            _ => "[FAIL]",
        };
        println!("  {mark:<6} {:<24} {}", check.name, check.detail);
    }
    if report.status == "unhealthy" {
        return Ok(CommandOutput::err(1, "bridge doctor found failures"));
    }
    Ok(CommandOutput::ok())
}

fn cmd_query(session: &mut ShellSession, q: &str) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let index = match load_index(&repo).ok().flatten() {
        Some(i) => i,
        None => {
            println!("Bridge index missing — run: forge bridge scan");
            return Ok(CommandOutput::ok()); // nonfatal
        }
    };
    let hits = query::query_index(&index, q, MAX_PROMPT_RECORDS);
    let mut state = load_state(&repo).unwrap_or_default();
    state.last_query = Some(q.into());
    let _ = save_state(&repo, &state);

    println!("Bridge query: {q}");
    if hits.is_empty() {
        println!("  (no matches)");
        return Ok(CommandOutput::ok());
    }
    for (i, hit) in hits.iter().enumerate() {
        println!(
            "  {}. [{:.1}] {} ({})",
            i + 1,
            hit.score,
            hit.path,
            hit.kind.as_str()
        );
        println!("     fp   {}", hit.fingerprint);
        if !hit.reasons.is_empty() {
            println!("     why  {}", hit.reasons.join(", "));
        }
        if !hit.extract.is_empty() {
            let one = hit.extract.lines().next().unwrap_or("").trim();
            if !one.is_empty() {
                println!("  ext  {one}");
            }
        }
    }
    Ok(CommandOutput::ok())
}

fn cmd_context(session: &mut ShellSession, q: &str) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let index = match load_index(&repo).ok().flatten() {
        Some(i) => i,
        None => {
            println!("Bridge index missing — run: forge bridge scan");
            return Ok(CommandOutput::ok());
        }
    };
    let pkt = packet::build_packet(&index, q);
    let path = packet::save_packet(&repo, &pkt)?;
    println!("Bridge context packet");
    println!("  packet_id  {}", pkt.packet_id);
    println!("  query      {}", pkt.query);
    println!("  sources    {}", pkt.sources.len());
    println!("  bytes      {}/{}", pkt.byte_size, pkt.byte_budget);
    println!("  path       {}", path.display());
    for (i, src) in pkt.sources.iter().enumerate() {
        println!(
            "  {}. {}  score={:.1}  fp={}",
            i + 1,
            src.path,
            src.score,
            src.fingerprint
        );
    }
    Ok(CommandOutput::ok())
}

fn cmd_promote(session: &mut ShellSession, packet_id: &str) -> LumenResult<CommandOutput> {
    let repo = discover_repository_root(&session.cwd)?;
    let result = promote::promote_packet(&repo, &mut session.cortex, packet_id)?;
    if result.rejected_duplicate {
        println!("Bridge promote rejected (duplicate): {packet_id}");
        return Ok(CommandOutput::err(1, "duplicate promotion rejected"));
    }
    println!("Bridge promote complete");
    println!("  packet_id  {}", result.packet_id);
    println!("  stored     {}", result.stored);
    for m in &result.messages {
        println!("  · {m}");
    }
    Ok(CommandOutput::ok())
}

/// Optional: inject up to six bridge records into a prompt (missing state = empty).
pub fn prompt_context(session: &ShellSession, query: &str) -> String {
    let repo = match discover_repository_root(&session.cwd) {
        Ok(r) => r,
        Err(_) => return String::new(),
    };
    let index = match load_index(&repo).ok().flatten() {
        Some(i) => i,
        None => return String::new(),
    };
    let hits = query::query_index(&index, query, MAX_PROMPT_RECORDS);
    if hits.is_empty() {
        return String::new();
    }
    let mut out = String::from("BRIDGE:\n");
    for hit in for_prompt(&hits) {
        out.push_str(&format!(
            "- {} [{:.1}] fp={} :: {}\n",
            hit.path,
            hit.score,
            hit.fingerprint,
            hit.extract.lines().next().unwrap_or("").trim()
        ));
    }
    out
}
