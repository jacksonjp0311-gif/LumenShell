//! RNA data model — temporary mission transcripts and codons.

use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

pub const TRANSCRIPT_SCHEMA: &str = "lumen.rna.transcript.v1";
pub const RECEIPT_SCHEMA: &str = "lumen.rna.receipt.v1";
pub const MAX_OPERATIONS: usize = 32;
pub const MAX_CONTEXT_CHARS: usize = 12_000;
pub const MAX_BRIDGE_PACKETS: usize = 6;
pub const DEFAULT_TTL_MINUTES: i64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RnaStatus {
    Draft,
    Spliced,
    Translating,
    Completed,
    Failed,
    Cancelled,
    Expired,
    Decayed,
}

impl RnaStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Spliced => "spliced",
            Self::Translating => "translating",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Decayed => "decayed",
        }
    }
}

/// Typed operation vocabulary (not free-form shell text).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum Codon {
    Observe { target: String },
    Read { path: String },
    Search { pattern: String, path: String },
    Extract { path: String },
    Compare { left: String, right: String },
    Plan { summary: String },
    Patch { path: String, note: String },
    Create { path: String, note: String },
    Format,
    Check,
    Test,
    Build,
    Validate { note: String },
    Report { summary: String },
    Stop { reason: String },
}

impl Codon {
    pub fn class(&self) -> &'static str {
        match self {
            Self::Observe { .. }
            | Self::Read { .. }
            | Self::Search { .. }
            | Self::Extract { .. }
            | Self::Compare { .. }
            | Self::Plan { .. }
            | Self::Report { .. }
            | Self::Stop { .. } => "observe",
            Self::Patch { .. } | Self::Create { .. } => "mutate",
            Self::Format | Self::Check | Self::Test | Self::Build | Self::Validate { .. } => {
                "verify"
            }
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Observe { target } => format!("OBSERVE {target}"),
            Self::Read { path } => format!("READ {path}"),
            Self::Search { pattern, path } => format!("SEARCH {pattern} in {path}"),
            Self::Extract { path } => format!("EXTRACT {path}"),
            Self::Compare { left, right } => format!("COMPARE {left} | {right}"),
            Self::Plan { summary } => format!("PLAN {summary}"),
            Self::Patch { path, .. } => format!("PATCH {path}"),
            Self::Create { path, .. } => format!("CREATE {path}"),
            Self::Format => "FORMAT".into(),
            Self::Check => "CHECK".into(),
            Self::Test => "TEST".into(),
            Self::Build => "BUILD".into(),
            Self::Validate { note } => format!("VALIDATE {note}"),
            Self::Report { summary } => format!("REPORT {summary}"),
            Self::Stop { reason } => format!("STOP {reason}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpOutcome {
    Succeeded,
    Failed,
    Denied,
    Skipped,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpRecord {
    pub codon: Codon,
    pub outcome: OpOutcome,
    pub detail: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceRecord {
    pub path: String,
    pub fingerprint: String,
    pub score: f64,
    pub packet_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthorityBoundary {
    /// Immutable after transcript creation.
    pub frozen: bool,
    pub allow_observe: bool,
    pub allow_verify: bool,
    pub allow_mutate: bool,
    pub allow_shell: bool,
    pub allow_cortex_write: bool,
    pub workspace_only: bool,
    pub max_operations: usize,
    pub max_context_chars: usize,
}

impl Default for AuthorityBoundary {
    fn default() -> Self {
        Self {
            frozen: true,
            allow_observe: true,
            allow_verify: true,
            allow_mutate: false, // mutations require Forge path
            allow_shell: false,  // no unrestricted shell
            allow_cortex_write: false,
            workspace_only: true,
            max_operations: MAX_OPERATIONS,
            max_context_chars: MAX_CONTEXT_CHARS,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamEvent {
    pub layer: String, // DNA | RNA | PROTEIN
    pub verb: String,
    pub detail: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RnaTranscript {
    pub schema: String,
    pub transcript_id: String,
    pub mission: String,
    pub workspace: String,
    pub repo_fingerprint: String,
    pub bridge_packet_ids: Vec<String>,
    pub provenance: Vec<ProvenanceRecord>,
    pub operations: Vec<Codon>,
    pub op_results: Vec<OpRecord>,
    pub authority: AuthorityBoundary,
    pub allowed_tool_classes: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub status: RnaStatus,
    pub translation_summary: Option<String>,
    pub receipt_ref: Option<String>,
    pub stream: Vec<StreamEvent>,
    pub context_chars: usize,
    pub cancelled: bool,
}

impl RnaTranscript {
    pub fn is_expired(&self, now: DateTime<Utc>) -> bool {
        now >= self.expires_at || matches!(self.status, RnaStatus::Expired | RnaStatus::Decayed)
    }

    pub fn push_event(&mut self, layer: &str, verb: &str, detail: impl Into<String>) {
        self.stream.push(StreamEvent {
            layer: layer.into(),
            verb: verb.into(),
            detail: detail.into(),
            at: Utc::now(),
        });
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RnaReceipt {
    pub schema: String,
    pub receipt_id: String,
    pub transcript_id: String,
    pub mission: String,
    pub status: RnaStatus,
    pub created_at: DateTime<Utc>,
    pub expired_at: DateTime<Utc>,
    pub ops_succeeded: usize,
    pub ops_failed: usize,
    pub ops_denied: usize,
    pub bridge_packet_ids: Vec<String>,
    pub repo_fingerprint: String,
    pub summary: String,
    pub stream_digest: Vec<String>,
}

pub fn default_expiry() -> DateTime<Utc> {
    Utc::now() + Duration::minutes(DEFAULT_TTL_MINUTES)
}
