//! Deterministic command resolution, failure classification, and local recovery.

use serde_json::{json, Value as JsonValue};

use crate::commands::CommandRegistry;
use crate::runtime_caps::CapabilityRegistry;
use crate::shell::ShellSession;

/// Classification of input before execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedKind {
    Blank,
    Comment,
    Builtin,
    Alias,
    AvailableExecutable,
    MissingExecutable { name: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub kind: ResolvedKind,
    pub command_name: Option<String>,
    pub tokens: Vec<String>,
}

/// Structured failure types (replaces generic `unknown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureType {
    ExecutableNotFound,
    InvalidArguments,
    PermissionDenied,
    DependencyMissing,
    ProcessFailure,
    Interrupted,
}

impl FailureType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExecutableNotFound => "executable_not_found",
            Self::InvalidArguments => "invalid_arguments",
            Self::PermissionDenied => "permission_denied",
            Self::DependencyMissing => "dependency_missing",
            Self::ProcessFailure => "process_failure",
            Self::Interrupted => "interrupted",
        }
    }
}

/// Evidence passed to PHI — only verified facts.
#[derive(Debug, Clone)]
pub struct ExecEvidence {
    pub command: String,
    pub cwd: String,
    pub exit_code: i32,
    pub failure_type: Option<FailureType>,
    pub missing_executable: Option<String>,
    pub available_equivalents: Vec<String>,
    pub stderr_snippet: Option<String>,
    pub verified_notes: Vec<String>,
}

impl ExecEvidence {
    pub fn to_json(&self) -> JsonValue {
        json!({
            "command": self.command,
            "cwd": self.cwd,
            "exit_code": self.exit_code,
            "failure_type": self.failure_type.map(|f| f.as_str()),
            "missing_executable": self.missing_executable,
            "available_equivalents": self.available_equivalents,
            "stderr_snippet": self.stderr_snippet,
            "verified_notes": self.verified_notes,
        })
    }

    pub fn compact_json(&self) -> String {
        self.to_json().to_string()
    }
}

/// Resolve a tokenized command against builtins, aliases, and PATH.
pub fn resolve_tokens(
    tokens: &[String],
    registry: &CommandRegistry,
    session: &ShellSession,
) -> Resolution {
    if tokens.is_empty() {
        return Resolution {
            kind: ResolvedKind::Blank,
            command_name: None,
            tokens: Vec::new(),
        };
    }

    let head = &tokens[0];

    if registry.get(head).is_some() {
        return Resolution {
            kind: ResolvedKind::Builtin,
            command_name: Some(head.clone()),
            tokens: tokens.to_vec(),
        };
    }

    if session.prefs.expand_alias(head).is_some() {
        // Caller expands aliases; treat as alias before expand for classification.
        return Resolution {
            kind: ResolvedKind::Alias,
            command_name: Some(head.clone()),
            tokens: tokens.to_vec(),
        };
    }

    if looks_like_path(head) || crate::runtime_caps::which(head).is_some() {
        return Resolution {
            kind: ResolvedKind::AvailableExecutable,
            command_name: Some(head.clone()),
            tokens: tokens.to_vec(),
        };
    }

    Resolution {
        kind: ResolvedKind::MissingExecutable { name: head.clone() },
        command_name: Some(head.clone()),
        tokens: tokens.to_vec(),
    }
}

fn looks_like_path(name: &str) -> bool {
    name.contains('/')
        || name.contains('\\')
        || name.starts_with('.')
        || (name.len() >= 2 && name.as_bytes()[1] == b':')
}

/// Map exit code / message to a failure type.
pub fn classify_failure(
    exit_code: i32,
    message: Option<&str>,
    missing: Option<&str>,
) -> FailureType {
    if missing.is_some() || exit_code == 127 {
        return FailureType::ExecutableNotFound;
    }

    let msg = message.unwrap_or("").to_lowercase();
    if msg.contains("permission denied")
        || msg.contains("access is denied")
        || msg.contains("not permitted")
        || exit_code == 126
    {
        return FailureType::PermissionDenied;
    }
    if msg.contains("invalid argument")
        || msg.contains("usage:")
        || msg.contains("invalid args")
        || exit_code == 2
            && (msg.contains("usage") || msg.contains("argument") || msg.contains("option"))
    {
        return FailureType::InvalidArguments;
    }
    if msg.contains("module not found")
        || msg.contains("no module named")
        || msg.contains("cannot find module")
        || msg.contains("not installed")
    {
        return FailureType::DependencyMissing;
    }
    if exit_code == 130 || msg.contains("interrupted") || msg.contains("sigint") {
        return FailureType::Interrupted;
    }

    FailureType::ProcessFailure
}

/// Build evidence for a missing executable.
pub fn evidence_missing_executable(
    command: &str,
    cwd_name: &str,
    missing: &str,
    caps: &CapabilityRegistry,
) -> ExecEvidence {
    ExecEvidence {
        command: command.to_string(),
        cwd: cwd_name.to_string(),
        exit_code: 127,
        failure_type: Some(FailureType::ExecutableNotFound),
        missing_executable: Some(missing.to_string()),
        available_equivalents: caps.equivalents_for(missing),
        stderr_snippet: Some(format!("command not found: {missing}")),
        verified_notes: vec![format!(
            "Lumen verified executable '{missing}' is not on PATH"
        )],
    }
}

/// Result of local deterministic recovery (no AI).
#[derive(Debug, Clone)]
pub struct LocalRecovery {
    /// Human-facing lines already suitable to print.
    pub lines: Vec<String>,
    /// When true, PHI must not be invoked for this failure.
    pub suppress_phi: bool,
    /// Optional suggested next command (display only).
    pub suggest: Option<String>,
}

/// Handle routine failures without PHI.
pub fn try_local_recovery(
    evidence: &ExecEvidence,
    caps: &CapabilityRegistry,
) -> Option<LocalRecovery> {
    let ft = evidence.failure_type?;
    match ft {
        FailureType::ExecutableNotFound => {
            let missing = evidence.missing_executable.as_deref().unwrap_or("");
            let cmd = evidence.command.to_lowercase();

            // Static file server patterns → native serve
            if is_static_server_intent(&cmd, missing) {
                return Some(LocalRecovery {
                    lines: vec![
                        "no external static server required".into(),
                        "use the built-in:  serve 4173".into(),
                        "or:  serve . --port 4173".into(),
                    ],
                    suppress_phi: true,
                    suggest: Some("serve 4173".into()),
                });
            }

            // Python family rewrites
            if matches!(missing, "python3" | "python" | "py") {
                let alts = caps.python_equivalents();
                let alts: Vec<_> = alts.into_iter().filter(|a| a != missing).collect();
                if !alts.is_empty() {
                    let first = &alts[0];
                    let rewritten = rewrite_python_command(&evidence.command, missing, first);
                    let mut lines = vec![format!(
                        "'{missing}' not found · available: {}",
                        alts.join(", ")
                    )];
                    if let Some(r) = rewritten {
                        lines.push(format!("try:  {r}"));
                        return Some(LocalRecovery {
                            lines,
                            suppress_phi: true,
                            suggest: Some(r),
                        });
                    }
                    return Some(LocalRecovery {
                        lines,
                        suppress_phi: true,
                        suggest: Some(first.clone()),
                    });
                }
                // No python at all — if looks like http.server, point at serve
                if cmd.contains("http.server") || cmd.contains("http_server") {
                    return Some(LocalRecovery {
                        lines: vec![
                            "no Python interpreter on PATH".into(),
                            "use built-in static server:  serve 4173".into(),
                        ],
                        suppress_phi: true,
                        suggest: Some("serve 4173".into()),
                    });
                }
                return Some(LocalRecovery {
                    lines: vec![
                        format!("command not found: {missing}"),
                        "no Python equivalent (python3 / python / py) detected".into(),
                    ],
                    suppress_phi: true,
                    suggest: None,
                });
            }

            // Generic missing executable — local message, skip PHI invention
            let mut lines = vec![format!("command not found: {missing}")];
            if !evidence.available_equivalents.is_empty() {
                lines.push(format!(
                    "equivalents: {}",
                    evidence.available_equivalents.join(", ")
                ));
            }
            Some(LocalRecovery {
                lines,
                suppress_phi: true,
                suggest: None,
            })
        }
        FailureType::Interrupted => Some(LocalRecovery {
            lines: vec!["interrupted".into()],
            suppress_phi: true,
            suggest: None,
        }),
        // Other failures may still benefit from PHI interpretation.
        _ => None,
    }
}

fn is_static_server_intent(cmd: &str, missing: &str) -> bool {
    if matches!(
        missing,
        "python3" | "python" | "py" | "node" | "npx" | "npm" | "php" | "http-server" | "serve"
    ) {
        if cmd.contains("http.server")
            || cmd.contains("http_server")
            || cmd.contains("http-server")
            || (missing == "npx" && cmd.contains("serve"))
            || (missing == "php" && cmd.contains("-s"))
            || (missing == "node" && cmd.contains("http-server"))
        {
            return true;
        }
    }
    false
}

fn rewrite_python_command(command: &str, missing: &str, replacement: &str) -> Option<String> {
    // Simple first-token rewrite.
    let mut parts = command.split_whitespace();
    let first = parts.next()?;
    if first != missing {
        return None;
    }
    let rest: Vec<&str> = parts.collect();
    if rest.is_empty() {
        return Some(replacement.to_string());
    }
    Some(format!("{replacement} {}", rest.join(" ")))
}

/// Whether PHI should be called for this failure (after local recovery attempt).
pub fn needs_phi_interpretation(evidence: &ExecEvidence, local: Option<&LocalRecovery>) -> bool {
    if let Some(l) = local {
        if l.suppress_phi {
            return false;
        }
    }
    // Routine executable_not_found is handled locally.
    if evidence.failure_type == Some(FailureType::ExecutableNotFound) {
        return false;
    }
    // Process failures with non-zero exit may need interpretation — only when
    // evidence is incomplete (no clear stderr classification).
    matches!(
        evidence.failure_type,
        Some(FailureType::ProcessFailure) | Some(FailureType::DependencyMissing) | None
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_127_is_executable_not_found() {
        assert_eq!(
            classify_failure(127, Some("command not found: foo"), Some("foo")),
            FailureType::ExecutableNotFound
        );
        assert_eq!(
            classify_failure(127, None, None),
            FailureType::ExecutableNotFound
        );
    }

    #[test]
    fn static_server_recovery_suggests_serve() {
        let caps = CapabilityRegistry::default();
        let ev = evidence_missing_executable(
            "python3 -m http.server 4173",
            "workspace",
            "python3",
            &caps,
        );
        let rec = try_local_recovery(&ev, &caps).expect("recovery");
        assert!(rec.suppress_phi);
        assert!(rec.suggest.as_deref() == Some("serve 4173"));
        assert!(!needs_phi_interpretation(&ev, Some(&rec)));
    }

    #[test]
    fn rewrite_python_first_token() {
        assert_eq!(
            rewrite_python_command("python3 -m http.server 4173", "python3", "py").as_deref(),
            Some("py -m http.server 4173")
        );
    }
}
