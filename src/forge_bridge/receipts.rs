//! Append-only bridge receipts under `.lumen/forge/receipts/`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chrono::Utc;
use uuid::Uuid;

use super::model::BridgeReceipt;
use super::paths::{ensure_bridge_dirs, receipts_dir};
use crate::error::LumenResult;

pub fn append(
    repo: &Path,
    kind: &str,
    detail: &str,
    packet_id: Option<&str>,
    ok: bool,
) -> LumenResult<BridgeReceipt> {
    ensure_bridge_dirs(repo)?;
    let receipt = BridgeReceipt {
        id: Uuid::new_v4().to_string(),
        kind: kind.into(),
        created_at: Utc::now(),
        detail: detail.chars().take(500).collect(),
        packet_id: packet_id.map(|s| s.to_string()),
        ok,
    };

    let dir = receipts_dir(repo);
    fs::create_dir_all(&dir)?;

    // Individual JSON file
    let file_path = dir.join(format!("{}.json", receipt.id));
    let text = serde_json::to_string_pretty(&receipt)
        .map_err(|e| crate::error::LumenError::Other(e.to_string()))?;
    fs::write(file_path, format!("{text}\n"))?;

    // Append-only JSONL log
    let log_path = dir.join("bridge.jsonl");
    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)?;
    let line = serde_json::to_string(&receipt)
        .map_err(|e| crate::error::LumenError::Other(e.to_string()))?;
    writeln!(f, "{line}")?;

    Ok(receipt)
}
