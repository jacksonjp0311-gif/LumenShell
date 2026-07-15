//! Bridge storage paths under `.lumen/forge/bridge/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{LumenError, LumenResult};

pub fn forge_root(repo: &Path) -> PathBuf {
    repo.join(".lumen").join("forge")
}

pub fn bridge_root(repo: &Path) -> PathBuf {
    forge_root(repo).join("bridge")
}

pub fn index_path(repo: &Path) -> PathBuf {
    bridge_root(repo).join("index.json")
}

pub fn state_path(repo: &Path) -> PathBuf {
    bridge_root(repo).join("state.json")
}

pub fn packets_dir(repo: &Path) -> PathBuf {
    bridge_root(repo).join("packets")
}

pub fn packet_path(repo: &Path, packet_id: &str) -> PathBuf {
    packets_dir(repo).join(format!("{packet_id}.json"))
}

pub fn receipts_dir(repo: &Path) -> PathBuf {
    forge_root(repo).join("receipts")
}

pub fn ensure_bridge_dirs(repo: &Path) -> LumenResult<()> {
    fs::create_dir_all(bridge_root(repo))?;
    fs::create_dir_all(packets_dir(repo))?;
    fs::create_dir_all(receipts_dir(repo))?;
    Ok(())
}

/// Discover the Git + Cargo repository root above `start`.
pub fn discover_repository_root(start: &Path) -> LumenResult<PathBuf> {
    let canonical_start = fs::canonicalize(start)
        .map_err(|error| LumenError::Other(format!("workspace path: {error}")))?;

    if let Ok(output) = Command::new("git")
        .args([
            "-C",
            &canonical_start.to_string_lossy(),
            "rev-parse",
            "--show-toplevel",
        ])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            let root = PathBuf::from(text.trim());
            if root.join("Cargo.toml").is_file() {
                return fs::canonicalize(root).map_err(Into::into);
            }
        }
    }

    let mut cursor = Some(canonical_start.as_path());
    while let Some(path) = cursor {
        if path.join(".git").exists() && path.join("Cargo.toml").is_file() {
            return Ok(path.to_path_buf());
        }
        cursor = path.parent();
    }

    Err(LumenError::Other(format!(
        "could not find a Git/Cargo repository above {}",
        canonical_start.display()
    )))
}

/// Normalize a repository-relative path to forward slashes.
pub fn normalize_repo_path(path: &str) -> String {
    path.replace('\\', "/")
        .trim_start_matches("./")
        .trim_matches('/')
        .to_string()
}

pub fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> LumenResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| LumenError::Other(format!("serialize {}: {error}", path.display())))?;
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}

pub fn read_json<T>(path: &Path) -> LumenResult<T>
where
    T: for<'de> serde::Deserialize<'de>,
{
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text)
        .map_err(|error| LumenError::Other(format!("parse {}: {error}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::normalize_repo_path;

    #[test]
    fn normalized_paths_use_forward_slashes() {
        assert_eq!(
            normalize_repo_path(r"src\forge_bridge\mod.rs"),
            "src/forge_bridge/mod.rs"
        );
        assert_eq!(normalize_repo_path("./src/lib.rs"), "src/lib.rs");
        assert_eq!(normalize_repo_path("/src/lib.rs"), "src/lib.rs");
    }
}
