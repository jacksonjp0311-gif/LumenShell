//! Context packets — serializable, bounded, provenance-preserving.

use std::path::Path;

use chrono::Utc;

use super::model::{
    BridgeIndex, ContextPacket, PacketSource, MAX_PACKET_BYTES, MAX_PROMPT_RECORDS, PACKET_SCHEMA,
};
use super::paths::{ensure_bridge_dirs, packet_path, packets_dir, write_json};
use super::query::query_index;
use super::receipts;
use super::scan::{load_state, save_state};
use crate::error::{LumenError, LumenResult};

pub fn build_packet(index: &BridgeIndex, query: &str) -> ContextPacket {
    let ranked = query_index(index, query, MAX_PROMPT_RECORDS);
    let sources: Vec<PacketSource> = ranked
        .iter()
        .map(|h| PacketSource {
            path: h.path.clone(),
            fingerprint: h.fingerprint.clone(),
            kind: h.kind,
            score: h.score,
        })
        .collect();
    let extracts: Vec<String> = ranked
        .iter()
        .map(|h| format!("{} :: {}", h.path, truncate(&h.extract, 200)))
        .collect();

    let mut packet = ContextPacket {
        schema: PACKET_SCHEMA.into(),
        packet_id: stable_packet_id(query, &sources),
        query: query.to_string(),
        created_at: Utc::now(),
        sources,
        ranked: ranked.clone(),
        extracts,
        byte_budget: MAX_PACKET_BYTES,
        byte_size: 0,
    };
    enforce_size_budget(&mut packet);
    packet
}

fn stable_packet_id(query: &str, sources: &[PacketSource]) -> String {
    // Deterministic id from query + ordered fingerprints (still unique-ish per content).
    let mut material = query.trim().to_ascii_lowercase();
    material.push('|');
    for s in sources {
        material.push_str(&s.fingerprint);
        material.push(';');
    }
    let fp = super::security::fingerprint(material.as_bytes());
    // uuid-like prefix for filesystem friendliness
    format!("pkt-{}", &fp[..fp.find(':').unwrap_or(16).min(16)])
}

fn enforce_size_budget(packet: &mut ContextPacket) {
    loop {
        let size = serde_json::to_vec(packet)
            .map(|b| b.len())
            .unwrap_or(usize::MAX);
        packet.byte_size = size;
        if size <= MAX_PACKET_BYTES {
            break;
        }
        // Shrink extracts / ranked from the end
        if packet.ranked.len() > 1 {
            packet.ranked.pop();
            packet.sources.pop();
            packet.extracts.pop();
            continue;
        }
        if let Some(last) = packet.extracts.last_mut() {
            if last.len() > 40 {
                *last = truncate(last, last.len() / 2);
                continue;
            }
        }
        if let Some(hit) = packet.ranked.first_mut() {
            hit.extract = truncate(&hit.extract, hit.extract.len() / 2);
            hit.symbols.truncate(hit.symbols.len() / 2);
            hit.headings.truncate(hit.headings.len() / 2);
            continue;
        }
        break;
    }
    packet.byte_size = serde_json::to_vec(packet).map(|b| b.len()).unwrap_or(0);
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    s.chars().take(max_chars).collect::<String>() + "…"
}

pub fn save_packet(repo: &Path, packet: &ContextPacket) -> LumenResult<std::path::PathBuf> {
    ensure_bridge_dirs(repo)?;
    let path = packet_path(repo, &packet.packet_id);
    write_json(&path, packet)?;
    let mut state = load_state(repo).unwrap_or_default();
    state.packet_count = count_packets(repo);
    state.last_query = Some(packet.query.clone());
    save_state(repo, &state)?;
    let _ = receipts::append(
        repo,
        "bridge.context",
        &format!(
            "packet_id={} sources={} bytes={}",
            packet.packet_id,
            packet.sources.len(),
            packet.byte_size
        ),
        Some(&packet.packet_id),
        true,
    );
    Ok(path)
}

pub fn load_packet(repo: &Path, packet_id: &str) -> LumenResult<ContextPacket> {
    let path = packet_path(repo, packet_id);
    if !path.is_file() {
        return Err(LumenError::Other(format!(
            "bridge packet not found: {packet_id}"
        )));
    }
    super::paths::read_json(&path)
}

fn count_packets(repo: &Path) -> usize {
    let dir = packets_dir(repo);
    fs_count_json(&dir)
}

fn fs_count_json(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
                .count()
        })
        .unwrap_or(0)
}

/// Nonfatal load: missing index/state yields empty results rather than hard failure.
pub fn try_load_index(repo: &Path) -> Option<BridgeIndex> {
    super::scan::load_index(repo).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::super::model::{DocumentKind, IndexedDocument, EXTRACTION_VERSION};
    use super::*;
    use chrono::Utc;

    fn sample_index() -> BridgeIndex {
        BridgeIndex {
            schema: "t".into(),
            generated_at: Utc::now(),
            scan_id: "s".into(),
            root: "/r".into(),
            document_count: 2,
            excluded_count: 0,
            documents: vec![
                IndexedDocument {
                    path: "src/a.rs".into(),
                    fingerprint: "aa:1".into(),
                    byte_count: 10,
                    kind: DocumentKind::Rust,
                    headings: vec!["A".into()],
                    symbols: vec!["alpha".into()],
                    config_keys: vec![],
                    keywords: vec!["workspace".into(), "memory".into()],
                    extract: "workspace memory helpers ".repeat(40),
                    extraction_version: EXTRACTION_VERSION.into(),
                    scanned_at: Utc::now(),
                    scan_id: "s".into(),
                },
                IndexedDocument {
                    path: "src/b.rs".into(),
                    fingerprint: "bb:1".into(),
                    byte_count: 10,
                    kind: DocumentKind::Rust,
                    headings: vec![],
                    symbols: vec!["beta".into()],
                    config_keys: vec![],
                    keywords: vec!["other".into()],
                    extract: "unrelated".into(),
                    extraction_version: EXTRACTION_VERSION.into(),
                    scanned_at: Utc::now(),
                    scan_id: "s".into(),
                },
            ],
        }
    }

    #[test]
    fn packet_roundtrip_and_bounds() {
        let index = sample_index();
        let packet = build_packet(&index, "workspace memory");
        assert!(packet.packet_id.starts_with("pkt-"));
        assert_eq!(packet.query, "workspace memory");
        assert!(!packet.sources.is_empty());
        assert!(!packet.sources[0].fingerprint.is_empty());
        assert!(packet.byte_size > 0);
        assert!(packet.byte_size <= MAX_PACKET_BYTES);
        assert!(packet.sources.len() <= MAX_PROMPT_RECORDS);

        let temp = tempfile::tempdir().unwrap();
        let path = save_packet(temp.path(), &packet).unwrap();
        assert!(path.is_file());
        let loaded = load_packet(temp.path(), &packet.packet_id).unwrap();
        assert_eq!(loaded.packet_id, packet.packet_id);
        assert_eq!(loaded.sources.len(), packet.sources.len());
    }

    #[test]
    fn absent_bridge_is_nonfatal() {
        let temp = tempfile::tempdir().unwrap();
        assert!(try_load_index(temp.path()).is_none());
    }
}
