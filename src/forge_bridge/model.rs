//! Bridge data models — index documents, packets, and runtime state.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

pub const INDEX_SCHEMA: &str = "lumen.forge.bridge.index.v1";
pub const PACKET_SCHEMA: &str = "lumen.forge.bridge.packet.v1";
pub const STATE_SCHEMA: &str = "lumen.forge.bridge.state.v1";
pub const EXTRACTION_VERSION: &str = "1";
pub const MAX_FILE_BYTES: u64 = 256 * 1024;
pub const MAX_PACKET_BYTES: usize = 48 * 1024;
pub const MAX_PROMPT_RECORDS: usize = 6;
pub const MAX_EXTRACT_CHARS: usize = 480;
pub const MAX_KEYWORDS: usize = 24;
pub const MAX_HEADINGS: usize = 32;
pub const MAX_SYMBOLS: usize = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Rust,
    Markdown,
    Toml,
    Json,
    Yaml,
    Text,
    Other,
}

impl DocumentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::Markdown => "markdown",
            Self::Toml => "toml",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Text => "text",
            Self::Other => "other",
        }
    }

    pub fn from_path(path: &str) -> Self {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".rs") {
            Self::Rust
        } else if lower.ends_with(".md") || lower.ends_with(".mdx") {
            Self::Markdown
        } else if lower.ends_with(".toml") {
            Self::Toml
        } else if lower.ends_with(".json") {
            Self::Json
        } else if lower.ends_with(".yaml") || lower.ends_with(".yml") {
            Self::Yaml
        } else if lower.ends_with(".txt") || lower.ends_with(".log") {
            Self::Text
        } else {
            Self::Other
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexedDocument {
    pub path: String,
    pub fingerprint: String,
    pub byte_count: u64,
    pub kind: DocumentKind,
    pub headings: Vec<String>,
    pub symbols: Vec<String>,
    pub config_keys: Vec<String>,
    pub keywords: Vec<String>,
    pub extract: String,
    pub extraction_version: String,
    pub scanned_at: DateTime<Utc>,
    pub scan_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeIndex {
    pub schema: String,
    pub generated_at: DateTime<Utc>,
    pub scan_id: String,
    pub root: String,
    pub document_count: usize,
    pub excluded_count: usize,
    pub documents: Vec<IndexedDocument>,
}

impl BridgeIndex {
    pub fn empty(root: &str) -> Self {
        Self {
            schema: INDEX_SCHEMA.into(),
            generated_at: Utc::now(),
            scan_id: String::new(),
            root: root.into(),
            document_count: 0,
            excluded_count: 0,
            documents: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedHit {
    pub path: String,
    pub fingerprint: String,
    pub kind: DocumentKind,
    pub score: f64,
    pub reasons: Vec<String>,
    pub extract: String,
    pub symbols: Vec<String>,
    pub headings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextPacket {
    pub schema: String,
    pub packet_id: String,
    pub query: String,
    pub created_at: DateTime<Utc>,
    pub sources: Vec<PacketSource>,
    pub ranked: Vec<RankedHit>,
    pub extracts: Vec<String>,
    pub byte_budget: usize,
    pub byte_size: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PacketSource {
    pub path: String,
    pub fingerprint: String,
    pub kind: DocumentKind,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeState {
    pub schema: String,
    pub initialized: bool,
    pub last_scan_id: Option<String>,
    pub last_scan_at: Option<DateTime<Utc>>,
    pub document_count: usize,
    pub excluded_count: usize,
    pub packet_count: usize,
    pub last_query: Option<String>,
}

impl Default for BridgeState {
    fn default() -> Self {
        Self {
            schema: STATE_SCHEMA.into(),
            initialized: false,
            last_scan_id: None,
            last_scan_at: None,
            document_count: 0,
            excluded_count: 0,
            packet_count: 0,
            last_query: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheck {
    pub name: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub schema: String,
    pub generated_at: DateTime<Utc>,
    pub status: String,
    pub checks: Vec<DoctorCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeReceipt {
    pub id: String,
    pub kind: String,
    pub created_at: DateTime<Utc>,
    pub detail: String,
    pub packet_id: Option<String>,
    pub ok: bool,
}
