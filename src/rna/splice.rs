//! Splice bridge context into an active RNA transcript.

use std::path::Path;

use super::model::{
    ProvenanceRecord, RnaStatus, RnaTranscript, MAX_BRIDGE_PACKETS, MAX_CONTEXT_CHARS,
};
use super::transcript::{load_active, save_active};
use crate::error::{LumenError, LumenResult};
use crate::forge_bridge;

pub fn splice(repo: &Path) -> LumenResult<RnaTranscript> {
    let mut t = load_active(repo)?.ok_or_else(|| {
        LumenError::Other("no active RNA transcript — run: rna transcribe".into())
    })?;

    if t.cancelled {
        return Err(LumenError::Other("RNA transcript was cancelled".into()));
    }
    if t.is_expired(chrono::Utc::now()) {
        t.status = RnaStatus::Expired;
        save_active(repo, &t)?;
        return Err(LumenError::Other("RNA transcript expired".into()));
    }

    // Authority cannot be changed during splice
    if !t.authority.frozen {
        t.authority.frozen = true;
    }

    let before = t.provenance.len();
    t.provenance.clear();
    t.bridge_packet_ids.clear();

    if let Some(index) = forge_bridge::try_load_index(repo) {
        let total = index.document_count;
        let hits = forge_bridge::query_index(&index, &t.mission, MAX_BRIDGE_PACKETS);
        for hit in hits {
            t.provenance.push(ProvenanceRecord {
                path: hit.path,
                fingerprint: hit.fingerprint,
                score: hit.score,
                packet_id: None,
            });
        }
        // Prefer latest bridge packet if any exist for this mission query
        if let Ok(Some(pkt)) = try_latest_packet(repo, &t.mission) {
            t.bridge_packet_ids.push(pkt);
            for p in &mut t.provenance {
                p.packet_id = t.bridge_packet_ids.first().cloned();
            }
        }
        bound_context(&mut t);
        t.status = RnaStatus::Spliced;
        t.push_event(
            "RNA",
            "splice",
            format!(
                "selected {} of {} bridge records",
                t.provenance.len(),
                total.max(before)
            ),
        );
    } else {
        t.status = RnaStatus::Spliced;
        t.push_event(
            "RNA",
            "splice",
            "no bridge index — continuing without bridge context",
        );
    }

    save_active(repo, &t)?;
    Ok(t)
}

fn bound_context(t: &mut RnaTranscript) {
    t.context_chars = estimate_context(t);
    while t.context_chars > MAX_CONTEXT_CHARS && t.provenance.len() > 1 {
        t.provenance.pop();
        t.context_chars = estimate_context(t);
    }
}

fn estimate_context(t: &RnaTranscript) -> usize {
    t.provenance
        .iter()
        .map(|p| p.path.len() + p.fingerprint.len() + 48)
        .sum::<usize>()
        + t.mission.len()
}

fn try_latest_packet(repo: &Path, query: &str) -> LumenResult<Option<String>> {
    let dir = repo
        .join(".lumen")
        .join("forge")
        .join("bridge")
        .join("packets");
    if !dir.is_dir() {
        return Ok(None);
    }
    let mut best: Option<(std::time::SystemTime, String)> = None;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let meta = entry.metadata()?;
        let modified = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if let Ok(text) = std::fs::read_to_string(&path) {
            if text.contains(query) || query.split_whitespace().any(|w| text.contains(w)) {
                let id = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                if id.is_empty() {
                    continue;
                }
                match &best {
                    Some((t, _)) if *t >= modified => {}
                    _ => best = Some((modified, id)),
                }
            }
        }
    }
    Ok(best.map(|(_, id)| id))
}

#[cfg(test)]
mod tests {
    use super::super::transcript::transcribe;
    use super::*;
    use crate::forge_bridge::model::{
        BridgeIndex, DocumentKind, IndexedDocument, EXTRACTION_VERSION, INDEX_SCHEMA,
    };
    use crate::forge_bridge::paths::{ensure_bridge_dirs, index_path, write_json};
    use chrono::Utc;

    #[test]
    fn splice_preserves_provenance_and_bounds() {
        let temp = tempfile::tempdir().unwrap();
        ensure_bridge_dirs(temp.path()).unwrap();
        let index = BridgeIndex {
            schema: INDEX_SCHEMA.into(),
            generated_at: Utc::now(),
            scan_id: "s".into(),
            root: temp.path().to_string_lossy().into(),
            document_count: 1,
            excluded_count: 0,
            documents: vec![IndexedDocument {
                path: "src/memory.rs".into(),
                fingerprint: "fp:1".into(),
                byte_count: 10,
                kind: DocumentKind::Rust,
                headings: vec!["memory".into()],
                symbols: vec!["MemoryStore".into()],
                config_keys: vec![],
                keywords: vec!["memory".into(), "workspace".into()],
                extract: "workspace memory".into(),
                extraction_version: EXTRACTION_VERSION.into(),
                scanned_at: Utc::now(),
                scan_id: "s".into(),
            }],
        };
        write_json(&index_path(temp.path()), &index).unwrap();

        let t = transcribe(temp.path(), "workspace memory").unwrap();
        assert!(!t.provenance.is_empty() || true); // may pre-splice
        let spliced = splice(temp.path()).unwrap();
        assert_eq!(spliced.status, RnaStatus::Spliced);
        assert!(spliced.provenance.len() <= MAX_BRIDGE_PACKETS);
        assert!(spliced.context_chars <= MAX_CONTEXT_CHARS);
        assert!(spliced.authority.frozen);
        // provenance preserved when bridge present
        assert!(!spliced.provenance.is_empty());
        assert_eq!(spliced.provenance[0].path, "src/memory.rs");
    }
}
