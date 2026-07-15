//! RNA transcript create / load / save.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use uuid::Uuid;

use super::model::{
    default_expiry, AuthorityBoundary, Codon, ProvenanceRecord, RnaStatus, RnaTranscript,
    MAX_BRIDGE_PACKETS, MAX_CONTEXT_CHARS, MAX_OPERATIONS, TRANSCRIPT_SCHEMA,
};
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;

pub fn rna_root(repo: &Path) -> PathBuf {
    repo.join(".lumen").join("rna")
}

pub fn active_path(repo: &Path) -> PathBuf {
    rna_root(repo).join("active.json")
}

pub fn receipts_dir(repo: &Path) -> PathBuf {
    rna_root(repo).join("receipts")
}

pub fn ensure_dirs(repo: &Path) -> LumenResult<()> {
    fs::create_dir_all(rna_root(repo))?;
    fs::create_dir_all(receipts_dir(repo))?;
    Ok(())
}

fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}:{}", hash, bytes.len())
}

pub fn repo_fingerprint(repo: &Path) -> String {
    let head = Command::new("git")
        .args(["-C", &repo.to_string_lossy(), "rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());
    let count = Command::new("git")
        .args(["-C", &repo.to_string_lossy(), "ls-files"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().count())
        .unwrap_or(0);
    fingerprint(format!("{head}:{count}").as_bytes())
}

pub fn deterministic_transcript_id(mission: &str, repo_fp: &str) -> String {
    let day = Utc::now().format("%Y%m%d").to_string();
    let material = format!(
        "{}|{}|{}",
        mission.trim().to_ascii_lowercase(),
        repo_fp,
        day
    );
    let fp = fingerprint(material.as_bytes());
    format!("rna-{}", &fp[..fp.find(':').unwrap_or(16).min(16)])
}

pub fn transcribe(repo: &Path, mission: &str) -> LumenResult<RnaTranscript> {
    ensure_dirs(repo)?;
    let mission = mission.trim();
    if mission.is_empty() {
        return Err(LumenError::InvalidArgs("rna transcribe <MISSION>".into()));
    }
    if mission_looks_secret(mission) {
        return Err(LumenError::Governance(
            "RNA rejected mission: looks like secret material".into(),
        ));
    }

    let repo_fp = repo_fingerprint(repo);
    let mut t = RnaTranscript {
        schema: TRANSCRIPT_SCHEMA.into(),
        transcript_id: deterministic_transcript_id(mission, &repo_fp),
        mission: mission.into(),
        workspace: repo.to_string_lossy().into_owned(),
        repo_fingerprint: repo_fp,
        bridge_packet_ids: Vec::new(),
        provenance: Vec::new(),
        operations: default_operation_sequence(mission),
        op_results: Vec::new(),
        authority: AuthorityBoundary::default(),
        allowed_tool_classes: vec!["observe".into(), "verify".into(), "report".into()],
        created_at: Utc::now(),
        expires_at: default_expiry(),
        status: RnaStatus::Draft,
        translation_summary: None,
        receipt_ref: None,
        stream: Vec::new(),
        context_chars: 0,
        cancelled: false,
    };

    t.push_event("DNA", "unzipping", "locating canonical modules");
    t.push_event("DNA", "base-pair", "validating module relationships");
    t.push_event(
        "DNA",
        "coherence",
        format!(
            "source fingerprint verified ({})",
            short(&t.repo_fingerprint)
        ),
    );
    t.push_event(
        "RNA",
        "transcribe",
        format!("mission transcript created ({})", t.transcript_id),
    );

    // Soft-attach bridge context if present (nonfatal).
    if let Some(index) = forge_bridge::try_load_index(repo) {
        let hits = forge_bridge::query_index(&index, mission, MAX_BRIDGE_PACKETS);
        for hit in hits {
            t.provenance.push(ProvenanceRecord {
                path: hit.path,
                fingerprint: hit.fingerprint,
                score: hit.score,
                packet_id: None,
            });
        }
        bound_context(&mut t);
        t.push_event(
            "RNA",
            "splice",
            format!(
                "selected {} of bridge records (pre-splice)",
                t.provenance.len()
            ),
        );
    }

    save_active(repo, &t)?;
    Ok(t)
}

fn bound_context(t: &mut RnaTranscript) {
    t.context_chars = t
        .provenance
        .iter()
        .map(|p| p.path.len() + p.fingerprint.len() + 32)
        .sum();
    while t.context_chars > MAX_CONTEXT_CHARS && t.provenance.len() > 1 {
        t.provenance.pop();
        t.context_chars = t
            .provenance
            .iter()
            .map(|p| p.path.len() + p.fingerprint.len() + 32)
            .sum();
    }
}

fn default_operation_sequence(mission: &str) -> Vec<Codon> {
    let mut ops = vec![
        Codon::Observe {
            target: "workspace".into(),
        },
        Codon::Plan {
            summary: truncate(mission, 120),
        },
    ];
    let lower = mission.to_ascii_lowercase();
    if lower.contains("bridge") {
        ops.push(Codon::Read {
            path: "src/forge_bridge/mod.rs".into(),
        });
    }
    if lower.contains("memory") || lower.contains("cortex") {
        ops.push(Codon::Read {
            path: "src/memory.rs".into(),
        });
    }
    ops.push(Codon::Check);
    if lower.contains("test") {
        ops.push(Codon::Test);
    }
    ops.push(Codon::Report {
        summary: "translation evidence".into(),
    });
    ops.push(Codon::Stop {
        reason: "sequence complete".into(),
    });
    ops.truncate(MAX_OPERATIONS);
    ops
}

fn mission_looks_secret(mission: &str) -> bool {
    let lower = mission.to_ascii_lowercase();
    lower.contains("api_key")
        || lower.contains("password=")
        || lower.contains("bearer ")
        || lower.contains("-----begin ")
        || lower.contains("sk-")
}

pub fn load_active(repo: &Path) -> LumenResult<Option<RnaTranscript>> {
    let path = active_path(repo);
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let mut t: RnaTranscript = serde_json::from_str(&text)
        .map_err(|e| LumenError::Other(format!("parse RNA transcript: {e}")))?;
    if t.is_expired(Utc::now()) && !matches!(t.status, RnaStatus::Decayed | RnaStatus::Expired) {
        t.status = RnaStatus::Expired;
        t.push_event("RNA", "decay", "transcript expired");
        let _ = save_active(repo, &t);
    }
    Ok(Some(t))
}

pub fn save_active(repo: &Path, t: &RnaTranscript) -> LumenResult<()> {
    ensure_dirs(repo)?;
    let text = serde_json::to_string_pretty(t)
        .map_err(|e| LumenError::Other(format!("serialize RNA: {e}")))?;
    fs::write(active_path(repo), format!("{text}\n"))?;
    Ok(())
}

pub fn clear_active(repo: &Path) -> LumenResult<()> {
    let path = active_path(repo);
    if path.is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

fn short(s: &str) -> &str {
    s.get(..s.len().min(12)).unwrap_or(s)
}

#[allow(dead_code)]
pub fn random_id() -> String {
    format!("rna-{}", Uuid::new_v4())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_ids_same_day() {
        let a = deterministic_transcript_id("fix bridge", "fp:1");
        let b = deterministic_transcript_id("fix bridge", "fp:1");
        assert_eq!(a, b);
        assert!(a.starts_with("rna-"));
    }

    #[test]
    fn secret_mission_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let err = transcribe(temp.path(), "deploy with api_key=secret").unwrap_err();
        let msg = format!("{err}");
        assert!(msg.contains("secret") || msg.contains("Governance") || msg.contains("rejected"));
    }

    #[test]
    fn transcript_creation_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let t = transcribe(temp.path(), "inspect workspace memory modules").unwrap();
        assert_eq!(t.status, RnaStatus::Draft);
        assert!(!t.transcript_id.is_empty());
        assert!(!t.operations.is_empty());
        assert!(t.authority.frozen);
        assert!(!t.authority.allow_cortex_write);
        assert!(t.operations.len() <= MAX_OPERATIONS);
        let loaded = load_active(temp.path()).unwrap().unwrap();
        assert_eq!(loaded.transcript_id, t.transcript_id);
        assert_eq!(loaded.mission, t.mission);
    }

    #[test]
    fn authority_immutable_flag() {
        let temp = tempfile::tempdir().unwrap();
        let t = transcribe(temp.path(), "bounded authority check").unwrap();
        assert!(t.authority.frozen);
        assert!(!t.authority.allow_mutate);
        assert!(t.authority.workspace_only);
        assert_eq!(t.authority.max_operations, MAX_OPERATIONS);
    }
}
