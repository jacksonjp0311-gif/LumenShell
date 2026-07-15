//! Session state shared across the REPL and commands.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use crate::adaptive::Preferences;
use crate::agents::AgentHub;
use crate::config::Config;
use crate::cortex_mem::CortexMemory;
use crate::error::{LumenError, LumenResult};
use crate::governance::Governance;
use crate::jobs::JobTable;
use crate::learning::LearningStore;
use crate::memory::MemoryStore;
use crate::mind::MindMode;
use crate::permissions::Permissions;
use crate::plugins::PluginRegistry;
use crate::providers::{self, ProviderKind};
use crate::recipe::RecipeBook;
use crate::resolve::ExecEvidence;
use crate::runtime_caps::CapabilityRegistry;
use crate::value::Value;

#[derive(Debug, Clone)]
pub struct TodoItem {
    pub text: String,
    pub done: bool,
}

/// Mutable session for one LumenShell process.
pub struct ShellSession {
    pub config: Config,
    pub governance: Governance,
    pub prefs: Preferences,
    pub cwd: PathBuf,
    pub last_exit: i32,
    pub history: VecDeque<String>,
    pub should_exit: bool,
    pub last_agent: Option<String>,
    pub session_dry_run: Option<bool>,
    pub jobs: JobTable,
    pub plugins: PluginRegistry,
    pub agents: AgentHub,
    pub permissions: Permissions,
    pub vars: HashMap<String, String>,
    pub loop_depth: u32,
    /// Last structured value (for get/where/table/count).
    pub last_value: Option<Value>,
    /// Durable key-value memory (`remember` / `recall`).
    pub memory: MemoryStore,
    /// Cortex-inspired selective episodic memory (persists across sessions).
    pub cortex: CortexMemory,
    /// Recipe book.
    pub recipes: RecipeBook,
    /// Named path pins.
    pub pins: BTreeMap<String, String>,
    /// Session todos.
    pub todos: Vec<TodoItem>,
    /// Steps queued by recipe/watch/time — drained by process_line.
    pub pending_recipe_steps: Option<Vec<String>>,
    pub pending_time_start: Option<Instant>,
    /// Cybernetic mind output mode (human / dual / mind).
    pub mind_mode: MindMode,
    /// Phi mind-watch (observes, never executes).
    pub watcher_enabled: bool,
    pub watcher_provider: ProviderKind,
    pub watcher_model: String,
    pub watcher_endpoint: String,
    pub watcher_reflect_always: bool,
    /// One-shot trigger override for PHI (e.g. unmapped NL).
    pub pending_watch_trigger: Option<crate::watcher::WatchTrigger>,
    /// Skip post-command PHI reflect once (e.g. after NL mapped to a command).
    pub skip_next_reflect: bool,
    /// Explicit, human-approved feedback receipts for PHI evolution.
    pub learning: LearningStore,
    /// Last completed mind exchange; feedback always refers to this pair.
    pub last_mind_exchange: Option<(String, String)>,
    /// Captured command failure available to bounded repair mode.
    pub last_cmd_error: Option<String>,
    /// Last failure produced inside bounded act mode.
    pub last_act_error: Option<String>,
    /// Runtime capability registry (git, python, node, …).
    pub caps: CapabilityRegistry,
    /// Last structured execution evidence for PHI / recovery.
    pub last_evidence: Option<ExecEvidence>,
    /// Cached prompt directory basename (refreshed after commands).
    pub prompt_dir: String,
    /// Cached git branch for prompt (None if not a repo / no git).
    pub git_branch: Option<String>,
    /// Cached dirty flag for prompt.
    pub git_dirty: bool,
}

impl ShellSession {
    pub fn new() -> LumenResult<Self> {
        let config = Config::load_or_default()?;
        let governance = Governance::from_config(&config)?;
        let prefs = if config.adaptive_enabled {
            Preferences::load().unwrap_or_default()
        } else {
            Preferences::default()
        };
        let plugins = PluginRegistry::load().unwrap_or_default();
        let permissions = Permissions::load()?;
        let memory = MemoryStore::load().unwrap_or_default();
        let cortex = CortexMemory::load().unwrap_or_default();
        let learning = LearningStore::load().unwrap_or_default();
        let recipes = RecipeBook::load().unwrap_or_default();
        let pins = load_pins().unwrap_or_default();
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mind_mode = MindMode::parse(&config.mind_mode).unwrap_or(MindMode::Human);
        let watcher_provider =
            ProviderKind::parse(&config.watcher_provider).unwrap_or(ProviderKind::Ollama);
        let caps = CapabilityRegistry::probe();
        let prompt_dir = basename_of(&cwd);

        let mut session = Self {
            config: config.clone(),
            governance,
            prefs,
            cwd,
            last_exit: 0,
            history: VecDeque::new(),
            should_exit: false,
            last_agent: None,
            session_dry_run: None,
            jobs: JobTable::new(),
            plugins,
            agents: AgentHub::new(),
            permissions,
            vars: HashMap::new(),
            loop_depth: 0,
            last_value: None,
            memory,
            cortex,
            recipes,
            pins,
            todos: Vec::new(),
            pending_recipe_steps: None,
            pending_time_start: None,
            mind_mode,
            watcher_enabled: config.watcher_enabled,
            watcher_provider,
            watcher_model: config.watcher_model.clone(),
            watcher_endpoint: config.watcher_endpoint.clone(),
            watcher_reflect_always: config.watcher_reflect_always,
            pending_watch_trigger: None,
            skip_next_reflect: false,
            learning,
            last_mind_exchange: None,
            last_cmd_error: None,
            last_act_error: None,
            caps,
            last_evidence: None,
            prompt_dir,
            git_branch: None,
            git_dirty: false,
        };
        session.refresh_prompt_vcs();
        Ok(session)
    }

    /// Display name of the active mind (PHI, GROK, CLAUDE, …) — follows API/model.
    pub fn mind_name(&self) -> String {
        providers::mind_display_name(self.watcher_provider, &self.watcher_model)
    }

    pub fn push_history(&mut self, line: String) {
        if line.trim().is_empty() {
            return;
        }
        self.history.push_back(line);
        while self.history.len() > self.config.history_limit {
            self.history.pop_front();
        }
    }

    pub fn set_cwd(&mut self, path: PathBuf) -> LumenResult<()> {
        env::set_current_dir(&path).map_err(LumenError::Io)?;
        self.cwd = env::current_dir().unwrap_or(path);
        self.prompt_dir = basename_of(&self.cwd);
        self.refresh_prompt_vcs();
        if self.config.adaptive_enabled {
            self.prefs.record_dir(&self.cwd.display().to_string());
            let _ = self.prefs.save();
        }
        Ok(())
    }

    /// Refresh cached git branch / dirty flag for the prompt (in-memory after probe).
    pub fn refresh_prompt_vcs(&mut self) {
        self.prompt_dir = basename_of(&self.cwd);
        if let Some((branch, dirty)) = probe_git(&self.cwd) {
            self.git_branch = Some(branch);
            self.git_dirty = dirty;
        } else {
            self.git_branch = None;
            self.git_dirty = false;
        }
    }

    pub fn short_cwd(&self) -> String {
        let display = self.cwd.display().to_string();
        if let Some(home) = dirs::home_dir() {
            let home_s = home.display().to_string();
            if display.starts_with(&home_s) {
                return format!("~{}", &display[home_s.len()..]);
            }
        }
        let components: Vec<_> = self
            .cwd
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if components.len() > 3 {
            format!(
                ".../{}/{}",
                components[components.len() - 2],
                components[components.len() - 1]
            )
        } else {
            display
        }
    }

    pub fn record_command_use(&mut self, name: &str) {
        if self.config.adaptive_enabled {
            self.prefs.record_command(name);
            let _ = self.prefs.save();
        }
    }

    pub fn set_var(&mut self, name: &str, value: impl Into<String>) {
        self.vars.insert(name.to_string(), value.into());
    }

    pub fn save_pins(&self) -> LumenResult<()> {
        Config::ensure_dirs()?;
        let path = Config::data_dir()?.join("pins.json");
        let raw = serde_json::to_string_pretty(&self.pins)
            .map_err(|e| LumenError::Other(e.to_string()))?;
        fs::write(path, raw)?;
        Ok(())
    }
}

fn load_pins() -> LumenResult<BTreeMap<String, String>> {
    Config::ensure_dirs()?;
    let path = Config::data_dir()?.join("pins.json");
    if path.exists() {
        let raw = crate::util::read_text_strip_bom(&path).unwrap_or_default();
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    } else {
        Ok(BTreeMap::new())
    }
}

fn basename_of(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

/// Best-effort git probe for prompt state. Never panics; returns None outside a repo.
fn probe_git(cwd: &std::path::Path) -> Option<(String, bool)> {
    use std::process::Command;

    let git = crate::runtime_caps::which("git")?;
    let branch_out = Command::new(&git)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !branch_out.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&branch_out.stdout)
        .trim()
        .to_string();
    if branch.is_empty() {
        return None;
    }
    let dirty_out = Command::new(&git)
        .args(["status", "--porcelain"])
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let dirty =
        dirty_out.status.success() && !String::from_utf8_lossy(&dirty_out.stdout).trim().is_empty();
    Some((branch, dirty))
}
