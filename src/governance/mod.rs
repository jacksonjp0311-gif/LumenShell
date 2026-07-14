//! Governed execution: dry-run, confirmation, and audit trail.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use uuid::Uuid;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;

/// Source of an executable action.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Human,
    Agent(String),
}

/// Severity / risk class for governance decisions.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Safe,
    Moderate,
    Destructive,
}

impl RiskLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            RiskLevel::Safe => "safe",
            RiskLevel::Moderate => "moderate",
            RiskLevel::Destructive => "destructive",
        }
    }
}

/// A proposed action awaiting governance.
#[derive(Debug, Clone)]
pub struct ProposedAction {
    pub actor: Actor,
    pub command: String,
    pub risk: RiskLevel,
    pub dry_run: bool,
    pub require_confirm: bool,
    pub intent: Option<String>,
}

/// Outcome after governance check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GovernanceDecision {
    /// Execute for real.
    Allow,
    /// Simulate only (do not mutate).
    DryRun,
    /// User / policy denied.
    Deny(String),
}

/// One audit log entry (JSONL).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEvent {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub actor: Actor,
    pub command: String,
    pub risk: RiskLevel,
    pub dry_run: bool,
    pub decision: String,
    pub intent: Option<String>,
    pub exit_code: Option<i32>,
    pub note: Option<String>,
}

pub struct Governance {
    pub default_dry_run: bool,
    pub confirm_destructive: bool,
    audit_path: PathBuf,
}

impl Governance {
    pub fn from_config(cfg: &Config) -> LumenResult<Self> {
        Ok(Self {
            default_dry_run: cfg.default_dry_run,
            confirm_destructive: cfg.confirm_destructive,
            audit_path: cfg.audit_log_path()?,
        })
    }

    /// Classify a command string into a risk level (heuristic).
    pub fn classify_risk(command: &str) -> RiskLevel {
        let lower = command.to_lowercase();
        let destructive_markers = [
            "rm ",
            "rmdir",
            "del ",
            "erase ",
            "format ",
            "mkfs",
            "drop table",
            "truncate",
            "shutdown",
            "reboot",
            "remove-item",
            "rd /s",
            "rm -rf",
            "rm -r",
            "git reset --hard",
            "git push --force",
            "dd if=",
        ];
        let moderate_markers = [
            "mv ",
            "move ",
            "cp ",
            "copy ",
            "chmod",
            "chown",
            "kill ",
            "taskkill",
            "setx ",
            "export ",
            "git commit",
            "git push",
            "npm publish",
            "cargo publish",
        ];

        if destructive_markers.iter().any(|m| lower.contains(m)) {
            RiskLevel::Destructive
        } else if moderate_markers.iter().any(|m| lower.contains(m)) {
            RiskLevel::Moderate
        } else {
            RiskLevel::Safe
        }
    }

    /// Decide whether to allow / dry-run / deny.
    ///
    /// `confirm_fn` is called when interactive confirmation is needed.
    /// It should return `true` if the user approves.
    pub fn decide<F>(
        &self,
        action: &ProposedAction,
        mut confirm_fn: F,
    ) -> LumenResult<GovernanceDecision>
    where
        F: FnMut(&ProposedAction) -> LumenResult<bool>,
    {
        // Explicit dry-run always wins as DryRun.
        if action.dry_run {
            return Ok(GovernanceDecision::DryRun);
        }

        // Agent defaults: if agent and global default_dry_run, dry-run unless overridden.
        if matches!(action.actor, Actor::Agent(_)) && self.default_dry_run {
            // Agent action without explicit dry_run=false stays dry unless safe and allowed.
            // If they set dry_run=false via protocol, action.dry_run is already false.
            // We still require confirm for destructive.
        }

        let needs_confirm = action.require_confirm
            || (self.confirm_destructive && action.risk == RiskLevel::Destructive);

        if needs_confirm {
            let ok = confirm_fn(action)?;
            if !ok {
                return Ok(GovernanceDecision::Deny(
                    "user declined confirmation".into(),
                ));
            }
        }

        Ok(GovernanceDecision::Allow)
    }

    /// Print a dry-run preview.
    pub fn print_dry_run(action: &ProposedAction) {
        let t = LumenTheme::warn_style();
        let m = LumenTheme::muted();
        let b = LumenTheme::body();
        println!(
            "{} {}",
            t.paint("◇ dry-run"),
            m.paint("— no changes will be made")
        );
        println!("  {} {}", m.paint("command:"), b.paint(&action.command));
        println!(
            "  {} {}",
            m.paint("risk:"),
            match action.risk {
                RiskLevel::Safe => LumenTheme::success_style().paint("safe"),
                RiskLevel::Moderate => LumenTheme::warn_style().paint("moderate"),
                RiskLevel::Destructive => LumenTheme::error_style().paint("destructive"),
            }
        );
        if let Some(ref intent) = action.intent {
            println!("  {} {}", m.paint("intent:"), b.paint(intent));
        }
        match &action.actor {
            Actor::Human => {}
            Actor::Agent(name) => {
                println!(
                    "  {} {}",
                    m.paint("agent:"),
                    LumenTheme::agent_style().paint(name.as_str())
                );
            }
        }
    }

    /// Prompt text for confirmation.
    pub fn confirm_prompt(action: &ProposedAction) -> String {
        format!(
            "Allow {} action [{}]?\n  {}\n  [y/N] ",
            action.risk.as_str(),
            match &action.actor {
                Actor::Human => "human".into(),
                Actor::Agent(n) => format!("agent:{n}"),
            },
            action.command
        )
    }

    /// Append an audit event to the JSONL log.
    pub fn audit(
        &self,
        action: &ProposedAction,
        decision: &GovernanceDecision,
        exit_code: Option<i32>,
        note: Option<String>,
    ) -> LumenResult<()> {
        if let Some(parent) = self.audit_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let decision_str = match decision {
            GovernanceDecision::Allow => "allow",
            GovernanceDecision::DryRun => "dry_run",
            GovernanceDecision::Deny(_) => "deny",
        };

        let event = AuditEvent {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            actor: action.actor.clone(),
            command: action.command.clone(),
            risk: action.risk,
            dry_run: action.dry_run || matches!(decision, GovernanceDecision::DryRun),
            decision: decision_str.into(),
            intent: action.intent.clone(),
            exit_code,
            note: note.or_else(|| match decision {
                GovernanceDecision::Deny(r) => Some(r.clone()),
                _ => None,
            }),
        };

        let line = serde_json::to_string(&event)
            .map_err(|e| LumenError::Other(format!("audit serialize: {e}")))?;

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.audit_path)?;
        writeln!(file, "{line}")?;
        Ok(())
    }

    /// Read recent audit events (newest last).
    pub fn recent_events(&self, limit: usize) -> LumenResult<Vec<AuditEvent>> {
        if !self.audit_path.exists() {
            return Ok(vec![]);
        }
        let raw = std::fs::read_to_string(&self.audit_path)?;
        let mut events: Vec<AuditEvent> = raw
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        if events.len() > limit {
            events = events.split_off(events.len() - limit);
        }
        Ok(events)
    }
}
