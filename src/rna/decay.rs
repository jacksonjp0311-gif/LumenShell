//! Decay — remove temporary RNA payloads; keep a bounded safe receipt.

use std::fs;
use std::path::Path;

use chrono::Utc;
use uuid::Uuid;

use super::model::{OpOutcome, RnaReceipt, RnaStatus, RnaTranscript, RECEIPT_SCHEMA};
use super::transcript::{clear_active, load_active, receipts_dir, save_active};
use crate::error::{LumenError, LumenResult};

pub fn decay(repo: &Path) -> LumenResult<RnaReceipt> {
    let mut t = load_active(repo)?
        .ok_or_else(|| LumenError::Other("no active RNA transcript to decay".into()))?;

    let receipt = build_receipt(&t);
    write_receipt(repo, &receipt)?;

    t.status = RnaStatus::Decayed;
    t.receipt_ref = Some(receipt.receipt_id.clone());
    t.push_event(
        "RNA",
        "decay",
        format!("temporary context removed · receipt {}", receipt.receipt_id),
    );
    // Strip heavy temporary payload before final wipe
    t.provenance.clear();
    t.operations.clear();
    t.op_results.clear();
    t.stream.clear();
    t.context_chars = 0;
    save_active(repo, &t)?;
    clear_active(repo)?;

    println!("  RNA  decay          temporary context removed");
    println!("  receipt             {}", receipt.receipt_id);

    Ok(receipt)
}

pub fn build_receipt(t: &RnaTranscript) -> RnaReceipt {
    let ops_succeeded = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Succeeded)
        .count();
    let ops_failed = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Failed)
        .count();
    let ops_denied = t
        .op_results
        .iter()
        .filter(|r| r.outcome == OpOutcome::Denied)
        .count();

    let stream_digest: Vec<String> = t
        .stream
        .iter()
        .rev()
        .take(12)
        .map(|e| format!("{} {} {}", e.layer, e.verb, truncate(&e.detail, 80)))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();

    RnaReceipt {
        schema: RECEIPT_SCHEMA.into(),
        receipt_id: format!("rr-{}", Uuid::new_v4()),
        transcript_id: t.transcript_id.clone(),
        mission: truncate(&t.mission, 200),
        status: if matches!(t.status, RnaStatus::Decayed) {
            RnaStatus::Decayed
        } else {
            t.status
        },
        created_at: Utc::now(),
        expired_at: t.expires_at,
        ops_succeeded,
        ops_failed,
        ops_denied,
        bridge_packet_ids: t.bridge_packet_ids.clone(),
        repo_fingerprint: t.repo_fingerprint.clone(),
        summary: t
            .translation_summary
            .clone()
            .unwrap_or_else(|| format!("status={}", t.status.as_str())),
        stream_digest,
    }
}

fn write_receipt(repo: &Path, receipt: &RnaReceipt) -> LumenResult<()> {
    let dir = receipts_dir(repo);
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}.json", receipt.receipt_id));
    let text = serde_json::to_string_pretty(receipt)
        .map_err(|e| LumenError::Other(format!("serialize RNA receipt: {e}")))?;
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::super::transcript::{active_path, transcribe};
    use super::*;

    #[test]
    fn decay_removes_active_keeps_receipt() {
        let temp = tempfile::tempdir().unwrap();
        let t = transcribe(temp.path(), "decay mission").unwrap();
        assert!(active_path(temp.path()).is_file());
        let receipt = decay(temp.path()).unwrap();
        assert!(!active_path(temp.path()).is_file());
        assert_eq!(receipt.transcript_id, t.transcript_id);
        let receipt_path = receipts_dir(temp.path()).join(format!("{}.json", receipt.receipt_id));
        assert!(receipt_path.is_file());
        // receipt is bounded / safe
        assert!(receipt.mission.len() <= 200);
        assert!(!receipt.summary.contains("api_key"));
    }

    #[test]
    fn expiry_marked_on_old_transcript() {
        let temp = tempfile::tempdir().unwrap();
        let mut t = transcribe(temp.path(), "expire me").unwrap();
        t.expires_at = Utc::now() - chrono::Duration::minutes(1);
        super::super::transcript::save_active(temp.path(), &t).unwrap();
        let loaded = super::super::transcript::load_active(temp.path())
            .unwrap()
            .unwrap();
        assert_eq!(loaded.status, RnaStatus::Expired);
    }
}
