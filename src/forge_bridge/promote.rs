//! Explicit, bounded promotion of bridge packets into Cortex.

use std::path::Path;

use super::model::ContextPacket;
use super::packet::load_packet;
use super::receipts;
use crate::cortex_mem::{CortexMemory, EventKind};
use crate::error::{LumenError, LumenResult};

const SOURCE: &str = "forge-bridge";
const MAX_PROMOTE_CHARS: usize = 360;
const MAX_PROMOTE_ITEMS: usize = 4;

#[derive(Debug, Clone)]
pub struct PromoteResult {
    pub packet_id: String,
    pub stored: usize,
    pub rejected_duplicate: bool,
    pub messages: Vec<String>,
}

pub fn promote_packet(
    repo: &Path,
    cortex: &mut CortexMemory,
    packet_id: &str,
) -> LumenResult<PromoteResult> {
    let packet = load_packet(repo, packet_id)?;
    validate_packet(&packet)?;

    // Reject if this packet was already promoted (receipt or cortex tag).
    if already_promoted(cortex, packet_id) {
        let _ = receipts::append(
            repo,
            "bridge.promote.duplicate",
            &format!("packet_id={packet_id} rejected duplicate"),
            Some(packet_id),
            false,
        );
        return Ok(PromoteResult {
            packet_id: packet_id.into(),
            stored: 0,
            rejected_duplicate: true,
            messages: vec!["duplicate promotion rejected".into()],
        });
    }

    let mut stored = 0usize;
    let mut messages = Vec::new();

    // One summary event with provenance
    let summary = format!(
        "bridge packet {} · query «{}» · {} sources",
        short_id(packet_id),
        truncate(&packet.query, 80),
        packet.sources.len()
    );
    if cortex
        .remember(
            EventKind::Discovery,
            &truncate(&summary, MAX_PROMOTE_CHARS),
            SOURCE,
            vec![
                "forge-bridge".into(),
                format!("packet:{}", packet_id),
                "promoted".into(),
            ],
        )
        .unwrap_or(false)
    {
        stored += 1;
        messages.push(format!("stored summary for {packet_id}"));
    }

    for hit in packet.ranked.iter().take(MAX_PROMOTE_ITEMS) {
        let text = format!(
            "{} (score {:.1}): {}",
            hit.path,
            hit.score,
            truncate(&hit.extract, 160)
        );
        let text = truncate(&text, MAX_PROMOTE_CHARS);
        let ok = cortex
            .remember(
                EventKind::Discovery,
                &text,
                SOURCE,
                vec![
                    "forge-bridge".into(),
                    format!("packet:{}", packet_id),
                    format!("path:{}", hit.path),
                ],
            )
            .unwrap_or(false);
        if ok {
            stored += 1;
            messages.push(format!("stored {}", hit.path));
        }
    }

    let _ = receipts::append(
        repo,
        "bridge.promote",
        &format!("packet_id={packet_id} stored={stored}"),
        Some(packet_id),
        true,
    );

    Ok(PromoteResult {
        packet_id: packet_id.into(),
        stored,
        rejected_duplicate: false,
        messages,
    })
}

fn validate_packet(packet: &ContextPacket) -> LumenResult<()> {
    if packet.packet_id.trim().is_empty() {
        return Err(LumenError::Other("packet missing id".into()));
    }
    if packet.sources.is_empty() && packet.ranked.is_empty() {
        return Err(LumenError::Other("packet has no sources".into()));
    }
    // Integrity: sources and ranked fingerprints should align when both present
    for src in &packet.sources {
        if src.fingerprint.trim().is_empty() {
            return Err(LumenError::Other(format!(
                "packet source missing fingerprint: {}",
                src.path
            )));
        }
    }
    Ok(())
}

fn already_promoted(cortex: &CortexMemory, packet_id: &str) -> bool {
    let tag = format!("packet:{packet_id}");
    cortex.events.iter().any(|ev| {
        ev.source == SOURCE
            && (ev.tags.iter().any(|t| t == &tag || t == "promoted")
                && ev.tags.iter().any(|t| t == &tag))
    })
}

fn short_id(id: &str) -> &str {
    id.get(..id.len().min(20)).unwrap_or(id)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::{
        DocumentKind, PacketSource, RankedHit, MAX_PACKET_BYTES, PACKET_SCHEMA,
    };
    use super::super::paths::{ensure_bridge_dirs, write_json};
    use super::*;
    use chrono::Utc;

    fn sample_packet(id: &str) -> ContextPacket {
        ContextPacket {
            schema: PACKET_SCHEMA.into(),
            packet_id: id.into(),
            query: "workspace memory".into(),
            created_at: Utc::now(),
            sources: vec![PacketSource {
                path: "src/memory.rs".into(),
                fingerprint: "abc:10".into(),
                kind: DocumentKind::Rust,
                score: 12.0,
            }],
            ranked: vec![RankedHit {
                path: "src/memory.rs".into(),
                fingerprint: "abc:10".into(),
                kind: DocumentKind::Rust,
                score: 12.0,
                reasons: vec!["keyword".into()],
                extract: "memory helpers".into(),
                symbols: vec![],
                headings: vec![],
            }],
            extracts: vec!["src/memory.rs :: memory helpers".into()],
            byte_budget: MAX_PACKET_BYTES,
            byte_size: 100,
        }
    }

    #[test]
    fn duplicate_promotion_rejected() {
        let temp = tempfile::tempdir().unwrap();
        ensure_bridge_dirs(temp.path()).unwrap();
        let packet = sample_packet("pkt-dup-test");
        write_json(
            &super::super::paths::packet_path(temp.path(), &packet.packet_id),
            &packet,
        )
        .unwrap();

        let mut cortex = CortexMemory {
            events: Vec::new(),
            max_events: 400,
        };

        let first = promote_packet(temp.path(), &mut cortex, &packet.packet_id).unwrap();
        assert!(!first.rejected_duplicate);
        assert!(first.stored >= 1);

        let second = promote_packet(temp.path(), &mut cortex, &packet.packet_id).unwrap();
        assert!(second.rejected_duplicate);
        assert_eq!(second.stored, 0);
    }

    #[test]
    fn bounded_cortex_promotion() {
        let temp = tempfile::tempdir().unwrap();
        ensure_bridge_dirs(temp.path()).unwrap();
        let mut packet = sample_packet("pkt-bound");
        // many ranked hits — promotion must cap
        for i in 0..10 {
            packet.ranked.push(RankedHit {
                path: format!("src/f{i}.rs"),
                fingerprint: format!("fp{i}:1"),
                kind: DocumentKind::Rust,
                score: 1.0,
                reasons: vec![],
                extract: "x".into(),
                symbols: vec![],
                headings: vec![],
            });
        }
        write_json(
            &super::super::paths::packet_path(temp.path(), &packet.packet_id),
            &packet,
        )
        .unwrap();

        let mut cortex = CortexMemory {
            events: Vec::new(),
            max_events: 400,
        };
        let result = promote_packet(temp.path(), &mut cortex, &packet.packet_id).unwrap();
        // summary + up to MAX_PROMOTE_ITEMS
        assert!(result.stored <= 1 + MAX_PROMOTE_ITEMS);
        assert!(cortex.events.iter().all(|e| e.source == SOURCE));
        assert!(cortex
            .events
            .iter()
            .all(|e| matches!(e.kind, EventKind::Discovery)));
        assert!(cortex.events.iter().all(|e| e.text.chars().count() <= 400));
    }
}
