//! Scan tracked Git files into a bridge index (no LLM).

use std::fs;
use std::path::Path;
use std::process::Command;

use chrono::Utc;
use uuid::Uuid;

use super::extract::extract;
use super::model::{BridgeIndex, BridgeState, DocumentKind, IndexedDocument, INDEX_SCHEMA};
use super::paths::{ensure_bridge_dirs, index_path, normalize_repo_path, state_path, write_json};
use super::receipts;
use super::security::{exclude_content, exclude_path, exclude_size, fingerprint, looks_binary};
use crate::error::{LumenError, LumenResult};

pub fn load_index(repo: &Path) -> LumenResult<Option<BridgeIndex>> {
    let path = index_path(repo);
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(super::paths::read_json(&path)?))
}

pub fn load_state(repo: &Path) -> LumenResult<BridgeState> {
    let path = state_path(repo);
    if !path.is_file() {
        return Ok(BridgeState::default());
    }
    super::paths::read_json(&path)
}

pub fn save_state(repo: &Path, state: &BridgeState) -> LumenResult<()> {
    write_json(&state_path(repo), state)
}

pub fn list_tracked_files(repo: &Path) -> LumenResult<Vec<String>> {
    let output = Command::new("git")
        .args(["-C", &repo.to_string_lossy(), "ls-files"])
        .output()
        .map_err(|e| LumenError::Other(format!("git ls-files: {e}")))?;
    if !output.status.success() {
        return Err(LumenError::Other(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(normalize_repo_path)
        .collect())
}

pub fn scan_repository(repo: &Path) -> LumenResult<BridgeIndex> {
    ensure_bridge_dirs(repo)?;
    let scan_id = Uuid::new_v4().to_string();
    let scanned_at = Utc::now();
    let tracked = list_tracked_files(repo)?;
    let mut documents = Vec::new();
    let mut excluded = 0usize;

    for rel in tracked {
        match index_one(repo, &rel, &scan_id, scanned_at) {
            Ok(Some(doc)) => documents.push(doc),
            Ok(None) => excluded += 1,
            Err(_) => excluded += 1,
        }
    }

    documents.sort_by(|a, b| a.path.cmp(&b.path));

    let index = BridgeIndex {
        schema: INDEX_SCHEMA.into(),
        generated_at: scanned_at,
        scan_id: scan_id.clone(),
        root: repo.to_string_lossy().into_owned(),
        document_count: documents.len(),
        excluded_count: excluded,
        documents,
    };

    write_json(&index_path(repo), &index)?;

    let mut state = load_state(repo).unwrap_or_default();
    state.initialized = true;
    state.last_scan_id = Some(scan_id.clone());
    state.last_scan_at = Some(scanned_at);
    state.document_count = index.document_count;
    state.excluded_count = index.excluded_count;
    save_state(repo, &state)?;

    let _ = receipts::append(
        repo,
        "bridge.scan",
        &format!(
            "scan_id={} documents={} excluded={}",
            scan_id, index.document_count, index.excluded_count
        ),
        None,
        true,
    );

    Ok(index)
}

fn index_one(
    repo: &Path,
    rel: &str,
    scan_id: &str,
    scanned_at: chrono::DateTime<Utc>,
) -> LumenResult<Option<IndexedDocument>> {
    if exclude_path(rel).is_some() {
        return Ok(None);
    }
    let abs = repo.join(rel);
    if !abs.is_file() {
        return Ok(None);
    }
    let meta = fs::metadata(&abs)?;
    if exclude_size(meta.len()).is_some() {
        return Ok(None);
    }
    let bytes = fs::read(&abs)?;
    if looks_binary(&bytes) {
        return Ok(None);
    }
    let text = match String::from_utf8(bytes.clone()) {
        Ok(t) => t,
        Err(_) => return Ok(None),
    };
    if exclude_content(&text).is_some() {
        return Ok(None);
    }

    let kind = DocumentKind::from_path(rel);
    let extracted = extract(kind, &text);
    let fp = fingerprint(&bytes);

    Ok(Some(IndexedDocument {
        path: normalize_repo_path(rel),
        fingerprint: fp,
        byte_count: meta.len(),
        kind,
        headings: extracted.headings,
        symbols: extracted.symbols,
        config_keys: extracted.config_keys,
        keywords: extracted.keywords,
        extract: extracted.extract,
        extraction_version: extracted.extraction_version,
        scanned_at,
        scan_id: scan_id.into(),
    }))
}

#[cfg(test)]
mod tests {
    use super::super::paths::read_json;
    use super::*;
    use std::process::Command;

    #[test]
    fn index_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        // minimal git repo
        Command::new("git")
            .args(["init"])
            .current_dir(root)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(root)
            .output()
            .unwrap();
        Command::new("git")
            .args(["config", "user.name", "test"])
            .current_dir(root)
            .output()
            .unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"t\"\nversion=\"0.1.0\"\nedition=\"2021\"\n",
        )
        .unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/lib.rs"), "//! demo\npub fn hello() {}\n").unwrap();
        fs::write(root.join(".env"), "SECRET=1\n").unwrap();
        Command::new("git")
            .args(["add", "Cargo.toml", "src/lib.rs"])
            .current_dir(root)
            .output()
            .unwrap();
        // intentionally do not add .env — even if tracked it would be excluded by name
        Command::new("git")
            .args(["-c", "commit.gpgsign=false", "commit", "-m", "init"])
            .current_dir(root)
            .output()
            .unwrap();

        let index = scan_repository(root).unwrap();
        assert!(index.document_count >= 2);
        assert!(index.documents.iter().any(|d| d.path == "src/lib.rs"));
        assert!(!index.documents.iter().any(|d| d.path.contains(".env")));

        let loaded: BridgeIndex = read_json(&index_path(root)).unwrap();
        assert_eq!(loaded.document_count, index.document_count);
        assert_eq!(loaded.scan_id, index.scan_id);
        assert_eq!(
            loaded.documents[0].fingerprint,
            index.documents[0].fingerprint
        );
    }
}
