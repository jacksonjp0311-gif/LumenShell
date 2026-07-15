//! Ribosome — execute codons inside workspace and authority bounds.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use chrono::Utc;

use super::codon::allowed_by_authority;
use super::model::{Codon, OpOutcome, OpRecord, RnaTranscript};

pub struct Ribosome<'a> {
    pub repo: &'a Path,
    pub cancelled: bool,
}

impl<'a> Ribosome<'a> {
    pub fn execute_one(&mut self, t: &RnaTranscript, codon: &Codon) -> OpRecord {
        if self.cancelled || t.cancelled {
            return OpRecord {
                codon: codon.clone(),
                outcome: OpOutcome::Cancelled,
                detail: "translation cancelled".into(),
                at: Utc::now(),
            };
        }
        if let Err(reason) = allowed_by_authority(codon, &t.authority) {
            t_push_denied(t, codon, &reason);
            return OpRecord {
                codon: codon.clone(),
                outcome: OpOutcome::Denied,
                detail: reason,
                at: Utc::now(),
            };
        }

        match codon {
            Codon::Observe { target } => self.observe(target),
            Codon::Read { path } => self.read_file(path),
            Codon::Search { pattern, path } => self.search(pattern, path),
            Codon::Extract { path } => self.extract(path),
            Codon::Compare { left, right } => self.compare(left, right),
            Codon::Plan { summary } => ok(codon, format!("plan recorded: {summary}")),
            Codon::Patch { path, note } | Codon::Create { path, note } => {
                // Even if authority somehow allows, never write here — Forge owns mutation.
                OpRecord {
                    codon: codon.clone(),
                    outcome: OpOutcome::Denied,
                    detail: format!("RNA cannot mutate durable source ({path}: {note}); use Forge"),
                    at: Utc::now(),
                }
            }
            Codon::Format => self.run_cargo(&["fmt", "--all", "--", "--check"]),
            Codon::Check => self.run_cargo(&["check", "--message-format", "short"]),
            Codon::Test => self.run_cargo(&["test", "--message-format", "short", "--", "--quiet"]),
            Codon::Build => self.run_cargo(&["build", "--message-format", "short"]),
            Codon::Validate { note } => ok(codon, format!("validated: {note}")),
            Codon::Report { summary } => ok(codon, format!("report: {summary}")),
            Codon::Stop { reason } => ok(codon, format!("stop: {reason}")),
        }
    }

    fn observe(&self, target: &str) -> OpRecord {
        let detail = format!("observed {} at {}", target, self.repo.display());
        OpRecord {
            codon: Codon::Observe {
                target: target.into(),
            },
            outcome: OpOutcome::Succeeded,
            detail,
            at: Utc::now(),
        }
    }

    fn read_file(&self, rel: &str) -> OpRecord {
        match resolve_workspace(self.repo, rel) {
            Err(e) => fail(Codon::Read { path: rel.into() }, e),
            Ok(path) => match fs::read_to_string(&path) {
                Ok(text) => {
                    let lines = text.lines().count();
                    let bytes = text.len();
                    OpRecord {
                        codon: Codon::Read { path: rel.into() },
                        outcome: OpOutcome::Succeeded,
                        detail: format!("read {rel} ({lines} lines, {bytes} bytes)"),
                        at: Utc::now(),
                    }
                }
                Err(e) => fail(Codon::Read { path: rel.into() }, e.to_string()),
            },
        }
    }

    fn search(&self, pattern: &str, rel: &str) -> OpRecord {
        match resolve_workspace(self.repo, rel) {
            Err(e) => fail(
                Codon::Search {
                    pattern: pattern.into(),
                    path: rel.into(),
                },
                e,
            ),
            Ok(path) => {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let hits = text.lines().filter(|l| l.contains(pattern)).count();
                OpRecord {
                    codon: Codon::Search {
                        pattern: pattern.into(),
                        path: rel.into(),
                    },
                    outcome: OpOutcome::Succeeded,
                    detail: format!("search `{pattern}` in {rel}: {hits} hits"),
                    at: Utc::now(),
                }
            }
        }
    }

    fn extract(&self, rel: &str) -> OpRecord {
        match resolve_workspace(self.repo, rel) {
            Err(e) => fail(Codon::Extract { path: rel.into() }, e),
            Ok(path) => {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let preview: String = text.lines().take(3).collect::<Vec<_>>().join(" | ");
                OpRecord {
                    codon: Codon::Extract { path: rel.into() },
                    outcome: OpOutcome::Succeeded,
                    detail: truncate(&preview, 200),
                    at: Utc::now(),
                }
            }
        }
    }

    fn compare(&self, left: &str, right: &str) -> OpRecord {
        let a = resolve_workspace(self.repo, left)
            .ok()
            .and_then(|p| fs::read(&p).ok());
        let b = resolve_workspace(self.repo, right)
            .ok()
            .and_then(|p| fs::read(&p).ok());
        let detail = match (a, b) {
            (Some(a), Some(b)) => {
                if a == b {
                    format!("{left} == {right}")
                } else {
                    format!("{left} != {right} ({} vs {} bytes)", a.len(), b.len())
                }
            }
            _ => "compare failed: missing file".into(),
        };
        let outcome = if detail.starts_with("compare failed") {
            OpOutcome::Failed
        } else {
            OpOutcome::Succeeded
        };
        OpRecord {
            codon: Codon::Compare {
                left: left.into(),
                right: right.into(),
            },
            outcome,
            detail,
            at: Utc::now(),
        }
    }

    fn run_cargo(&self, args: &[&str]) -> OpRecord {
        let cargo = cargo_bin();
        let mut cmd = Command::new(&cargo);
        cmd.args(args).current_dir(self.repo);
        let label = format!("cargo {}", args.join(" "));
        match cmd.output() {
            Ok(out) => {
                let ok = out.status.success();
                let stderr = String::from_utf8_lossy(&out.stderr);
                let stdout = String::from_utf8_lossy(&out.stdout);
                let tail = if !stderr.trim().is_empty() {
                    stderr
                        .chars()
                        .rev()
                        .take(240)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                } else {
                    stdout
                        .chars()
                        .rev()
                        .take(240)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>()
                };
                let codon = match args.first().copied() {
                    Some("fmt") => Codon::Format,
                    Some("check") => Codon::Check,
                    Some("test") => Codon::Test,
                    Some("build") => Codon::Build,
                    _ => Codon::Validate {
                        note: label.clone(),
                    },
                };
                OpRecord {
                    codon,
                    outcome: if ok {
                        OpOutcome::Succeeded
                    } else {
                        OpOutcome::Failed
                    },
                    detail: format!("{label} → {}", if ok { "ok" } else { "failed" })
                        + &if tail.trim().is_empty() {
                            String::new()
                        } else {
                            format!(" · {}", truncate(tail.trim(), 180))
                        },
                    at: Utc::now(),
                }
            }
            Err(e) => OpRecord {
                codon: Codon::Validate {
                    note: label.clone(),
                },
                outcome: OpOutcome::Failed,
                detail: format!("{label}: {e}"),
                at: Utc::now(),
            },
        }
    }
}

fn t_push_denied(_t: &RnaTranscript, _codon: &Codon, _reason: &str) {
    // stream updates happen in translate.rs
}

fn ok(codon: &Codon, detail: String) -> OpRecord {
    OpRecord {
        codon: codon.clone(),
        outcome: OpOutcome::Succeeded,
        detail,
        at: Utc::now(),
    }
}

fn fail(codon: Codon, detail: impl Into<String>) -> OpRecord {
    OpRecord {
        codon,
        outcome: OpOutcome::Failed,
        detail: detail.into(),
        at: Utc::now(),
    }
}

fn cargo_bin() -> PathBuf {
    let preferred = PathBuf::from(r"C:\Users\jacks\.cargo\bin\cargo.exe");
    if preferred.is_file() {
        return preferred;
    }
    PathBuf::from("cargo")
}

/// Resolve a relative path strictly inside the repository root.
pub fn resolve_workspace(repo: &Path, rel: &str) -> Result<PathBuf, String> {
    let rel = rel.replace('\\', "/");
    if rel.is_empty() || rel.starts_with('/') || rel.contains(':') {
        return Err(format!("path outside workspace: {rel}"));
    }
    let mut path = repo.to_path_buf();
    for comp in Path::new(&rel).components() {
        match comp {
            Component::Normal(c) => path.push(c),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!("path escapes workspace: {rel}"));
            }
            _ => return Err(format!("invalid path: {rel}")),
        }
    }
    let repo_canon = fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    if let Ok(canon) = fs::canonicalize(&path) {
        if !canon.starts_with(&repo_canon) {
            return Err(format!("path escapes workspace: {rel}"));
        }
        return Ok(canon);
    }
    // File may not exist yet — still ensure parent stays in repo
    if path.starts_with(repo) || path.starts_with(&repo_canon) {
        Ok(path)
    } else {
        Err(format!("path outside workspace: {rel}"))
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n).collect::<String>() + "…"
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::AuthorityBoundary;
    use super::*;

    #[test]
    fn workspace_boundary_blocks_escape() {
        let temp = tempfile::tempdir().unwrap();
        assert!(resolve_workspace(temp.path(), "../secret").is_err());
        assert!(resolve_workspace(temp.path(), "src/lib.rs").is_ok());
    }

    #[test]
    fn denied_ops_recorded() {
        let temp = tempfile::tempdir().unwrap();
        let t = RnaTranscript {
            schema: "t".into(),
            transcript_id: "rna-x".into(),
            mission: "m".into(),
            workspace: temp.path().to_string_lossy().into(),
            repo_fingerprint: "fp".into(),
            bridge_packet_ids: vec![],
            provenance: vec![],
            operations: vec![],
            op_results: vec![],
            authority: AuthorityBoundary::default(),
            allowed_tool_classes: vec![],
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(1),
            status: super::super::model::RnaStatus::Draft,
            translation_summary: None,
            receipt_ref: None,
            stream: vec![],
            context_chars: 0,
            cancelled: false,
        };
        let mut rib = Ribosome {
            repo: temp.path(),
            cancelled: false,
        };
        let rec = rib.execute_one(
            &t,
            &Codon::Patch {
                path: "src/x.rs".into(),
                note: "nope".into(),
            },
        );
        assert_eq!(rec.outcome, OpOutcome::Denied);
    }

    #[test]
    fn cancellation_short_circuits() {
        let temp = tempfile::tempdir().unwrap();
        let t = RnaTranscript {
            schema: "t".into(),
            transcript_id: "rna-x".into(),
            mission: "m".into(),
            workspace: temp.path().to_string_lossy().into(),
            repo_fingerprint: "fp".into(),
            bridge_packet_ids: vec![],
            provenance: vec![],
            operations: vec![],
            op_results: vec![],
            authority: AuthorityBoundary::default(),
            allowed_tool_classes: vec![],
            created_at: Utc::now(),
            expires_at: Utc::now() + chrono::Duration::hours(1),
            status: super::super::model::RnaStatus::Draft,
            translation_summary: None,
            receipt_ref: None,
            stream: vec![],
            context_chars: 0,
            cancelled: true,
        };
        let mut rib = Ribosome {
            repo: temp.path(),
            cancelled: false,
        };
        let rec = rib.execute_one(&t, &Codon::Check);
        assert_eq!(rec.outcome, OpOutcome::Cancelled);
    }
}
