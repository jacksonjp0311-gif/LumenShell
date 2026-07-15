//! Translate RNA — run codon sequence via the ribosome.

use std::path::Path;

use super::model::{OpOutcome, RnaStatus, RnaTranscript};
use super::ribosome::Ribosome;
use super::transcript::{load_active, save_active};
use crate::error::{LumenError, LumenResult};

pub fn translate(repo: &Path, cancel: bool) -> LumenResult<RnaTranscript> {
    let mut t = load_active(repo)?.ok_or_else(|| {
        LumenError::Other("no active RNA transcript — run: rna transcribe".into())
    })?;

    if cancel {
        t.cancelled = true;
        t.status = RnaStatus::Cancelled;
        t.push_event("RNA", "translate", "translation cancelled");
        save_active(repo, &t)?;
        return Ok(t);
    }

    if t.cancelled {
        return Err(LumenError::Other("RNA transcript was cancelled".into()));
    }
    if t.is_expired(chrono::Utc::now()) {
        t.status = RnaStatus::Expired;
        save_active(repo, &t)?;
        return Err(LumenError::Other("RNA transcript expired".into()));
    }

    // Authority immutability: force frozen + no cortex write
    t.authority.frozen = true;
    t.authority.allow_cortex_write = false;

    t.status = RnaStatus::Translating;
    t.push_event("RNA", "translate", "beginning codon translation");
    save_active(repo, &t)?;

    let max = t.authority.max_operations;
    let ops: Vec<_> = t.operations.iter().take(max).cloned().collect();
    let mut rib = Ribosome {
        repo,
        cancelled: false,
    };

    for codon in ops {
        if t.cancelled {
            break;
        }
        t.push_event("RNA", "codon", codon.label());
        // Print real stream line for the user
        println!("  RNA  codon          {}", codon.label());
        let record = rib.execute_one(&t, &codon);
        match record.outcome {
            OpOutcome::Succeeded => {
                if matches!(
                    codon,
                    super::model::Codon::Check
                        | super::model::Codon::Test
                        | super::model::Codon::Build
                        | super::model::Codon::Format
                ) {
                    println!("  RNA  translate      {}", record.detail);
                    t.push_event("RNA", "translate", record.detail.clone());
                }
            }
            OpOutcome::Denied => {
                println!("  RNA  codon          DENIED {}", record.detail);
                t.push_event("RNA", "codon", format!("DENIED {}", record.detail));
            }
            OpOutcome::Failed => {
                println!("  RNA  codon          FAILED {}", record.detail);
                t.push_event("RNA", "codon", format!("FAILED {}", record.detail));
            }
            OpOutcome::Cancelled => {
                t.status = RnaStatus::Cancelled;
                t.push_event("RNA", "translate", "cancelled mid-sequence");
                t.op_results.push(record);
                save_active(repo, &t)?;
                return Ok(t);
            }
            OpOutcome::Skipped => {}
        }
        let stop = matches!(record.codon, super::model::Codon::Stop { .. })
            && record.outcome == OpOutcome::Succeeded;
        t.op_results.push(record);
        if stop {
            break;
        }
    }

    let succeeded = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Succeeded)
        .count();
    let failed = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Failed)
        .count();
    let denied = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Denied)
        .count();

    if failed > 0 {
        t.status = RnaStatus::Failed;
        t.translation_summary = Some(format!(
            "failed: {succeeded} ok, {failed} failed, {denied} denied"
        ));
    } else {
        t.status = RnaStatus::Completed;
        t.translation_summary = Some(format!("completed: {succeeded} ok, {denied} denied"));
        t.push_event(
            "PROTEIN",
            "expressed",
            t.translation_summary.clone().unwrap_or_default(),
        );
        println!(
            "  PROTEIN expressed   {}",
            t.translation_summary.as_deref().unwrap_or("")
        );
    }

    save_active(repo, &t)?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::super::transcript::transcribe;
    use super::*;

    #[test]
    fn translation_cancellation() {
        let temp = tempfile::tempdir().unwrap();
        transcribe(temp.path(), "cancel me").unwrap();
        let t = translate(temp.path(), true).unwrap();
        assert_eq!(t.status, RnaStatus::Cancelled);
        assert!(t.cancelled);
    }

    #[test]
    fn no_automatic_cortex_promotion_flag() {
        let temp = tempfile::tempdir().unwrap();
        let t = transcribe(temp.path(), "observe only").unwrap();
        assert!(!t.authority.allow_cortex_write);
        // translate light: only observe/plan may run without cargo project
        // still must not enable cortex write
        let mut t = t;
        t.operations = vec![
            super::super::model::Codon::Observe {
                target: "workspace".into(),
            },
            super::super::model::Codon::Stop {
                reason: "done".into(),
            },
        ];
        super::super::transcript::save_active(temp.path(), &t).unwrap();
        let done = translate(temp.path(), false).unwrap();
        assert!(!done.authority.allow_cortex_write);
        assert!(matches!(
            done.status,
            RnaStatus::Completed | RnaStatus::Failed
        ));
    }
}
