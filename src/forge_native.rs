//! Rust-native Lumen Forge foundation.
//!
//! This module is deliberately small and self-hosting. PowerShell installs it
//! once; all later Forge evolution happens through Lumen commands.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::commands::CommandOutput;
use crate::error::{LumenError, LumenResult};
use crate::shell::ShellSession;

const FORGE_VERSION: &str = "0.1.0";
const WORKSPACE_SCHEMA: &str = "lumen.forge.workspace.v1";
const DOCTOR_SCHEMA: &str = "lumen.forge.doctor.v1";
const STATE_SCHEMA: &str = "lumen.forge.state.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ToolRecord {
    name: String,
    path: Option<String>,
    version: Option<String>,
    ready: bool,
    source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RepoCounts {
    rust_sources: usize,
    rust_tests: usize,
    cargo_manifests: usize,
    tracked_files: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WorkspaceManifest {
    schema: String,
    forge_version: String,
    generated_at: String,
    root: String,
    package_name: String,
    package_version: String,
    git_root: String,
    git_branch: String,
    git_head: String,
    git_dirty: bool,
    target_directory: String,
    tools: Vec<ToolRecord>,
    counts: RepoCounts,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DoctorCheck {
    name: String,
    status: String,
    detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DoctorReport {
    schema: String,
    generated_at: String,
    status: String,
    checks: Vec<DoctorCheck>,
}

pub fn run_init(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let manifest = scan_workspace(&session.cwd)?;
    persist_foundation(&manifest)?;
    ensure_runtime_exclusions(Path::new(&manifest.git_root))?;
    let doctor = build_doctor(&manifest);
    write_json(
        &forge_root(Path::new(&manifest.root)).join("doctor.json"),
        &doctor,
    )?;
    print_manifest(&manifest);
    print_doctor(&doctor);
    println!();
    println!("Forge initialized in Rust. PowerShell bootstrap is no longer required.");
    println!("Next: forge doctor | forge workspace | forge graph");
    Ok(CommandOutput::ok())
}

pub fn run_workspace(session: &mut ShellSession, args: &[String]) -> LumenResult<CommandOutput> {
    let rescan = args
        .first()
        .map(|value| matches!(value.as_str(), "scan" | "refresh" | "rebuild"))
        .unwrap_or(false);

    let root = discover_repository_root(&session.cwd)?;
    let path = forge_root(&root).join("workspace.json");

    let manifest = if rescan || !path.is_file() {
        let manifest = scan_workspace(&root)?;
        persist_foundation(&manifest)?;
        manifest
    } else {
        read_json::<WorkspaceManifest>(&path)?
    };

    print_manifest(&manifest);
    Ok(CommandOutput::ok())
}

pub fn run_doctor(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let manifest = scan_workspace(&session.cwd)?;
    persist_foundation(&manifest)?;
    ensure_runtime_exclusions(Path::new(&manifest.git_root))?;
    let doctor = build_doctor(&manifest);
    write_json(
        &forge_root(Path::new(&manifest.root)).join("doctor.json"),
        &doctor,
    )?;
    print_doctor(&doctor);

    if doctor.status == "unhealthy" {
        return Ok(CommandOutput::err(1, "Forge doctor found failed checks"));
    }

    Ok(CommandOutput::ok())
}

pub fn run_graph(session: &mut ShellSession) -> LumenResult<CommandOutput> {
    let manifest = scan_workspace(&session.cwd)?;
    persist_foundation(&manifest)?;

    let root = Path::new(&manifest.root);
    let graph_path = forge_root(root).join("graph.json");
    let graph: Value = read_json(&graph_path)?;

    println!("Forge repository graph");
    println!("  root       {}", manifest.root);
    println!(
        "  package    {} {}",
        manifest.package_name, manifest.package_version
    );
    println!("  sources    {}", manifest.counts.rust_sources);
    println!("  tests      {}", manifest.counts.rust_tests);
    println!("  manifests  {}", manifest.counts.cargo_manifests);
    println!("  tracked    {}", manifest.counts.tracked_files);
    println!("  cache      {}", graph_path.display());

    if let Some(directories) = graph.get("top_level_directories").and_then(Value::as_array) {
        let names = directories
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        println!("  topology   {names}");
    }

    Ok(CommandOutput::ok())
}

fn scan_workspace(start: &Path) -> LumenResult<WorkspaceManifest> {
    let root = discover_repository_root(start)?;
    let git = discover_tool("git", &standard_git_candidates());
    let cargo = discover_tool("cargo", &cargo_candidates("cargo"));
    let rustc = discover_tool("rustc", &cargo_candidates("rustc"));
    let rustup = discover_tool("rustup", &cargo_candidates("rustup"));

    let git_path = required_tool(&git, "Git")?;
    let cargo_path = required_tool(&cargo, "Cargo")?;

    let git_root = run_checked(
        git_path,
        &[
            "-C",
            path_text(&root).as_str(),
            "rev-parse",
            "--show-toplevel",
        ],
        None,
    )?;
    let branch = run_optional(
        git_path,
        &["-C", path_text(&root).as_str(), "branch", "--show-current"],
        None,
    );
    let head = run_optional(
        git_path,
        &["-C", path_text(&root).as_str(), "rev-parse", "HEAD"],
        None,
    );
    let status = run_optional(
        git_path,
        &["-C", path_text(&root).as_str(), "status", "--short"],
        None,
    );
    let tracked = run_optional(
        git_path,
        &["-C", path_text(&root).as_str(), "ls-files"],
        None,
    );

    let metadata_text = run_checked(
        cargo_path,
        &["metadata", "--no-deps", "--format-version", "1"],
        Some(&root),
    )?;
    let metadata: Value = serde_json::from_str(&metadata_text)
        .map_err(|error| LumenError::Other(format!("cargo metadata JSON: {error}")))?;

    let package = metadata
        .get("packages")
        .and_then(Value::as_array)
        .and_then(|packages| packages.first());

    let package_name = package
        .and_then(|item| item.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let package_version = package
        .and_then(|item| item.get("version"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let target_directory = metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| path_text(&root.join("target")));

    let tracked_files = tracked
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();

    let counts = RepoCounts {
        rust_sources: tracked_files
            .iter()
            .filter(|path| path.starts_with("src/") && path.ends_with(".rs"))
            .count(),
        rust_tests: tracked_files
            .iter()
            .filter(|path| path.starts_with("tests/") && path.ends_with(".rs"))
            .count(),
        cargo_manifests: tracked_files
            .iter()
            .filter(|path| path.ends_with("Cargo.toml"))
            .count(),
        tracked_files: tracked_files.len(),
    };

    let tools = vec![
        tool_record("git", git, &["--version"]),
        tool_record("cargo", cargo, &["--version"]),
        tool_record("rustc", rustc, &["--version"]),
        tool_record("rustup", rustup, &["show", "active-toolchain"]),
    ];

    let manifest = WorkspaceManifest {
        schema: WORKSPACE_SCHEMA.into(),
        forge_version: FORGE_VERSION.into(),
        generated_at: Utc::now().to_rfc3339(),
        root: path_text(&root),
        package_name,
        package_version,
        git_root: git_root.trim().to_string(),
        git_branch: branch.trim().to_string(),
        git_head: head.trim().to_string(),
        git_dirty: !status.trim().is_empty(),
        target_directory,
        tools,
        counts,
    };

    Ok(manifest)
}

fn persist_foundation(manifest: &WorkspaceManifest) -> LumenResult<()> {
    let root = Path::new(&manifest.root);
    let forge = forge_root(root);
    fs::create_dir_all(&forge)?;
    fs::create_dir_all(root.join(".lumen").join("vault"))?;
    fs::create_dir_all(root.join(".lumen").join("missions"))?;
    fs::create_dir_all(root.join(".lumen").join("genome").join("mutations"))?;
    fs::create_dir_all(root.join(".lumen").join("benchmarks"))?;
    fs::create_dir_all(root.join(".lumen").join("curriculum"))?;
    fs::create_dir_all(root.join(".lumen").join("receipts"))?;

    write_json(&forge.join("workspace.json"), manifest)?;

    let graph = json!({
        "schema": "lumen.forge.graph.v1",
        "generated_at": Utc::now().to_rfc3339(),
        "root": manifest.root,
        "package": {
            "name": manifest.package_name,
            "version": manifest.package_version,
        },
        "counts": manifest.counts,
        "top_level_directories": top_level_directories(root)?,
    });
    write_json(&forge.join("graph.json"), &graph)?;

    let tools = json!({
        "schema": "lumen.forge.tools.v1",
        "generated_at": Utc::now().to_rfc3339(),
        "tools": manifest.tools,
    });
    write_json(&forge.join("tools.json"), &tools)?;

    let prior_state: Option<Value> = if forge.join("state.json").is_file() {
        Some(read_json(&forge.join("state.json"))?)
    } else {
        None
    };
    let boot_count = prior_state
        .as_ref()
        .and_then(|state| state.get("boot_count"))
        .and_then(Value::as_u64)
        .unwrap_or(0)
        + 1;

    let state = json!({
        "schema": STATE_SCHEMA,
        "forge_version": FORGE_VERSION,
        "initialized": true,
        "healthy": true,
        "boot_count": boot_count,
        "last_boot": Utc::now().to_rfc3339(),
        "next_evolution": "secure-vault",
    });
    write_json(&forge.join("state.json"), &state)?;

    initialize_if_missing(
        &root.join(".lumen").join("genome").join("genome.json"),
        json!({
            "schema": "lumen.forge.genome.v1",
            "generation": 0,
            "mutations": 0,
            "approved": 0,
            "rejected": 0,
            "created_at": Utc::now().to_rfc3339(),
        }),
    )?;
    initialize_if_missing(
        &root.join(".lumen").join("missions").join("registry.json"),
        json!({
            "schema": "lumen.forge.missions.v1",
            "active": null,
            "missions": [],
            "created_at": Utc::now().to_rfc3339(),
        }),
    )?;
    initialize_if_missing(
        &root.join(".lumen").join("benchmarks").join("registry.json"),
        json!({
            "schema": "lumen.forge.benchmarks.v1",
            "suites": [],
            "runs": [],
            "created_at": Utc::now().to_rfc3339(),
        }),
    )?;
    initialize_if_missing(
        &root.join(".lumen").join("curriculum").join("registry.json"),
        json!({
            "schema": "lumen.forge.curriculum.v1",
            "proposed_lessons": [],
            "approved_lessons": [],
            "curricula": [],
            "created_at": Utc::now().to_rfc3339(),
        }),
    )?;

    Ok(())
}

fn build_doctor(manifest: &WorkspaceManifest) -> DoctorReport {
    let mut checks = vec![
        DoctorCheck {
            name: "repository".into(),
            status: "pass".into(),
            detail: manifest.root.clone(),
        },
        DoctorCheck {
            name: "git_root".into(),
            status: if manifest.git_root.is_empty() {
                "fail".into()
            } else {
                "pass".into()
            },
            detail: manifest.git_root.clone(),
        },
        DoctorCheck {
            name: "cargo_metadata".into(),
            status: if manifest.package_name == "unknown" {
                "fail".into()
            } else {
                "pass".into()
            },
            detail: format!("{} {}", manifest.package_name, manifest.package_version),
        },
    ];

    for tool in &manifest.tools {
        checks.push(DoctorCheck {
            name: format!("tool_{}", tool.name),
            status: if tool.ready {
                "pass".into()
            } else if matches!(tool.name.as_str(), "git" | "cargo") {
                "fail".into()
            } else {
                "warn".into()
            },
            detail: tool.path.clone().unwrap_or_else(|| "not discovered".into()),
        });
    }

    checks.push(DoctorCheck {
        name: "runtime_state_excluded".into(),
        status: "pass".into(),
        detail: ".git/info/exclude protects .lumen runtime state".into(),
    });

    let status = if checks.iter().any(|check| check.status == "fail") {
        "unhealthy"
    } else if checks.iter().any(|check| check.status == "warn") {
        "healthy_with_warnings"
    } else {
        "healthy"
    };

    DoctorReport {
        schema: DOCTOR_SCHEMA.into(),
        generated_at: Utc::now().to_rfc3339(),
        status: status.into(),
        checks,
    }
}

fn print_manifest(manifest: &WorkspaceManifest) {
    println!("Lumen Forge workspace");
    println!("  root       {}", manifest.root);
    println!(
        "  package    {} {}",
        manifest.package_name, manifest.package_version
    );
    println!("  branch     {}", manifest.git_branch);
    println!("  head       {}", short_hash(&manifest.git_head));
    println!("  dirty      {}", manifest.git_dirty);
    println!("  target     {}", manifest.target_directory);
    println!("  sources    {}", manifest.counts.rust_sources);
    println!("  tests      {}", manifest.counts.rust_tests);

    for tool in &manifest.tools {
        let state = if tool.ready { "ready" } else { "missing" };
        println!(
            "  {:<10} {:<7} {}",
            tool.name,
            state,
            tool.path.as_deref().unwrap_or("-")
        );
    }
}

fn print_doctor(report: &DoctorReport) {
    println!();
    println!("Lumen Forge doctor â€” {}", report.status);
    for check in &report.checks {
        let mark = match check.status.as_str() {
            "pass" => "[OK]",
            "warn" => "[WARN]",
            _ => "[FAIL]",
        };
        println!("  {mark:<6} {:<25} {}", check.name, check.detail);
    }
}

fn discover_repository_root(start: &Path) -> LumenResult<PathBuf> {
    let canonical_start = fs::canonicalize(start)
        .map_err(|error| LumenError::Other(format!("workspace path: {error}")))?;

    if let Some(git) = discover_tool("git", &standard_git_candidates()) {
        let start_text = path_text(&canonical_start);
        if let Ok(output) = run_checked(
            &git,
            &["-C", start_text.as_str(), "rev-parse", "--show-toplevel"],
            None,
        ) {
            let root = PathBuf::from(output.trim());
            if root.join("Cargo.toml").is_file() {
                return fs::canonicalize(root).map_err(Into::into);
            }
        }
    }

    find_upward(&canonical_start, |candidate| {
        candidate.join(".git").exists() && candidate.join("Cargo.toml").is_file()
    })
    .ok_or_else(|| {
        LumenError::Other(format!(
            "could not find a Git/Cargo repository above {}",
            canonical_start.display()
        ))
    })
}

fn discover_tool(name: &str, candidates: &[PathBuf]) -> Option<PathBuf> {
    if let Some(path) = env::var_os("PATH") {
        for directory in env::split_paths(&path) {
            for candidate in executable_names(directory.join(name)) {
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    for candidate in candidates {
        for path in executable_names(candidate.clone()) {
            if path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

fn executable_names(path: PathBuf) -> Vec<PathBuf> {
    let mut names = vec![path.clone()];
    #[cfg(windows)]
    {
        if path.extension().is_none() {
            names.push(path.with_extension("exe"));
            names.push(path.with_extension("cmd"));
            names.push(path.with_extension("bat"));
        }
    }
    names
}

fn cargo_candidates(name: &str) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(home) = dirs::home_dir() {
        candidates.push(home.join(".cargo").join("bin").join(name));
    }
    candidates
}

fn standard_git_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(windows)]
    {
        if let Some(program_files) = env::var_os("ProgramFiles") {
            candidates.push(
                PathBuf::from(program_files)
                    .join("Git")
                    .join("cmd")
                    .join("git.exe"),
            );
        }
        if let Some(program_files_x86) = env::var_os("ProgramFiles(x86)") {
            candidates.push(
                PathBuf::from(program_files_x86)
                    .join("Git")
                    .join("cmd")
                    .join("git.exe"),
            );
        }
    }
    candidates
}

fn required_tool<'a>(tool: &'a Option<PathBuf>, label: &str) -> LumenResult<&'a Path> {
    tool.as_deref()
        .ok_or_else(|| LumenError::Other(format!("{label} was not discovered")))
}

fn tool_record(name: &str, path: Option<PathBuf>, version_args: &[&str]) -> ToolRecord {
    let version = path
        .as_deref()
        .and_then(|tool| run_checked(tool, version_args, None).ok())
        .map(|text| text.trim().to_string());
    let source = path
        .as_ref()
        .map(|tool| {
            if tool
                .to_string_lossy()
                .to_ascii_lowercase()
                .contains(".cargo")
            {
                "cargo-home"
            } else {
                "path-or-standard-location"
            }
        })
        .unwrap_or("not-found")
        .to_string();

    ToolRecord {
        name: name.into(),
        ready: path.is_some(),
        path: path.as_ref().map(|item| path_text(item)),
        version,
        source,
    }
}

fn run_checked(program: &Path, args: &[&str], cwd: Option<&Path>) -> LumenResult<String> {
    let mut command = Command::new(program);
    command.args(args);
    if let Some(directory) = cwd {
        command.current_dir(directory);
    }
    let output = command
        .output()
        .map_err(|error| LumenError::Other(format!("{}: {error}", program.display())))?;

    if !output.status.success() {
        return Err(LumenError::Other(format!(
            "{} failed with {}: {}",
            program.display(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run_optional(program: &Path, args: &[&str], cwd: Option<&Path>) -> String {
    run_checked(program, args, cwd).unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> LumenResult<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(value)
        .map_err(|error| LumenError::Other(format!("serialize {}: {error}", path.display())))?;
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}

fn read_json<T>(path: &Path) -> LumenResult<T>
where
    T: for<'de> Deserialize<'de>,
{
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&text)
        .map_err(|error| LumenError::Other(format!("parse {}: {error}", path.display())))
}

fn initialize_if_missing(path: &Path, value: Value) -> LumenResult<()> {
    if !path.is_file() {
        write_json(path, &value)?;
    }
    Ok(())
}

fn ensure_runtime_exclusions(root: &Path) -> LumenResult<()> {
    let path = root.join(".git").join("info").join("exclude");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut text = fs::read_to_string(&path).unwrap_or_default();
    let rules = [
        "# Lumen Forge runtime state",
        ".lumen/forge/",
        ".lumen/rna/",
        ".lumen/vault/",
        ".lumen/missions/",
        ".lumen/genome/",
        ".lumen/benchmarks/",
        ".lumen/curriculum/",
        ".lumen/receipts/",
        ".lumen/evolution-backups/",
    ];

    for rule in rules {
        if !text.lines().any(|line| line.trim() == rule) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(rule);
            text.push('\n');
        }
    }

    fs::write(path, text)?;
    Ok(())
}

fn top_level_directories(root: &Path) -> LumenResult<Vec<String>> {
    let mut names = fs::read_dir(root)?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !matches!(name.as_str(), ".git" | ".lumen" | "target"))
        .collect::<Vec<_>>();
    names.sort();
    Ok(names)
}

fn forge_root(root: &Path) -> PathBuf {
    root.join(".lumen").join("forge")
}

fn find_upward<F>(start: &Path, predicate: F) -> Option<PathBuf>
where
    F: Fn(&Path) -> bool,
{
    let mut cursor = Some(start);
    while let Some(path) = cursor {
        if predicate(path) {
            return Some(path.to_path_buf());
        }
        cursor = path.parent();
    }
    None
}

fn path_text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn short_hash(hash: &str) -> &str {
    hash.get(..hash.len().min(12)).unwrap_or(hash)
}

#[cfg(test)]
mod tests {
    use super::{find_upward, short_hash};
    use std::fs;

    #[test]
    fn finds_repository_marker_upward() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("repo");
        let nested = root.join("src").join("deep");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(&nested).unwrap();
        fs::write(
            root.join("Cargo.toml"),
            "[package]\nname=\"x\"\nversion=\"0.1.0\"\n",
        )
        .unwrap();

        let found = find_upward(&nested, |candidate| {
            candidate.join(".git").exists() && candidate.join("Cargo.toml").is_file()
        })
        .unwrap();

        assert_eq!(found, root);
    }

    #[test]
    fn short_hash_is_bounded() {
        assert_eq!(short_hash("1234567890abcdef"), "1234567890ab");
        assert_eq!(short_hash("abc"), "abc");
    }
}
