//! Cybernetic snapshots — capture workspace state and revert.
//!
//! A snapshot is a reversible checkpoint of project files (code evolution safety).
//! Stored under `<cwd>/.lumen/snapshots/<id>/`.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use uuid::Uuid;

use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;
use crate::value::Value;

const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    ".lumen",
    "dist",
    "build",
    ".cache",
    "__pycache__",
];

const MAX_FILE_BYTES: u64 = 2_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub id: String,
    pub label: String,
    pub created: DateTime<Utc>,
    pub cwd: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub files: Vec<String>,
    /// Optional note from human or agent.
    #[serde(default)]
    pub note: String,
    /// Parent snapshot id if this was auto-created before a revert.
    #[serde(default)]
    pub parent: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SnapshotStore {
    pub root: PathBuf,
}

impl SnapshotStore {
    pub fn for_workspace(cwd: &Path) -> Self {
        Self {
            root: cwd.join(".lumen").join("snapshots"),
        }
    }

    pub fn ensure(&self) -> LumenResult<()> {
        fs::create_dir_all(&self.root)?;
        Ok(())
    }

    pub fn list(&self) -> LumenResult<Vec<SnapshotManifest>> {
        self.ensure()?;
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&self.root) {
            for e in rd.flatten() {
                let man = e.path().join("manifest.json");
                if man.exists() {
                    if let Ok(raw) = fs::read_to_string(&man) {
                        if let Ok(m) = serde_json::from_str::<SnapshotManifest>(&raw) {
                            out.push(m);
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| b.created.cmp(&a.created));
        Ok(out)
    }

    pub fn get(&self, id_or_label: &str) -> LumenResult<SnapshotManifest> {
        let list = self.list()?;
        list.into_iter()
            .find(|m| {
                m.id == id_or_label || m.id.starts_with(id_or_label) || m.label == id_or_label
            })
            .ok_or_else(|| LumenError::Other(format!("snapshot not found: {id_or_label}")))
    }

    pub fn dir_for(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    /// Capture current workspace into a new snapshot.
    pub fn create(
        &self,
        cwd: &Path,
        label: &str,
        note: &str,
        parent: Option<String>,
    ) -> LumenResult<SnapshotManifest> {
        self.ensure()?;
        let short = Uuid::new_v4().to_string();
        let id = format!("{}-{}", Utc::now().format("%Y%m%d-%H%M%S"), &short[..8]);
        let snap_dir = self.dir_for(&id);
        let files_dir = snap_dir.join("files");
        fs::create_dir_all(&files_dir)?;

        let mut rel_files = Vec::new();
        let mut total_bytes = 0u64;
        collect_and_copy(cwd, cwd, &files_dir, &mut rel_files, &mut total_bytes)?;

        let manifest = SnapshotManifest {
            id: id.clone(),
            label: if label.is_empty() {
                id.clone()
            } else {
                label.to_string()
            },
            created: Utc::now(),
            cwd: cwd.display().to_string(),
            file_count: rel_files.len(),
            total_bytes,
            files: rel_files,
            note: note.to_string(),
            parent,
        };

        let raw = serde_json::to_string_pretty(&manifest)
            .map_err(|e| LumenError::Other(e.to_string()))?;
        fs::write(snap_dir.join("manifest.json"), raw)?;

        // Mind-readable index line for agents
        let mind = format!(
            "LUMEN_SNAP id={} files={} bytes={} label={}\n",
            manifest.id, manifest.file_count, manifest.total_bytes, manifest.label
        );
        fs::write(snap_dir.join("MIND.txt"), mind)?;

        Ok(manifest)
    }

    /// Restore workspace files from a snapshot. Creates an auto safety snap first.
    pub fn revert(
        &self,
        cwd: &Path,
        id_or_label: &str,
        skip_safety: bool,
    ) -> LumenResult<(SnapshotManifest, Option<SnapshotManifest>)> {
        let target = self.get(id_or_label)?;
        let safety = if skip_safety {
            None
        } else {
            Some(self.create(
                cwd,
                &format!("pre-revert-{}", &target.id[..target.id.len().min(16)]),
                &format!("auto safety before revert to {}", target.id),
                Some(target.id.clone()),
            )?)
        };

        let files_root = self.dir_for(&target.id).join("files");
        if !files_root.exists() {
            return Err(LumenError::Other(format!(
                "snapshot files missing for {}",
                target.id
            )));
        }

        // Restore each tracked file
        for rel in &target.files {
            let src = files_root.join(rel);
            let dst = cwd.join(rel);
            if !src.exists() {
                continue;
            }
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&src, &dst).map_err(|e| LumenError::Other(format!("restore {}: {e}", rel)))?;
        }

        Ok((target, safety))
    }

    pub fn delete(&self, id_or_label: &str) -> LumenResult<String> {
        let m = self.get(id_or_label)?;
        let dir = self.dir_for(&m.id);
        fs::remove_dir_all(&dir)?;
        Ok(m.id)
    }

    pub fn as_table(&self) -> LumenResult<Value> {
        let rows: Vec<Vec<String>> = self
            .list()?
            .into_iter()
            .map(|m| {
                vec![
                    m.id.chars().take(20).collect(),
                    m.label.chars().take(24).collect(),
                    m.file_count.to_string(),
                    format_bytes(m.total_bytes),
                    m.created.format("%m-%d %H:%M").to_string(),
                ]
            })
            .collect();
        Ok(Value::table(
            vec![
                "id".into(),
                "label".into(),
                "files".into(),
                "size".into(),
                "when".into(),
            ],
            rows,
        ))
    }
}

fn collect_and_copy(
    workspace: &Path,
    dir: &Path,
    files_root: &Path,
    rel_files: &mut Vec<String>,
    total_bytes: &mut u64,
) -> LumenResult<()> {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return Ok(()),
    };
    for e in rd.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_and_copy(workspace, &path, files_root, rel_files, total_bytes)?;
            continue;
        }
        // skip heavy/binary-ish
        if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
            let ext = ext.to_lowercase();
            if matches!(
                ext.as_str(),
                "exe"
                    | "dll"
                    | "pdb"
                    | "rlib"
                    | "rmeta"
                    | "o"
                    | "obj"
                    | "zip"
                    | "png"
                    | "jpg"
                    | "jpeg"
                    | "gif"
                    | "ico"
                    | "pdf"
                    | "lock"
            ) {
                // keep Cargo.lock? user might want it - skip for size
                if ext != "lock" {
                    continue;
                }
            }
        }
        let meta = match e.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.len() > MAX_FILE_BYTES {
            continue;
        }
        let rel = path
            .strip_prefix(workspace)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let dest = files_root.join(&rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        // copy via read/write to normalize
        let mut buf = Vec::new();
        let mut f = fs::File::open(&path)?;
        f.read_to_end(&mut buf)?;
        let mut out = fs::File::create(&dest)?;
        out.write_all(&buf)?;
        *total_bytes += buf.len() as u64;
        rel_files.push(rel);
    }
    Ok(())
}

fn format_bytes(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    if n >= MB {
        format!("{:.1}M", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1}K", n as f64 / KB as f64)
    } else {
        format!("{n}B")
    }
}

pub fn print_manifest_human(m: &SnapshotManifest) {
    println!("{}", LumenTheme::heading().paint("Cybernetic snapshot"));
    println!(
        "  {} {}",
        LumenTheme::muted().paint("id   "),
        LumenTheme::accent().paint(&m.id)
    );
    println!(
        "  {} {}",
        LumenTheme::muted().paint("label"),
        LumenTheme::body().paint(&m.label)
    );
    println!(
        "  {} {} files · {}",
        LumenTheme::muted().paint("data "),
        m.file_count,
        format_bytes(m.total_bytes)
    );
    if !m.note.is_empty() {
        println!(
            "  {} {}",
            LumenTheme::muted().paint("note "),
            LumenTheme::body().paint(&m.note)
        );
    }
    println!(
        "  {}",
        LumenTheme::muted().paint("revert with: revert <id|label>")
    );
}
