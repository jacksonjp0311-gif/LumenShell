//! Background job control (v0.3) + managed Lumen processes (serve, …).

use std::collections::HashMap;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;

static NEXT_JOB_ID: AtomicU32 = AtomicU32::new(1);
static NEXT_SERVE_SEQ: AtomicU32 = AtomicU32::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Running,
    Done(i32),
}

impl JobState {
    pub fn as_str(self) -> String {
        match self {
            JobState::Running => "running".into(),
            JobState::Done(code) => format!("done({code})"),
        }
    }
}

/// How the job is controlled.
pub enum JobControl {
    /// OS child process.
    Process(Child),
    /// In-process managed task (static server thread, etc.).
    Managed { stop: Arc<AtomicBool> },
}

pub struct Job {
    pub id: u32,
    /// e.g. `lumen:serve/01`
    pub label: Option<String>,
    pub command: String,
    pub control: Option<JobControl>,
    pub state: JobState,
}

impl Job {
    pub fn poll(&mut self) {
        if self.state != JobState::Running {
            return;
        }
        match self.control {
            Some(JobControl::Process(ref mut child)) => match child.try_wait() {
                Ok(Some(status)) => {
                    self.state = JobState::Done(status.code().unwrap_or(1));
                    self.control = None;
                }
                Ok(None) => {}
                Err(_) => {
                    self.state = JobState::Done(1);
                    self.control = None;
                }
            },
            Some(JobControl::Managed { ref stop }) => {
                if stop.load(Ordering::Relaxed) {
                    self.state = JobState::Done(0);
                    self.control = None;
                }
            }
            None => {}
        }
    }

    pub fn display_name(&self) -> String {
        self.label
            .clone()
            .unwrap_or_else(|| format!("%{}", self.id))
    }
}

/// Session job table.
#[derive(Default)]
pub struct JobTable {
    jobs: HashMap<u32, Job>,
}

impl JobTable {
    pub fn new() -> Self {
        Self {
            jobs: HashMap::new(),
        }
    }

    /// Spawn an external command in the background.
    pub fn spawn_background(&mut self, tokens: &[String]) -> LumenResult<u32> {
        if tokens.is_empty() {
            return Err(LumenError::InvalidArgs("empty background command".into()));
        }
        let program = &tokens[0];
        let args = &tokens[1..];
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| LumenError::Other(format!("failed to spawn '{program}': {e}")))?;

        let id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
        let cmdline = tokens.join(" ");
        self.jobs.insert(
            id,
            Job {
                id,
                label: None,
                command: cmdline,
                control: Some(JobControl::Process(child)),
                state: JobState::Running,
            },
        );
        Ok(id)
    }

    /// Register a managed in-process server / task.
    ///
    /// Returns the public label, e.g. `lumen:serve/01`.
    pub fn register_managed(
        &mut self,
        command: String,
        stop: Arc<AtomicBool>,
        kind: &str,
    ) -> LumenResult<String> {
        let id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
        let seq = match kind {
            "serve" => NEXT_SERVE_SEQ.fetch_add(1, Ordering::Relaxed),
            _ => id,
        };
        let label = format!("lumen:{kind}/{seq:02}");
        self.jobs.insert(
            id,
            Job {
                id,
                label: Some(label.clone()),
                command,
                control: Some(JobControl::Managed { stop }),
                state: JobState::Running,
            },
        );
        Ok(label)
    }

    pub fn poll_all(&mut self) {
        for job in self.jobs.values_mut() {
            job.poll();
        }
    }

    pub fn list(&mut self) -> Vec<(u32, String, String, String)> {
        self.poll_all();
        let mut items: Vec<_> = self
            .jobs
            .values()
            .map(|j| {
                (
                    j.id,
                    j.display_name(),
                    j.state.as_str(),
                    j.command.clone(),
                )
            })
            .collect();
        items.sort_by_key(|(id, _, _, _)| *id);
        items
    }

    /// Non-mutating count (no process poll).
    pub fn len(&self) -> usize {
        self.jobs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.jobs.is_empty()
    }

    pub fn has_running(&mut self) -> bool {
        self.poll_all();
        self.jobs.values().any(|j| j.state == JobState::Running)
    }

    /// Block until every running job finishes (used by oneshot after `serve`).
    pub fn wait_all_running(&mut self) {
        loop {
            self.poll_all();
            let running: Vec<u32> = self
                .jobs
                .values()
                .filter(|j| j.state == JobState::Running)
                .map(|j| j.id)
                .collect();
            if running.is_empty() {
                break;
            }
            // Managed jobs only stop via stop_named / flag — park lightly.
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }

    fn find_id(&self, target: &str) -> LumenResult<u32> {
        let t = target.trim().trim_start_matches('%');
        // Try label exact match
        if let Some(job) = self.jobs.values().find(|j| {
            j.label
                .as_deref()
                .map(|l| l.eq_ignore_ascii_case(t) || l.eq_ignore_ascii_case(target))
                .unwrap_or(false)
        }) {
            return Ok(job.id);
        }
        // Numeric id
        if let Ok(id) = t.parse::<u32>() {
            if self.jobs.contains_key(&id) {
                return Ok(id);
            }
            return Err(LumenError::Other(format!("no such job: %{id}")));
        }
        Err(LumenError::Other(format!("no such process: {target}")))
    }

    pub fn wait(&mut self, id: u32) -> LumenResult<i32> {
        let job = self
            .jobs
            .get_mut(&id)
            .ok_or_else(|| LumenError::Other(format!("no such job: %{id}")))?;
        match job.control.take() {
            Some(JobControl::Process(mut child)) => {
                let status = child
                    .wait()
                    .map_err(|e| LumenError::Other(format!("wait failed: {e}")))?;
                let code = status.code().unwrap_or(1);
                job.state = JobState::Done(code);
                Ok(code)
            }
            Some(JobControl::Managed { stop }) => {
                // Wait until stopped (best-effort spin).
                while !stop.load(Ordering::Relaxed) && job.state == JobState::Running {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                    // Re-check: external stop may set the flag.
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                }
                stop.store(true, Ordering::Relaxed);
                job.state = JobState::Done(0);
                Ok(0)
            }
            None => match job.state {
                JobState::Done(c) => Ok(c),
                JobState::Running => Err(LumenError::Other(format!(
                    "job %{id} has no process handle"
                ))),
            },
        }
    }

    pub fn kill(&mut self, id: u32) -> LumenResult<()> {
        self.stop_named(&id.to_string())
    }

    /// Stop by numeric id, `%id`, or `lumen:serve/01` label.
    pub fn stop_named(&mut self, target: &str) -> LumenResult<()> {
        let id = self.find_id(target)?;
        let job = self
            .jobs
            .get_mut(&id)
            .ok_or_else(|| LumenError::Other(format!("no such job: %{id}")))?;
        match job.control.take() {
            Some(JobControl::Process(mut child)) => {
                let _ = child.kill();
                let _ = child.wait();
                job.state = JobState::Done(1);
                Ok(())
            }
            Some(JobControl::Managed { stop }) => {
                stop.store(true, Ordering::Relaxed);
                job.state = JobState::Done(0);
                Ok(())
            }
            None => Err(LumenError::Other(format!(
                "{} is not running",
                job.display_name()
            ))),
        }
    }

    pub fn print_table(&mut self) {
        let items = self.list();
        if items.is_empty() {
            println!("{}", LumenTheme::muted().paint("(no jobs)"));
            return;
        }
        for (id, name, state, cmd) in items {
            println!(
                "  {}  {}  {}  {}",
                LumenTheme::accent().paint(format!("%{id}")),
                LumenTheme::body().paint(format!("{name:<18}")),
                LumenTheme::muted().paint(format!("{state:<12}")),
                LumenTheme::body().paint(cmd)
            );
        }
    }
}

/// Detect trailing `&` background operator (outside quotes).
pub fn strip_background(line: &str) -> (String, bool) {
    let trimmed = line.trim_end();
    if trimmed.ends_with('&') && !trimmed.ends_with("&&") {
        // Ensure & is not inside quotes — simple scan.
        let mut in_single = false;
        let mut in_double = false;
        let bytes: Vec<char> = trimmed.chars().collect();
        for &c in &bytes {
            match c {
                '\'' if !in_double => in_single = !in_single,
                '"' if !in_single => in_double = !in_double,
                _ => {}
            }
        }
        if !in_single && !in_double {
            let without = trimmed[..trimmed.len() - 1].trim_end().to_string();
            return (without, true);
        }
    }
    (line.to_string(), false)
}
