//! Living system layer — pulse, inventory, map, discovery.
//!
//! Makes the shell feel alive: continuous awareness of interconnected state.

use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::SystemTime;

use crate::error::{LumenError, LumenResult};
use crate::permissions::Scope;
use crate::shell::ShellSession;
use crate::theme;
use crate::value::Value;

/// Full interconnect pulse — is the system alive and linked?
pub fn pulse(session: &mut ShellSession) -> LumenResult<Value> {
    let mut rows = Vec::new();

    rows.push(vec![
        "shell".into(),
        "ok".into(),
        format!("v{}", env!("CARGO_PKG_VERSION")),
    ]);
    rows.push(vec![
        "cwd".into(),
        if session.cwd.exists() { "ok" } else { "miss" }.into(),
        session.short_cwd(),
    ]);

    for scope in Scope::ALL {
        let g = session.permissions.check(scope);
        rows.push(vec![
            format!("perm:{}", scope.as_str()),
            g.as_str().into(),
            scope.describe().chars().take(40).collect(),
        ]);
    }

    rows.push(vec![
        "agents".into(),
        if session.agents.channels.is_empty() {
            "idle"
        } else {
            "live"
        }
        .into(),
        format!("{} channels", session.agents.channels.len()),
    ]);
    rows.push(vec![
        "jobs".into(),
        if session.jobs.list().is_empty() {
            "idle"
        } else {
            "run"
        }
        .into(),
        format!("{} tracked", session.jobs.list().len()),
    ]);
    rows.push(vec![
        "memory".into(),
        if session.memory.entries.is_empty() {
            "empty"
        } else {
            "ok"
        }
        .into(),
        format!("{} facts", session.memory.entries.len()),
    ]);
    rows.push(vec![
        "recipes".into(),
        if session.recipes.recipes.is_empty() {
            "empty"
        } else {
            "ok"
        }
        .into(),
        format!("{} playbooks", session.recipes.recipes.len()),
    ]);
    // Nexus / alignment mesh awareness (nonfatal)
    let nexus_state = crate::forge_bridge::paths::discover_repository_root(&session.cwd)
        .ok()
        .map(|root| {
            let _ = crate::procedural::ensure_seed_lesson(&root);
            let lessons = crate::procedural::load_index(&root)
                .map(|i| i.lessons.len())
                .unwrap_or(0);
            let bridge = crate::forge_bridge::try_load_index(&root)
                .map(|i| i.document_count)
                .unwrap_or(0);
            let rna = crate::rna::transcript::load_active(&root)
                .ok()
                .flatten()
                .map(|t| t.status.as_str())
                .unwrap_or("idle");
            format!("lessons={lessons} bridge={bridge} rna={rna}")
        })
        .unwrap_or_else(|| "outside-repo".into());
    rows.push(vec![
        "nexus".into(),
        if nexus_state == "outside-repo" {
            "idle"
        } else {
            "live"
        }
        .into(),
        nexus_state,
    ]);
    rows.push(vec![
        "plugins".into(),
        if session.plugins.plugins.is_empty() {
            "empty"
        } else {
            "ok"
        }
        .into(),
        format!("{} loaded", session.plugins.plugins.len()),
    ]);

    // Perci local Bitwork tool (in-tree)
    for (sub, state, detail) in crate::perci_bridge::status_lines() {
        rows.push(vec![sub, state, detail]);
    }

    // Lumen Flow conductor
    {
        let (sub, state, detail) = crate::flow::pulse_line(&session.cwd);
        rows.push(vec![sub, state, detail]);
    }
    // H3 research quests
    {
        let (sub, state, detail) = crate::quest::pulse_line(&session.cwd);
        rows.push(vec![sub, state, detail]);
    }

    // Mind + hybrid + key readiness (never print secrets)
    {
        use crate::providers::{self, ProviderKind};
        let kind = session.watcher_provider;
        let mind = providers::mind_display_name(kind, &session.watcher_model);
        let ready = providers::provider_ready(kind);
        let hybrid = session.config.perci_hybrid && kind != ProviderKind::Off && kind != ProviderKind::Perci;
        let state = if kind == ProviderKind::Off {
            "off"
        } else if ready {
            "live"
        } else {
            "setup"
        };
        let detail = format!(
            "{} · {} · hybrid={} · {}",
            mind,
            kind.as_str(),
            if hybrid { "on" } else { "off" },
            if ready {
                "ready".into()
            } else {
                providers::preflight_hint(kind)
                    .chars()
                    .take(48)
                    .collect::<String>()
            }
        );
        rows.push(vec!["mind".into(), state.into(), detail]);

        let (or_st, or_d) = crate::keystore::status_for(crate::keystore::KeySlot::OpenRouter);
        rows.push(vec![
            "key:nemo".into(),
            if or_st == "ready" { "ready" } else { "setup" }.into(),
            or_d,
        ]);
        let (x_st, x_d) = crate::keystore::status_for(crate::keystore::KeySlot::Xai);
        rows.push(vec![
            "key:grok".into(),
            if x_st == "ready" { "ready" } else { "setup" }.into(),
            x_d,
        ]);
    }

    if session.permissions.store.is_allowed(Scope::System) {
        let host = env::var("COMPUTERNAME")
            .or_else(|_| env::var("HOSTNAME"))
            .unwrap_or_else(|_| "?".into());
        rows.push(vec!["host".into(), "ok".into(), host]);
    }

    if session.permissions.store.is_allowed(Scope::Network) {
        rows.push(vec![
            "network".into(),
            "ready".into(),
            "net ping | net resolve | net local".into(),
        ]);
    } else {
        rows.push(vec![
            "network".into(),
            "gated".into(),
            "perm grant network".into(),
        ]);
    }

    let table = Value::table(
        vec!["subsystem".into(), "state".into(), "detail".into()],
        rows,
    );
    Ok(table)
}

/// Inventory of the local machine + session (structured).
pub fn inventory(session: &mut ShellSession) -> LumenResult<Value> {
    let mut rec = std::collections::BTreeMap::new();
    rec.insert(
        "cwd".into(),
        Value::string(session.cwd.display().to_string()),
    );
    rec.insert(
        "user".into(),
        Value::string(
            env::var("USERNAME")
                .or_else(|_| env::var("USER"))
                .unwrap_or_else(|_| "?".into()),
        ),
    );
    rec.insert("os".into(), Value::string(env::consts::OS));
    rec.insert("arch".into(), Value::string(env::consts::ARCH));
    rec.insert(
        "home".into(),
        Value::string(
            dirs::home_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        ),
    );
    if let Some(d) = dirs::desktop_dir() {
        rec.insert("desktop".into(), Value::string(d.display().to_string()));
    }
    rec.insert(
        "agents".into(),
        Value::Int(session.agents.channels.len() as i64),
    );
    rec.insert(
        "memories".into(),
        Value::Int(session.memory.entries.len() as i64),
    );
    rec.insert(
        "recipes".into(),
        Value::Int(session.recipes.recipes.len() as i64),
    );
    rec.insert(
        "plugins".into(),
        Value::Int(session.plugins.plugins.len() as i64),
    );
    rec.insert("pins".into(), Value::Int(session.pins.len() as i64));

    // Project markers
    let mut markers = Vec::new();
    for name in [
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        ".git",
        "docker-compose.yml",
    ] {
        if session.cwd.join(name).exists() {
            markers.push(Value::string(name));
        }
    }
    rec.insert("project_markers".into(), Value::List(markers));

    Ok(Value::Record(rec))
}

/// Capability map — what the shell can do right now.
pub fn capabilities(session: &ShellSession) -> Value {
    let mut rows = Vec::new();
    let caps = [
        ("core", "help about mission status mesh pulse", true),
        (
            "files",
            "ls cd cat write find tree mkdir rm cp mv",
            session.permissions.store.is_allowed(Scope::Filesystem),
        ),
        (
            "desktop",
            "desktop path/ls/cd/open install",
            session.permissions.store.is_allowed(Scope::Desktop),
        ),
        (
            "network",
            "net ping/resolve/local http",
            session.permissions.store.is_allowed(Scope::Network),
        ),
        (
            "process",
            "exec jobs procs ports",
            session.permissions.store.is_allowed(Scope::Process),
        ),
        (
            "system",
            "sys info/who/env inventory",
            session.permissions.store.is_allowed(Scope::System),
        ),
        ("alive", "pulse map inventory discover", true),
        ("memory", "remember recall forget note", true),
        ("context", "ctx show/snap/export (token saver)", true),
        ("evolve", "recipe run/save loops setvar", true),
        ("agents", "agent protocol [AGENT:]", true),
        ("data", "json get where count table last", true),
    ];
    for (area, cmds, on) in caps {
        rows.push(vec![
            area.into(),
            if on { "on" } else { "gated" }.into(),
            cmds.into(),
        ]);
    }
    Value::table(
        vec!["area".into(), "access".into(), "commands".into()],
        rows,
    )
}

/// Find files under root matching a name substring.
pub fn find_files(root: &Path, needle: &str, max: usize) -> LumenResult<Value> {
    let needle = needle.to_lowercase();
    let mut rows = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut seen = 0usize;

    while let Some(dir) = stack.pop() {
        if seen >= max {
            break;
        }
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            if seen >= max {
                break;
            }
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            // skip heavy dirs
            if path.is_dir() {
                if matches!(
                    name.as_str(),
                    "target" | "node_modules" | ".git" | "dist" | "build" | ".cache"
                ) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if name.to_lowercase().contains(&needle) {
                let rel = path.strip_prefix(root).unwrap_or(&path);
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                rows.push(vec![rel.display().to_string(), format_size(size)]);
                seen += 1;
            }
        }
    }

    Ok(Value::table(vec!["path".into(), "size".into()], rows))
}

/// Directory tree (depth-limited).
pub fn tree(root: &Path, max_depth: usize, max_entries: usize) -> String {
    let mut out = String::new();
    out.push_str(&format!("{}\n", root.display()));
    let mut count = 0usize;
    tree_walk(root, "", max_depth, 0, max_entries, &mut count, &mut out);
    out
}

fn tree_walk(
    dir: &Path,
    prefix: &str,
    max_depth: usize,
    depth: usize,
    max_entries: usize,
    count: &mut usize,
    out: &mut String,
) {
    if depth >= max_depth || *count >= max_entries {
        return;
    }
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let len = entries.len();
    for (i, e) in entries.into_iter().enumerate() {
        if *count >= max_entries {
            out.push_str(&format!("{prefix}…\n"));
            break;
        }
        let name = e.file_name().to_string_lossy().into_owned();
        if name == "target" || name == "node_modules" {
            continue;
        }
        let last = i + 1 == len;
        let branch = if last { "└─ " } else { "├─ " };
        let next_prefix = if last {
            format!("{prefix}   ")
        } else {
            format!("{prefix}│  ")
        };
        let is_dir = e.path().is_dir();
        out.push_str(&format!(
            "{prefix}{branch}{}{}\n",
            name,
            if is_dir { "/" } else { "" }
        ));
        *count += 1;
        if is_dir {
            tree_walk(
                &e.path(),
                &next_prefix,
                max_depth,
                depth + 1,
                max_entries,
                count,
                out,
            );
        }
    }
}

/// List processes (Windows: tasklist CSV; Unix: ps).
pub fn list_procs(limit: usize) -> LumenResult<Value> {
    #[cfg(windows)]
    {
        let output = Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()
            .map_err(|e| LumenError::Other(format!("tasklist: {e}")))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut rows = Vec::new();
        for line in text.lines().take(limit) {
            let cols = parse_csv_line(line);
            if cols.len() >= 2 {
                rows.push(vec![
                    cols[0].clone(),
                    cols.get(1).cloned().unwrap_or_default(),
                    cols.get(4).cloned().unwrap_or_default(),
                ]);
            }
        }
        return Ok(Value::table(
            vec!["name".into(), "pid".into(), "mem".into()],
            rows,
        ));
    }
    #[cfg(not(windows))]
    {
        let output = Command::new("ps")
            .args(["-eo", "pid,comm,rss", "--sort=-rss"])
            .output()
            .map_err(|e| LumenError::Other(format!("ps: {e}")))?;
        let text = String::from_utf8_lossy(&output.stdout);
        let mut rows = Vec::new();
        for line in text.lines().skip(1).take(limit) {
            let parts: Vec<_> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                rows.push(vec![
                    parts[1].to_string(),
                    parts[0].to_string(),
                    parts[2].to_string(),
                ]);
            }
        }
        return Ok(Value::table(
            vec!["name".into(), "pid".into(), "rss".into()],
            rows,
        ));
    }
}

#[cfg(windows)]
fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for c in line.chars() {
        match c {
            '"' => in_q = !in_q,
            ',' if !in_q => {
                out.push(std::mem::take(&mut cur));
            }
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// Simple recursive content search (text files).
pub fn search_content(root: &Path, needle: &str, max_hits: usize) -> LumenResult<Value> {
    let needle_l = needle.to_lowercase();
    let mut rows = Vec::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        if rows.len() >= max_hits {
            break;
        }
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            if rows.len() >= max_hits {
                break;
            }
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if matches!(
                    name.as_str(),
                    "target" | "node_modules" | ".git" | "dist" | ".cache"
                ) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            // skip likely binary by extension
            if let Some(ext) = path.extension().and_then(|x| x.to_str()) {
                if matches!(
                    ext.to_lowercase().as_str(),
                    "exe" | "dll" | "so" | "png" | "jpg" | "zip" | "pdf" | "pdb" | "rlib"
                ) {
                    continue;
                }
            }
            let meta = e.metadata().ok();
            if meta.as_ref().map(|m| m.len() > 512_000).unwrap_or(true) {
                continue;
            }
            if let Ok(text) = fs::read_to_string(&path) {
                for (i, line) in text.lines().enumerate() {
                    if line.to_lowercase().contains(&needle_l) {
                        let rel = path.strip_prefix(root).unwrap_or(&path);
                        rows.push(vec![
                            rel.display().to_string(),
                            (i + 1).to_string(),
                            truncate(line.trim(), 80),
                        ]);
                        if rows.len() >= max_hits {
                            break;
                        }
                    }
                }
            }
        }
    }

    Ok(Value::table(
        vec!["file".into(), "line".into(), "text".into()],
        rows,
    ))
}

pub fn file_stat(path: &Path) -> LumenResult<Value> {
    let meta =
        fs::metadata(path).map_err(|e| LumenError::Other(format!("{}: {e}", path.display())))?;
    let mut rec = std::collections::BTreeMap::new();
    rec.insert("path".into(), Value::string(path.display().to_string()));
    rec.insert(
        "type".into(),
        Value::string(if meta.is_dir() {
            "dir"
        } else if meta.is_file() {
            "file"
        } else {
            "other"
        }),
    );
    rec.insert("size".into(), Value::Int(meta.len() as i64));
    rec.insert("size_h".into(), Value::string(format_size(meta.len())));
    if let Ok(modified) = meta.modified() {
        if let Ok(elapsed) = SystemTime::now().duration_since(modified) {
            rec.insert(
                "modified_ago_s".into(),
                Value::Int(elapsed.as_secs() as i64),
            );
        }
    }
    rec.insert(
        "readonly".into(),
        Value::Bool(meta.permissions().readonly()),
    );
    Ok(Value::Record(rec))
}

pub fn print_evolve_help() {
    theme::print_box(
        "Evolve the Lumen platform",
        &[
            "Doctrine: Perci = tool · PHI/NEMO/GROK = full mind · human = evidence gate.",
            "Never train cloud model weights from Lumen. Train only Perci .pwgt offline.",
            "",
            "0. pulse                     - mesh health (mind, keys, perci, nexus)",
            "1. api key xai save          - durable GROK key (never lost on restart)",
            "2. api key openrouter save   - durable NEMO key",
            "3. api grok  +  api hybrid   - GROK mind + Perci first-hop",
            "4. drive                     - M4 daily board (prefer mind · next tip)",
            "5. drive go <goal>           - preferred mind + M3 conductor",
            "6. quest start / cycle       - H3 research · cycle --smith --dual",
            "7. constitution              - H4 binding law for every mind",
            "8. selfmod propose|apply     - gated self-mod · auto-revert on fail",
            "9. drive go / flow eval / teach / snapshot",
            "",
            "Presets: api nemo | hybrid-nemo | grok | hybrid-grok | phi | hybrid-phi",
            "Also:   api hybrid (keep mind) | perci | off | api key openrouter|xai save",
            "Tool:   perci classify | perci ask | perci status",
            "",
            "discover  - full capability map",
            "caps      - what is gated vs open right now",
        ],
    );
}

fn format_size(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if n >= GB {
        format!("{:.1}G", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1}M", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1}K", n as f64 / KB as f64)
    } else {
        format!("{n}B")
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}
