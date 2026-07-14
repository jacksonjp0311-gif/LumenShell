//! Power command surface — interconnected, structured, evolvable (v0.5).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::commands::{Command, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::living;
use crate::permissions::Scope;
use crate::recipe::Recipe;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;
use crate::value::Value;

pub fn register_power(reg: &mut CommandRegistry) {
    reg.register(Box::new(PulseCmd));
    reg.register(Box::new(InventoryCmd));
    reg.register(Box::new(MapCmd));
    reg.register(Box::new(DiscoverCmd));
    reg.register(Box::new(CapsCmd));
    reg.register(Box::new(EvolveCmd));
    reg.register(Box::new(FindCmd));
    reg.register(Box::new(TreeCmd));
    reg.register(Box::new(SearchCmd));
    reg.register(Box::new(CatCmd));
    reg.register(Box::new(WriteCmd));
    reg.register(Box::new(MkdirCmd));
    reg.register(Box::new(RmCmd));
    reg.register(Box::new(CpCmd));
    reg.register(Box::new(MvCmd));
    reg.register(Box::new(TouchCmd));
    reg.register(Box::new(StatCmd));
    reg.register(Box::new(HeadCmd));
    reg.register(Box::new(CountCmd));
    reg.register(Box::new(ProcsCmd));
    reg.register(Box::new(JsonCmd));
    reg.register(Box::new(GetCmd));
    reg.register(Box::new(WhereCmd));
    reg.register(Box::new(LastCmd));
    reg.register(Box::new(TableCmd));
    reg.register(Box::new(RememberCmd));
    reg.register(Box::new(RecallCmd));
    reg.register(Box::new(ForgetCmd));
    reg.register(Box::new(NoteCmd));
    reg.register(Box::new(CortexCmd));
    reg.register(Box::new(CtxCmd));
    reg.register(Box::new(RecipeCmd));
    reg.register(Box::new(PinCmd));
    reg.register(Box::new(JumpCmd));
    reg.register(Box::new(HttpCmd));
    reg.register(Box::new(TimeCmd));
    reg.register(Box::new(WatchCmd));
    reg.register(Box::new(ProjectCmd));
    reg.register(Box::new(TodoCmd));
    reg.register(Box::new(SnapshotCmd));
    reg.register(Box::new(RevertCmd));
    reg.register(Box::new(MindCmd));
}

fn set_last(session: &mut ShellSession, v: Value) {
    session.last_value = Some(v);
}

fn render_last(session: &mut ShellSession, v: Value) {
    set_last(session, v.clone());
    crate::mind::render_cybernetic(session, "result", &v);
}

fn resolve_path(session: &ShellSession, p: &str) -> PathBuf {
    let path = PathBuf::from(p);
    if path.is_absolute() {
        path
    } else {
        session.cwd.join(path)
    }
}

// ── living ───────────────────────────────────────────────────────────

struct PulseCmd;
impl Command for PulseCmd {
    fn name(&self) -> &str {
        "pulse"
    }
    fn summary(&self) -> &str {
        "Living system pulse — all interconnects"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let v = living::pulse(s)?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct InventoryCmd;
impl Command for InventoryCmd {
    fn name(&self) -> &str {
        "inventory"
    }
    fn aliases(&self) -> &[&str] {
        &["inv"]
    }
    fn summary(&self) -> &str {
        "Structured inventory of machine + session"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::System).ok(); // soft: still show session bits
        let v = living::inventory(s)?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct MapCmd;
impl Command for MapCmd {
    fn name(&self) -> &str {
        "map"
    }
    fn summary(&self) -> &str {
        "Map of living session connections"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        // map is pulse + mesh hybrid
        let v = living::pulse(s)?;
        println!("{}", LumenTheme::heading().paint("Session map"));
        v.render();
        set_last(s, v);
        println!(
            "  {} agents:{} jobs:{} mem:{} recipes:{} pins:{}",
            LumenTheme::muted().paint("links"),
            s.agents.channels.len(),
            s.jobs.list().len(),
            s.memory.entries.len(),
            s.recipes.recipes.len(),
            s.pins.len()
        );
        Ok(CommandOutput::ok())
    }
}

struct DiscoverCmd;
impl Command for DiscoverCmd {
    fn name(&self) -> &str {
        "discover"
    }
    fn summary(&self) -> &str {
        "Discover all capability areas"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let v = living::capabilities(s);
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct CapsCmd;
impl Command for CapsCmd {
    fn name(&self) -> &str {
        "caps"
    }
    fn aliases(&self) -> &[&str] {
        &["capabilities"]
    }
    fn summary(&self) -> &str {
        "What is open vs gated right now"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let v = living::capabilities(s);
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct EvolveCmd;
impl Command for EvolveCmd {
    fn name(&self) -> &str {
        "evolve"
    }
    fn summary(&self) -> &str {
        "How to evolve systems with LumenShell"
    }
    fn run(&self, _a: &[String], _s: &mut ShellSession) -> LumenResult<CommandOutput> {
        living::print_evolve_help();
        Ok(CommandOutput::ok())
    }
}

// ── files ────────────────────────────────────────────────────────────

struct FindCmd;
impl Command for FindCmd {
    fn name(&self) -> &str {
        "find"
    }
    fn summary(&self) -> &str {
        "Find files by name under cwd"
    }
    fn help(&self) -> &str {
        "find <name-part> [max]"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let needle = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("find <name>".into()))?;
        let max = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(80);
        let v = living::find_files(&s.cwd, needle, max)?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct TreeCmd;
impl Command for TreeCmd {
    fn name(&self) -> &str {
        "tree"
    }
    fn summary(&self) -> &str {
        "Directory tree"
    }
    fn help(&self) -> &str {
        "tree [path] [depth]"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let path = args
            .first()
            .map(|p| resolve_path(s, p))
            .unwrap_or_else(|| s.cwd.clone());
        let depth = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(3usize);
        let text = living::tree(&path, depth, 200);
        print!("{text}");
        set_last(s, Value::string(text));
        Ok(CommandOutput::ok())
    }
}

struct SearchCmd;
impl Command for SearchCmd {
    fn name(&self) -> &str {
        "search"
    }
    fn aliases(&self) -> &[&str] {
        &["grep", "rg"]
    }
    fn summary(&self) -> &str {
        "Search file contents under cwd"
    }
    fn help(&self) -> &str {
        "search <text> [max_hits]"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let needle = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("search <text>".into()))?;
        let max = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(50);
        let v = living::search_content(&s.cwd, needle, max)?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct CatCmd;
impl Command for CatCmd {
    fn name(&self) -> &str {
        "cat"
    }
    fn aliases(&self) -> &[&str] {
        &["read", "type"]
    }
    fn summary(&self) -> &str {
        "Read a file"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("cat <file>".into()))?;
        let path = resolve_path(s, p);
        let text = fs::read_to_string(&path)
            .map_err(|e| LumenError::Other(format!("{}: {e}", path.display())))?;
        print!("{text}");
        if !text.ends_with('\n') {
            println!();
        }
        set_last(s, Value::string(text));
        Ok(CommandOutput::ok())
    }
}

struct WriteCmd;
impl Command for WriteCmd {
    fn name(&self) -> &str {
        "write"
    }
    fn summary(&self) -> &str {
        "Write text to a file"
    }
    fn help(&self) -> &str {
        "write <file> <text...>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "write <file> <text...>"));
        }
        let path = resolve_path(s, &args[0]);
        let text = args[1..].join(" ");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, text.as_bytes())?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!(
                "wrote {} bytes -> {}",
                text.len(),
                path.display()
            ))
        );
        Ok(CommandOutput::ok())
    }
}

struct MkdirCmd;
impl Command for MkdirCmd {
    fn name(&self) -> &str {
        "mkdir"
    }
    fn summary(&self) -> &str {
        "Create directory"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("mkdir <path>".into()))?;
        let path = resolve_path(s, p);
        fs::create_dir_all(&path)?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("mkdir {}", path.display()))
        );
        Ok(CommandOutput::ok())
    }
}

struct RmCmd;
impl Command for RmCmd {
    fn name(&self) -> &str {
        "rm"
    }
    fn aliases(&self) -> &[&str] {
        &["del"]
    }
    fn summary(&self) -> &str {
        "Remove file (governed)"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("rm <path>".into()))?;
        let path = resolve_path(s, p);
        let risk = crate::governance::Governance::classify_risk(&format!("rm {}", path.display()));
        if risk == crate::governance::RiskLevel::Destructive && s.governance.confirm_destructive {
            // soft confirm via print — interactive already handled elsewhere; require explicit -f
            if !args.iter().any(|a| a == "-f" || a == "--force") {
                return Ok(CommandOutput::err(
                    1,
                    format!("refusing rm without -f (destructive): {}", path.display()),
                ));
            }
        }
        if path.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("removed {}", path.display()))
        );
        Ok(CommandOutput::ok())
    }
}

struct CpCmd;
impl Command for CpCmd {
    fn name(&self) -> &str {
        "cp"
    }
    fn aliases(&self) -> &[&str] {
        &["copy"]
    }
    fn summary(&self) -> &str {
        "Copy file"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "cp <src> <dst>"));
        }
        let src = resolve_path(s, &args[0]);
        let dst = resolve_path(s, &args[1]);
        fs::copy(&src, &dst).map_err(|e| LumenError::Other(format!("cp: {e}")))?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("{} -> {}", src.display(), dst.display()))
        );
        Ok(CommandOutput::ok())
    }
}

struct MvCmd;
impl Command for MvCmd {
    fn name(&self) -> &str {
        "mv"
    }
    fn aliases(&self) -> &[&str] {
        &["move"]
    }
    fn summary(&self) -> &str {
        "Move/rename path"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "mv <src> <dst>"));
        }
        let src = resolve_path(s, &args[0]);
        let dst = resolve_path(s, &args[1]);
        fs::rename(&src, &dst).map_err(|e| LumenError::Other(format!("mv: {e}")))?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("{} -> {}", src.display(), dst.display()))
        );
        Ok(CommandOutput::ok())
    }
}

struct TouchCmd;
impl Command for TouchCmd {
    fn name(&self) -> &str {
        "touch"
    }
    fn summary(&self) -> &str {
        "Create empty file or update mtime"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("touch <file>".into()))?;
        let path = resolve_path(s, p);
        if !path.exists() {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, b"")?;
        } else {
            let _ = filetime_touch(&path);
        }
        Ok(CommandOutput::ok())
    }
}

fn filetime_touch(path: &Path) -> std::io::Result<()> {
    // portable: rewrite same contents
    let data = fs::read(path)?;
    fs::write(path, data)
}

struct StatCmd;
impl Command for StatCmd {
    fn name(&self) -> &str {
        "stat"
    }
    fn summary(&self) -> &str {
        "File metadata"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("stat <path>".into()))?;
        let v = living::file_stat(&resolve_path(s, p))?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct HeadCmd;
impl Command for HeadCmd {
    fn name(&self) -> &str {
        "head"
    }
    fn summary(&self) -> &str {
        "First N lines of a file"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let p = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("head <file> [n]".into()))?;
        let n: usize = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(20);
        let text = fs::read_to_string(resolve_path(s, p))?;
        let out: String = text.lines().take(n).map(|l| format!("{l}\n")).collect();
        print!("{out}");
        set_last(s, Value::string(out));
        Ok(CommandOutput::ok())
    }
}

struct CountCmd;
impl Command for CountCmd {
    fn name(&self) -> &str {
        "count"
    }
    fn aliases(&self) -> &[&str] {
        &["wc"]
    }
    fn summary(&self) -> &str {
        "Count lines in file or last value rows"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if let Some(p) = args.first() {
            s.permissions.require(Scope::Filesystem)?;
            let text = fs::read_to_string(resolve_path(s, p))?;
            let lines = text.lines().count();
            let words = text.split_whitespace().count();
            let bytes = text.len();
            let v = Value::from_pairs([
                ("lines".into(), lines.to_string()),
                ("words".into(), words.to_string()),
                ("bytes".into(), bytes.to_string()),
            ]);
            render_last(s, v);
        } else if let Some(ref v) = s.last_value {
            println!("{}", LumenTheme::accent().paint(v.len().to_string()));
        } else {
            return Ok(CommandOutput::err(
                1,
                "count <file>  or run a table command first",
            ));
        }
        Ok(CommandOutput::ok())
    }
}

// ── process / net extras ─────────────────────────────────────────────

struct ProcsCmd;
impl Command for ProcsCmd {
    fn name(&self) -> &str {
        "procs"
    }
    fn aliases(&self) -> &[&str] {
        &["ps"]
    }
    fn summary(&self) -> &str {
        "List processes (structured)"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Process)?;
        let limit = args.first().and_then(|x| x.parse().ok()).unwrap_or(30);
        let v = living::list_procs(limit)?;
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct HttpCmd;
impl Command for HttpCmd {
    fn name(&self) -> &str {
        "http"
    }
    fn aliases(&self) -> &[&str] {
        &["curl", "fetch"]
    }
    fn summary(&self) -> &str {
        "HTTP GET (simple)"
    }
    fn help(&self) -> &str {
        "http get <url>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Network)?;
        let url = if args.first().map(|s| s.as_str()) == Some("get") {
            args.get(1)
        } else {
            args.first()
        }
        .ok_or_else(|| LumenError::InvalidArgs("http get <url>".into()))?;

        // Use platform curl if present for simplicity (no reqwest dep).
        let output = std::process::Command::new("curl")
            .args(["-sS", "-L", "--max-time", "20", url])
            .output()
            .map_err(|e| {
                LumenError::Other(format!(
                    "curl not available ({e}). Install curl or use net tools."
                ))
            })?;
        let body = String::from_utf8_lossy(&output.stdout).into_owned();
        let code = output.status.code().unwrap_or(1);
        // try parse json
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&body) {
            let v = Value::from_json(&j);
            render_last(s, v);
        } else {
            let preview = if body.len() > 4000 {
                format!("{}…\n({} bytes)", &body[..4000], body.len())
            } else {
                body.clone()
            };
            println!("{preview}");
            set_last(s, Value::string(body));
        }
        Ok(CommandOutput {
            exit_code: code,
            message: None,
        })
    }
}

// ── structured data ──────────────────────────────────────────────────

struct JsonCmd;
impl Command for JsonCmd {
    fn name(&self) -> &str {
        "json"
    }
    fn summary(&self) -> &str {
        "Parse JSON file or string into structured value"
    }
    fn help(&self) -> &str {
        "json <file>  |  json -- <json-text>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "json <file>|-- <text>"));
        }
        let text = if args[0] == "--" {
            args[1..].join(" ")
        } else {
            s.permissions.require(Scope::Filesystem)?;
            fs::read_to_string(resolve_path(s, &args[0]))?
        };
        let j: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| LumenError::Other(format!("json parse: {e}")))?;
        let v = Value::from_json(&j);
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct GetCmd;
impl Command for GetCmd {
    fn name(&self) -> &str {
        "get"
    }
    fn summary(&self) -> &str {
        "Get field from last structured value"
    }
    fn help(&self) -> &str {
        "get <path>   e.g. get name  or  get 0.path"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let path = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("get <path>".into()))?;
        let Some(ref last) = s.last_value else {
            return Ok(CommandOutput::err(
                1,
                "no last value — run a structured command first",
            ));
        };
        match last.get_path(path) {
            Some(v) => {
                v.render();
                // don't replace last with scalar unless useful — keep table, store pick? replace
                set_last(s, v);
            }
            None => {
                return Ok(CommandOutput::err(1, format!("path not found: {path}")));
            }
        }
        Ok(CommandOutput::ok())
    }
}

struct WhereCmd;
impl Command for WhereCmd {
    fn name(&self) -> &str {
        "where"
    }
    fn aliases(&self) -> &[&str] {
        &["filter"]
    }
    fn summary(&self) -> &str {
        "Filter last table/list by column contains"
    }
    fn help(&self) -> &str {
        "where <column> <text>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "where <column> <text>"));
        }
        let Some(ref last) = s.last_value else {
            return Ok(CommandOutput::err(1, "no last value to filter"));
        };
        let v = last.where_contains(&args[0], &args[1]);
        render_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct LastCmd;
impl Command for LastCmd {
    fn name(&self) -> &str {
        "last"
    }
    fn summary(&self) -> &str {
        "Show last structured value"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        match &s.last_value {
            Some(v) => v.render(),
            None => println!("{}", LumenTheme::muted().paint("(no last value)")),
        }
        Ok(CommandOutput::ok())
    }
}

struct TableCmd;
impl Command for TableCmd {
    fn name(&self) -> &str {
        "table"
    }
    fn summary(&self) -> &str {
        "Render last value as table (if possible)"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        match &s.last_value {
            Some(v) => v.render(),
            None => println!("{}", LumenTheme::muted().paint("(no last value)")),
        }
        Ok(CommandOutput::ok())
    }
}

// ── memory / context / recipes ───────────────────────────────────────

struct RememberCmd;
impl Command for RememberCmd {
    fn name(&self) -> &str {
        "remember"
    }
    fn summary(&self) -> &str {
        "Store a durable fact (token saver)"
    }
    fn help(&self) -> &str {
        "remember <key> <value...>   or remember key=value"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "remember <key> <value>"));
        }
        let (key, value) = if args.len() == 1 && args[0].contains('=') {
            let (k, v) = args[0].split_once('=').unwrap();
            (k.to_string(), v.to_string())
        } else if args.len() >= 2 {
            (args[0].clone(), args[1..].join(" "))
        } else {
            return Ok(CommandOutput::err(1, "remember <key> <value>"));
        };
        s.memory.remember(&key, &value, vec![]);
        s.memory.save()?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("remembered {key}"))
        );
        Ok(CommandOutput::ok())
    }
}

struct RecallCmd;
impl Command for RecallCmd {
    fn name(&self) -> &str {
        "recall"
    }
    fn summary(&self) -> &str {
        "Recall memories (optional query)"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let q = args.first().map(|s| s.as_str());
        let v = s.memory.as_table(q);
        s.memory.print_recall(q);
        set_last(s, v);
        Ok(CommandOutput::ok())
    }
}

struct ForgetCmd;
impl Command for ForgetCmd {
    fn name(&self) -> &str {
        "forget"
    }
    fn summary(&self) -> &str {
        "Forget a memory key"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let key = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("forget <key>".into()))?;
        if s.memory.forget(key) {
            s.memory.save()?;
            println!(
                "{}",
                LumenTheme::success_style().paint(format!("forgot {key}"))
            );
        } else {
            println!("{}", LumenTheme::muted().paint("key not found"));
        }
        Ok(CommandOutput::ok())
    }
}

struct NoteCmd;
impl Command for NoteCmd {
    fn name(&self) -> &str {
        "note"
    }
    fn summary(&self) -> &str {
        "Quick timestamped note into memory"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "note <text>"));
        }
        let text = args.join(" ");
        let key = format!("note-{}", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        s.memory.remember(&key, &text, vec!["note".into()]);
        s.memory.save()?;
        // Mirror short notes into cortex (selective — same filters apply)
        let _ = s.cortex.remember(
            crate::cortex_mem::EventKind::Note,
            &text,
            "human",
            vec!["note".into()],
        );
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("noted as {key}"))
        );
        Ok(CommandOutput::ok())
    }
}

/// Cortex — selective persistent memory (inspired by Desktop/Cortex).
struct CortexCmd;
impl Command for CortexCmd {
    fn name(&self) -> &str {
        "cortex"
    }
    fn aliases(&self) -> &[&str] {
        &["hippo", "hippocampus"]
    }
    fn summary(&self) -> &str {
        "Cortex memory — selective, persistent, no errors/code dumps"
    }
    fn help(&self) -> &str {
        "cortex                 recent memories\n\
         cortex search <q>      query memories\n\
         cortex remember <text> store an insight/decision\n\
         cortex insight <text>  store as insight\n\
         cortex prefer <text>   store a preference\n\
         cortex clear           wipe cortex (asks confirm via typing clear)\n\
         cortex path            show storage path\n\
         cortex status          counts + mind voice"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            s.cortex.print_recent(12);
            return Ok(CommandOutput::ok());
        }
        match args[0].to_lowercase().as_str() {
            "status" | "st" => {
                println!("{}", LumenTheme::heading().paint("Cortex"));
                println!(
                    "  {} {}",
                    LumenTheme::muted().paint("events "),
                    LumenTheme::aloe_style().paint(s.cortex.events.len().to_string())
                );
                println!(
                    "  {} {}",
                    LumenTheme::muted().paint("voice  "),
                    LumenTheme::aloe_bold().paint(s.mind_name())
                );
                if let Ok(home) = crate::cortex_mem::CortexMemory::home() {
                    println!(
                        "  {} {}",
                        LumenTheme::muted().paint("path   "),
                        LumenTheme::body().paint(home.display().to_string())
                    );
                }
                println!(
                    "  {}",
                    LumenTheme::muted()
                        .paint("selective · no errors · no running code · survives close")
                );
            }
            "path" => {
                let home = crate::cortex_mem::CortexMemory::home()?;
                println!("{}", LumenTheme::body().paint(home.display().to_string()));
            }
            "search" | "find" | "q" | "query" => {
                let q = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
                if q.is_empty() {
                    return Ok(CommandOutput::err(1, "cortex search <query>"));
                }
                let hits = s.cortex.query(&q, 16);
                if hits.is_empty() {
                    println!("{}", LumenTheme::muted().paint("(no cortex hits)"));
                } else {
                    println!(
                        "{}",
                        LumenTheme::heading().paint(format!("Cortex · \"{q}\""))
                    );
                    for e in hits {
                        println!(
                            "  {}  {}",
                            LumenTheme::accent().paint(format!("{:<10}", e.kind.as_str())),
                            LumenTheme::aloe_style().paint(&e.text)
                        );
                    }
                }
            }
            "remember" | "mem" | "add" => {
                let text = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
                if text.is_empty() {
                    return Ok(CommandOutput::err(1, "cortex remember <text>"));
                }
                let ok = s.cortex.remember(
                    crate::cortex_mem::EventKind::Note,
                    &text,
                    "human",
                    vec!["manual".into()],
                )?;
                if ok {
                    println!("{}", LumenTheme::aloe_style().paint("∴ cortex retained"));
                } else {
                    println!(
                        "{}",
                        LumenTheme::muted()
                            .paint("rejected (empty / code-like / error-like / too long / dup)")
                    );
                }
            }
            "insight" | "idea" => {
                let text = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
                if text.is_empty() {
                    return Ok(CommandOutput::err(1, "cortex insight <text>"));
                }
                let ok = s.cortex.remember(
                    crate::cortex_mem::EventKind::Insight,
                    &text,
                    &s.mind_name(),
                    vec!["manual".into()],
                )?;
                println!(
                    "{}",
                    if ok {
                        LumenTheme::aloe_style().paint("∴ insight retained")
                    } else {
                        LumenTheme::muted().paint("rejected by selective filters")
                    }
                );
            }
            "prefer" | "preference" | "pref" => {
                let text = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
                if text.is_empty() {
                    return Ok(CommandOutput::err(1, "cortex prefer <text>"));
                }
                let ok = s.cortex.remember(
                    crate::cortex_mem::EventKind::Preference,
                    &text,
                    "human",
                    vec!["pref".into()],
                )?;
                println!(
                    "{}",
                    if ok {
                        LumenTheme::aloe_style().paint("∴ preference retained")
                    } else {
                        LumenTheme::muted().paint("rejected by selective filters")
                    }
                );
            }
            "decision" | "dec" => {
                let text = args.get(1..).map(|a| a.join(" ")).unwrap_or_default();
                if text.is_empty() {
                    return Ok(CommandOutput::err(1, "cortex decision <text>"));
                }
                let ok = s.cortex.remember(
                    crate::cortex_mem::EventKind::Decision,
                    &text,
                    "human",
                    vec!["decision".into()],
                )?;
                println!(
                    "{}",
                    if ok {
                        LumenTheme::aloe_style().paint("∴ decision retained")
                    } else {
                        LumenTheme::muted().paint("rejected by selective filters")
                    }
                );
            }
            "clear" | "wipe" | "reset" => {
                if args.get(1).map(|s| s.as_str()) != Some("confirm") {
                    println!(
                        "{}",
                        LumenTheme::warn_style()
                            .paint("cortex clear confirm  — permanently wipes cortex events")
                    );
                    return Ok(CommandOutput::ok());
                }
                s.cortex.events.clear();
                s.cortex.save_all()?;
                println!("{}", LumenTheme::muted().paint("cortex wiped"));
            }
            "help" | "?" => {
                println!("{}", self.help());
            }
            "list" | "ls" | "recent" => {
                let n = args.get(1).and_then(|x| x.parse().ok()).unwrap_or(12);
                s.cortex.print_recent(n);
            }
            other => {
                // bare query: cortex something → search
                let q = if args.len() == 1 {
                    other.to_string()
                } else {
                    args.join(" ")
                };
                let hits = s.cortex.query(&q, 12);
                if hits.is_empty() {
                    s.cortex.print_recent(8);
                } else {
                    for e in hits {
                        println!(
                            "  {}  {}",
                            LumenTheme::accent().paint(format!("{:<10}", e.kind.as_str())),
                            LumenTheme::aloe_style().paint(&e.text)
                        );
                    }
                }
            }
        }
        Ok(CommandOutput::ok())
    }
}

struct CtxCmd;
impl Command for CtxCmd {
    fn name(&self) -> &str {
        "ctx"
    }
    fn aliases(&self) -> &[&str] {
        &["context"]
    }
    fn summary(&self) -> &str {
        "Context pack — compress system for AI (token saver)"
    }
    fn help(&self) -> &str {
        "ctx show | ctx snap|export [path]"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let sub = args.first().map(|s| s.as_str()).unwrap_or("show");
        match sub {
            "show" | "print" => {
                crate::context::print_context(s);
            }
            "snap" | "export" | "save" => {
                let path = args.get(1).map(|s| s.as_str());
                let dest = crate::context::export_context(s, path)?;
                println!(
                    "{}",
                    LumenTheme::success_style()
                        .paint(format!("context pack -> {}", dest.display()))
                );
            }
            "help" => {
                println!(
                    "{}",
                    LumenTheme::muted().paint("ctx show | ctx export [path]")
                );
            }
            _ => {
                // treat as show
                crate::context::print_context(s);
            }
        }
        Ok(CommandOutput::ok())
    }
}

struct RecipeCmd;
impl Command for RecipeCmd {
    fn name(&self) -> &str {
        "recipe"
    }
    fn aliases(&self) -> &[&str] {
        &["recipes", "playbook"]
    }
    fn summary(&self) -> &str {
        "Named multi-step evolutions"
    }
    fn help(&self) -> &str {
        "recipe list\nrecipe show <name>\nrecipe run <name>\nrecipe save <name> <step;step;...>\nrecipe delete <name>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            s.recipes.print_list();
            set_last(s, s.recipes.as_table());
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "list" | "ls" => {
                s.recipes.print_list();
                set_last(s, s.recipes.as_table());
            }
            "show" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("recipe show <name>".into()))?;
                let r = s
                    .recipes
                    .get(name)
                    .ok_or_else(|| LumenError::Other(format!("no recipe: {name}")))?;
                println!("{}", LumenTheme::heading().paint(&r.name));
                if !r.description.is_empty() {
                    println!("{}", LumenTheme::muted().paint(&r.description));
                }
                for (i, step) in r.steps.iter().enumerate() {
                    println!(
                        "  {}  {}",
                        LumenTheme::accent().paint(format!("{}.", i + 1)),
                        LumenTheme::body().paint(step)
                    );
                }
            }
            "run" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("recipe run <name>".into()))?;
                let steps = s
                    .recipes
                    .get(name)
                    .ok_or_else(|| LumenError::Other(format!("no recipe: {name}")))?
                    .steps
                    .clone();
                println!(
                    "{} {}",
                    LumenTheme::heading().paint("recipe"),
                    LumenTheme::accent().paint(name.as_str())
                );
                // Execution is done by caller via session flag — we run steps here using process re-entry marker
                s.pending_recipe_steps = Some(steps);
                // The REPL/process_line will drain these after command returns if we handle in dispatch
                // Simpler: run inline by returning special — actually call process from shell is circular.
                // Use a callback on session: execute in run() by importing repl::process_line
            }
            "save" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("recipe save <name> <steps>".into()))?;
                let rest = args[2..].join(" ");
                if rest.is_empty() {
                    return Ok(CommandOutput::err(
                        1,
                        "recipe save <name> <step1; step2; ...>",
                    ));
                }
                let steps: Vec<String> = rest
                    .split(';')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if steps.is_empty() {
                    return Ok(CommandOutput::err(1, "no steps provided"));
                }
                let recipe = Recipe {
                    name: name.clone(),
                    description: String::new(),
                    steps,
                    tags: vec![],
                };
                s.recipes.save_recipe(recipe)?;
                println!(
                    "{}",
                    LumenTheme::success_style().paint(format!("saved recipe {name}"))
                );
            }
            "delete" | "rm" => {
                let name = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("recipe delete <name>".into()))?;
                if s.recipes.delete(name)? {
                    println!(
                        "{}",
                        LumenTheme::success_style().paint(format!("deleted {name}"))
                    );
                } else {
                    println!("{}", LumenTheme::muted().paint("not found"));
                }
            }
            // bare name => run
            name if s.recipes.get(name).is_some() => {
                let steps = s.recipes.get(name).unwrap().steps.clone();
                s.pending_recipe_steps = Some(steps);
            }
            other => {
                return Ok(CommandOutput::err(
                    1,
                    format!("unknown recipe subcommand: {other}"),
                ));
            }
        }
        Ok(CommandOutput::ok())
    }
}

// ── pins / project / todo / time / watch ─────────────────────────────

struct PinCmd;
impl Command for PinCmd {
    fn name(&self) -> &str {
        "pin"
    }
    fn summary(&self) -> &str {
        "Pin a path for quick jump"
    }
    fn help(&self) -> &str {
        "pin [name] [path]  |  pin list"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() || args[0] == "list" {
            if s.pins.is_empty() {
                println!("{}", LumenTheme::muted().paint("(no pins)"));
            } else {
                for (k, v) in &s.pins {
                    println!(
                        "  {}  {}",
                        LumenTheme::accent().paint(format!("{k:<12}")),
                        LumenTheme::body().paint(v.as_str())
                    );
                }
            }
            return Ok(CommandOutput::ok());
        }
        let name = &args[0];
        let path = args
            .get(1)
            .map(|p| resolve_path(s, p).display().to_string())
            .unwrap_or_else(|| s.cwd.display().to_string());
        s.pins.insert(name.clone(), path.clone());
        s.save_pins()?;
        println!(
            "{}",
            LumenTheme::success_style().paint(format!("pinned {name} -> {path}"))
        );
        Ok(CommandOutput::ok())
    }
}

struct JumpCmd;
impl Command for JumpCmd {
    fn name(&self) -> &str {
        "jump"
    }
    fn aliases(&self) -> &[&str] {
        &["z", "go"]
    }
    fn summary(&self) -> &str {
        "Jump to a pin or recent dir"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let name = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("jump <pin>".into()))?;
        if let Some(p) = s.pins.get(name) {
            let path = PathBuf::from(p);
            s.set_cwd(path)?;
            println!(
                "{}",
                LumenTheme::success_style().paint(format!("-> {}", s.cwd.display()))
            );
            return Ok(CommandOutput::ok());
        }
        // try recent dirs
        if let Some(d) = s
            .prefs
            .recent_dirs
            .iter()
            .rev()
            .find(|d| d.contains(name.as_str()))
        {
            s.set_cwd(PathBuf::from(d))?;
            println!(
                "{}",
                LumenTheme::success_style().paint(format!("-> {}", s.cwd.display()))
            );
            return Ok(CommandOutput::ok());
        }
        Ok(CommandOutput::err(
            1,
            format!("no pin or recent dir matching '{name}'"),
        ))
    }
}

struct ProjectCmd;
impl Command for ProjectCmd {
    fn name(&self) -> &str {
        "project"
    }
    fn aliases(&self) -> &[&str] {
        &["proj"]
    }
    fn summary(&self) -> &str {
        "Detect project type and key files"
    }
    fn run(&self, _a: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        let pack = crate::context::build_context_pack(s);
        // print only project section-ish via inventory markers
        let inv = living::inventory(s)?;
        render_last(s, inv);
        let _ = pack;
        Ok(CommandOutput::ok())
    }
}

struct TodoCmd;
impl Command for TodoCmd {
    fn name(&self) -> &str {
        "todo"
    }
    fn summary(&self) -> &str {
        "Session todo list"
    }
    fn help(&self) -> &str {
        "todo | todo add <text> | todo done <n> | todo clear"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() || args[0] == "list" {
            if s.todos.is_empty() {
                println!("{}", LumenTheme::muted().paint("(no todos)"));
            } else {
                for (i, t) in s.todos.iter().enumerate() {
                    let mark = if t.done { "x" } else { " " };
                    println!(
                        "  {} {}  {}",
                        LumenTheme::muted().paint(format!("{}.", i + 1)),
                        LumenTheme::accent().paint(format!("[{mark}]")),
                        LumenTheme::body().paint(&t.text)
                    );
                }
            }
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "add" => {
                let text = args[1..].join(" ");
                if text.is_empty() {
                    return Ok(CommandOutput::err(1, "todo add <text>"));
                }
                s.todos.push(crate::shell::TodoItem { text, done: false });
                println!("{}", LumenTheme::success_style().paint("added"));
            }
            "done" | "check" => {
                let n: usize = args
                    .get(1)
                    .and_then(|x| x.parse().ok())
                    .ok_or_else(|| LumenError::InvalidArgs("todo done <n>".into()))?;
                if let Some(t) = s.todos.get_mut(n.wrapping_sub(1)) {
                    t.done = true;
                    println!("{}", LumenTheme::success_style().paint("done"));
                } else {
                    return Ok(CommandOutput::err(1, "invalid index"));
                }
            }
            "clear" => {
                s.todos.clear();
                println!("{}", LumenTheme::muted().paint("cleared"));
            }
            _ => {
                // treat whole as add
                let text = args.join(" ");
                s.todos.push(crate::shell::TodoItem { text, done: false });
            }
        }
        Ok(CommandOutput::ok())
    }
}

struct TimeCmd;
impl Command for TimeCmd {
    fn name(&self) -> &str {
        "time"
    }
    fn summary(&self) -> &str {
        "Time a command"
    }
    fn help(&self) -> &str {
        "time <command...>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            return Ok(CommandOutput::err(1, "time <command...>"));
        }
        let line = args.join(" ");
        let start = Instant::now();
        // mark pending single command
        s.pending_recipe_steps = Some(vec![line]);
        s.pending_time_start = Some(start);
        Ok(CommandOutput::ok())
    }
}

struct WatchCmd;
impl Command for WatchCmd {
    fn name(&self) -> &str {
        "watch"
    }
    fn summary(&self) -> &str {
        "Repeat a command on an interval"
    }
    fn help(&self) -> &str {
        "watch <seconds> <command...>   (max 30 iterations in v0.5)"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.len() < 2 {
            return Ok(CommandOutput::err(1, "watch <seconds> <command...>"));
        }
        let secs: f64 = args[0]
            .parse()
            .map_err(|_| LumenError::InvalidArgs("invalid seconds".into()))?;
        let cmd = args[1..].join(" ");
        let mut steps = Vec::new();
        for i in 0..10u32 {
            if i > 0 {
                steps.push(format!("sleep {secs}"));
            }
            steps.push(cmd.clone());
        }
        println!(
            "{}",
            LumenTheme::muted().paint(format!(
                "watch: 10 iterations every {secs}s (Ctrl+C to stop between)"
            ))
        );
        s.pending_recipe_steps = Some(steps);
        Ok(CommandOutput::ok())
    }
}

// ── cybernetic snapshot / revert / mind ──────────────────────────────

struct SnapshotCmd;
impl Command for SnapshotCmd {
    fn name(&self) -> &str {
        "snapshot"
    }
    fn aliases(&self) -> &[&str] {
        &["snap", "checkpoint"]
    }
    fn summary(&self) -> &str {
        "Cybernetic code snapshot (reversible checkpoint)"
    }
    fn help(&self) -> &str {
        "snapshot [label] [note...]\nsnapshot list\nsnapshot show <id>\nsnapshot delete <id>"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let store = crate::snapshot::SnapshotStore::for_workspace(&s.cwd);

        if args.is_empty() {
            // default: create unnamed snap
            let m = store.create(&s.cwd, "auto", "", None)?;
            crate::snapshot::print_manifest_human(&m);
            let mind = format!(
                "```lumen-mind\nLUMEN_MIND v1\nkind: snapshot\nexit: 0\nid: {}\nfiles: {}\nbytes: {}\nlabel: {}\nsummary: cybernetic checkpoint created\n```\n",
                m.id, m.file_count, m.total_bytes, m.label
            );
            if matches!(
                s.mind_mode,
                crate::mind::MindMode::Dual | crate::mind::MindMode::MindOnly
            ) {
                print!("{mind}");
            }
            set_last(
                s,
                Value::from_pairs([
                    ("id".into(), m.id),
                    ("files".into(), m.file_count.to_string()),
                    ("label".into(), m.label),
                ]),
            );
            return Ok(CommandOutput::ok());
        }

        match args[0].as_str() {
            "list" | "ls" => {
                let v = store.as_table()?;
                render_last(s, v);
            }
            "show" => {
                let id = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("snapshot show <id>".into()))?;
                let m = store.get(id)?;
                crate::snapshot::print_manifest_human(&m);
                for f in m.files.iter().take(40) {
                    println!("  {}", LumenTheme::muted().paint(f.as_str()));
                }
                if m.files.len() > 40 {
                    println!(
                        "  {}",
                        LumenTheme::muted().paint(format!("… +{} files", m.files.len() - 40))
                    );
                }
            }
            "delete" | "rm" => {
                let id = args
                    .get(1)
                    .ok_or_else(|| LumenError::InvalidArgs("snapshot delete <id>".into()))?;
                let deleted = store.delete(id)?;
                println!(
                    "{}",
                    LumenTheme::success_style().paint(format!("deleted snapshot {deleted}"))
                );
            }
            "create" | "new" | "take" => {
                let label = args.get(1).map(|s| s.as_str()).unwrap_or("snap");
                let note = if args.len() > 2 {
                    args[2..].join(" ")
                } else {
                    String::new()
                };
                let m = store.create(&s.cwd, label, &note, None)?;
                crate::snapshot::print_manifest_human(&m);
            }
            // snapshot <label> [note...]
            _ => {
                let label = &args[0];
                let note = if args.len() > 1 {
                    args[1..].join(" ")
                } else {
                    String::new()
                };
                let m = store.create(&s.cwd, label, &note, None)?;
                crate::snapshot::print_manifest_human(&m);
                if matches!(
                    s.mind_mode,
                    crate::mind::MindMode::Dual | crate::mind::MindMode::MindOnly
                ) {
                    println!("{}", LumenTheme::muted().paint("─ mind ─"));
                    print!(
                        "```lumen-mind\nLUMEN_MIND v1\nkind: snapshot\nexit: 0\nid: {}\nfiles: {}\nsummary: checkpoint '{}'\n```\n",
                        m.id, m.file_count, m.label
                    );
                }
            }
        }
        Ok(CommandOutput::ok())
    }
}

struct RevertCmd;
impl Command for RevertCmd {
    fn name(&self) -> &str {
        "revert"
    }
    fn aliases(&self) -> &[&str] {
        &["rollback", "restore"]
    }
    fn summary(&self) -> &str {
        "Revert code to a cybernetic snapshot"
    }
    fn help(&self) -> &str {
        "revert <id|label>          restore files (auto safety snap first)\nrevert <id> --force         skip safety snapshot\nrevert list                 list snapshots"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        s.permissions.require(Scope::Filesystem)?;
        let store = crate::snapshot::SnapshotStore::for_workspace(&s.cwd);

        if args.is_empty() || args[0] == "list" || args[0] == "ls" {
            let v = store.as_table()?;
            render_last(s, v);
            println!("{}", LumenTheme::muted().paint("usage: revert <id|label>"));
            return Ok(CommandOutput::ok());
        }

        let id = &args[0];
        let skip_safety = args.iter().any(|a| a == "--force" || a == "-f");

        let (target, safety) = store.revert(&s.cwd, id, skip_safety)?;

        println!("{}", LumenTheme::heading().paint("Reverted"));
        println!(
            "  {} {}",
            LumenTheme::muted().paint("to   "),
            LumenTheme::accent().paint(&target.id)
        );
        println!(
            "  {} {} files restored",
            LumenTheme::muted().paint("data "),
            target.file_count
        );
        if let Some(ref safe) = safety {
            println!(
                "  {} {} (pre-revert safety)",
                LumenTheme::muted().paint("saved"),
                LumenTheme::success_style().paint(&safe.id)
            );
        }
        if matches!(
            s.mind_mode,
            crate::mind::MindMode::Dual | crate::mind::MindMode::MindOnly
        ) {
            println!("{}", LumenTheme::muted().paint("─ mind ─"));
            print!(
                "```lumen-mind\nLUMEN_MIND v1\nkind: revert\nexit: 0\nto: {}\nfiles: {}\nsafety: {}\nsummary: workspace restored to cybernetic snapshot\n```\n",
                target.id,
                target.file_count,
                safety
                    .as_ref()
                    .map(|s| s.id.as_str())
                    .unwrap_or("none")
            );
        }
        set_last(
            s,
            Value::from_pairs([
                ("reverted_to".into(), target.id),
                ("files".into(), target.file_count.to_string()),
            ]),
        );
        Ok(CommandOutput::ok())
    }
}

struct MindCmd;
impl Command for MindCmd {
    fn name(&self) -> &str {
        "mind"
    }
    fn summary(&self) -> &str {
        "Cybernetic mind output mode / compile last result"
    }
    fn help(&self) -> &str {
        "mind                 show mode + compile last value\nmind dual|human|mind set output mode\nmind session          compile living session pulse"
    }
    fn run(&self, args: &[String], s: &mut ShellSession) -> LumenResult<CommandOutput> {
        if args.is_empty() {
            println!(
                "{}  {}",
                LumenTheme::heading().paint("Mind mode"),
                LumenTheme::accent().paint(s.mind_mode.as_str())
            );
            println!(
                "{}",
                LumenTheme::muted()
                    .paint("dual = human view + LUMEN_MIND block (best for AI+human)")
            );
            if let Some(ref v) = s.last_value {
                println!("{}", LumenTheme::muted().paint("─ last result as mind ─"));
                print!("{}", crate::mind::compile_value("last", s.last_exit, v));
            } else {
                print!("{}", crate::mind::compile_session_pulse(s, s.last_exit));
            }
            return Ok(CommandOutput::ok());
        }
        match args[0].as_str() {
            "dual" | "human" | "mind" | "ai" | "on" | "off" | "compact" => {
                let mode = crate::mind::MindMode::parse(&args[0])
                    .ok_or_else(|| LumenError::InvalidArgs("mind dual|human|mind".into()))?;
                s.mind_mode = mode;
                s.config.mind_mode = mode.as_str().into();
                let _ = s.config.save();
                println!(
                    "{}",
                    LumenTheme::success_style().paint(format!("mind mode = {}", mode.as_str()))
                );
            }
            "session" | "pulse" => {
                print!("{}", crate::mind::compile_session_pulse(s, s.last_exit));
            }
            "help" => {
                println!(
                    "{}",
                    LumenTheme::muted().paint("mind | mind dual|human|mind | mind session")
                );
            }
            other => {
                return Ok(CommandOutput::err(
                    1,
                    format!("unknown mind subcommand: {other}"),
                ));
            }
        }
        Ok(CommandOutput::ok())
    }
}
