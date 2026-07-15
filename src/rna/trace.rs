//! Trace — print real RNA stream events (no fabricated biology).

use std::path::Path;

use super::transcript::load_active;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;

pub fn trace(repo: &Path) -> LumenResult<()> {
    let t = load_active(repo)?.ok_or_else(|| {
        LumenError::Other("no active RNA transcript — run: rna transcribe".into())
    })?;

    println!(
        "{}",
        LumenTheme::heading().paint(format!("RNA trace · {}", t.transcript_id))
    );
    println!("  mission   {}", t.mission);
    println!("  status    {}", t.status.as_str());
    println!("  expires   {}", t.expires_at.to_rfc3339());
    println!(
        "  ops       {} planned / {} recorded",
        t.operations.len(),
        t.op_results.len()
    );
    println!();

    if t.stream.is_empty() {
        println!("  (no stream events yet)");
        return Ok(());
    }

    for ev in &t.stream {
        println!("  {:7} {:12} {}", ev.layer, ev.verb, ev.detail);
    }
    Ok(())
}

pub fn show(repo: &Path) -> LumenResult<()> {
    let t = load_active(repo)?.ok_or_else(|| {
        LumenError::Other("no active RNA transcript — run: rna transcribe".into())
    })?;

    println!(
        "{}",
        LumenTheme::heading().paint(format!("RNA transcript · {}", t.transcript_id))
    );
    println!("  mission      {}", t.mission);
    println!("  workspace    {}", t.workspace);
    println!("  repo_fp      {}", t.repo_fingerprint);
    println!("  status       {}", t.status.as_str());
    println!("  created      {}", t.created_at.to_rfc3339());
    println!("  expires      {}", t.expires_at.to_rfc3339());
    println!("  cancelled    {}", t.cancelled);
    println!(
        "  authority    frozen={} observe={} verify={} mutate={} cortex_write={}",
        t.authority.frozen,
        t.authority.allow_observe,
        t.authority.allow_verify,
        t.authority.allow_mutate,
        t.authority.allow_cortex_write
    );
    println!("  tools        {}", t.allowed_tool_classes.join(", "));
    println!("  provenance   {} records", t.provenance.len());
    for (i, p) in t.provenance.iter().enumerate() {
        println!(
            "    {}. {}  score={:.1}  fp={}",
            i + 1,
            p.path,
            p.score,
            p.fingerprint
        );
    }
    println!("  operations   {}", t.operations.len());
    for (i, op) in t.operations.iter().enumerate() {
        println!("    {}. {}", i + 1, op.label());
    }
    if !t.op_results.is_empty() {
        println!("  results");
        for r in &t.op_results {
            println!("    [{:?}] {} — {}", r.outcome, r.codon.label(), r.detail);
        }
    }
    if let Some(sum) = &t.translation_summary {
        println!("  summary      {sum}");
    }
    if let Some(rr) = &t.receipt_ref {
        println!("  receipt      {rr}");
    }
    Ok(())
}
