//! Local durable API key store for cloud minds (NEMO / GROK).
//!
//! - Path: `~/.lumenshell/secrets/provider_keys.json`
//! - Never written to config.json, Cortex, history, receipts, or git
//! - Precedence at read: process env → session RAM → durable store
//! - Values are lightly obfuscated (not a substitute for OS secret vaults;
//!   keeps casual inspection from reading plain keys in the data dir)

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::error::{LumenError, LumenResult};

const OBFUSCATE_TAG: &str = "lumen.obf.v1:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeySlot {
    OpenRouter,
    Xai,
}

impl KeySlot {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OpenRouter => "openrouter",
            Self::Xai => "xai",
        }
    }

    pub fn env_names(self) -> &'static [&'static str] {
        match self {
            Self::OpenRouter => &["OPENROUTER_API_KEY"],
            Self::Xai => &["XAI_API_KEY", "GROK_API_KEY", "SPACEXAI_API_KEY"],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OpenRouter => "OpenRouter (NEMO / cloud)",
            Self::Xai => "xAI (GROK)",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_lowercase().as_str() {
            "openrouter" | "or" | "nemo" | "nemotron" | "router" => Some(Self::OpenRouter),
            "xai" | "grok" | "spacexai" => Some(Self::Xai),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct StoreFile {
    /// schema marker
    #[serde(default = "default_schema")]
    schema: String,
    /// slot → obfuscated key
    #[serde(default)]
    keys: BTreeMap<String, String>,
}

fn default_schema() -> String {
    "lumen.keystore.v1".into()
}

fn secrets_dir() -> LumenResult<PathBuf> {
    Ok(Config::data_dir()?.join("secrets"))
}

fn store_path() -> LumenResult<PathBuf> {
    Ok(secrets_dir()?.join("provider_keys.json"))
}

fn load_store() -> LumenResult<StoreFile> {
    let path = store_path()?;
    if !path.is_file() {
        return Ok(StoreFile {
            schema: default_schema(),
            keys: BTreeMap::new(),
        });
    }
    let raw = crate::util::read_text_strip_bom(&path)?;
    serde_json::from_str(&raw).map_err(|e| LumenError::Other(format!("keystore parse: {e}")))
}

fn save_store(store: &StoreFile) -> LumenResult<()> {
    let dir = secrets_dir()?;
    fs::create_dir_all(&dir)?;
    let path = store_path()?;
    let raw = serde_json::to_string_pretty(store)
        .map_err(|e| LumenError::Other(format!("keystore encode: {e}")))?;
    fs::write(&path, raw)?;
    // Best-effort restrict on Unix; Windows ACLs left to user profile privacy.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// Simple reversible obfuscation (XOR + base64) — not cryptographic vaulting.
fn obfuscate(plain: &str) -> String {
    let key = b"LumenKeystoreMesh2026!";
    let xored: Vec<u8> = plain
        .as_bytes()
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    format!("{OBFUSCATE_TAG}{}", b64_encode(&xored))
}

fn deobfuscate(stored: &str) -> Option<String> {
    let payload = stored.strip_prefix(OBFUSCATE_TAG)?;
    let bytes = b64_decode(payload)?;
    let key = b"LumenKeystoreMesh2026!";
    let plain: Vec<u8> = bytes
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect();
    String::from_utf8(plain).ok()
}

fn b64_encode(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(T[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(T[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u8> {
        match c {
            b'A'..=b'Z' => Some(c - b'A'),
            b'a'..=b'z' => Some(c - b'a' + 26),
            b'0'..=b'9' => Some(c - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            b'=' => Some(0),
            _ => None,
        }
    }
    let bytes = s.as_bytes();
    if bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::new();
    for chunk in bytes.chunks(4) {
        let a = val(chunk[0])? as u32;
        let b = val(chunk[1])? as u32;
        let c = val(chunk[2])? as u32;
        let d = val(chunk[3])? as u32;
        let n = (a << 18) | (b << 12) | (c << 6) | d;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk[2] != b'=' {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk[3] != b'=' {
            out.push((n & 0xff) as u8);
        }
    }
    Some(out)
}

/// Persist a key durably under ~/.lumenshell/secrets/.
pub fn save_key(slot: KeySlot, plain: &str) -> LumenResult<()> {
    let plain = plain.trim();
    if plain.is_empty() {
        return Err(LumenError::InvalidArgs("API key cannot be empty".into()));
    }
    let mut store = load_store()?;
    store.keys.insert(slot.as_str().into(), obfuscate(plain));
    store.schema = default_schema();
    save_store(&store)
}

/// Remove durable key for a slot.
pub fn clear_key(slot: KeySlot) -> LumenResult<bool> {
    let mut store = load_store()?;
    let removed = store.keys.remove(slot.as_str()).is_some();
    if removed {
        save_store(&store)?;
    }
    Ok(removed)
}

/// Load durable key only (no env / session).
pub fn load_key(slot: KeySlot) -> Option<String> {
    let store = load_store().ok()?;
    let stored = store.keys.get(slot.as_str())?;
    deobfuscate(stored)
}

/// True if durable store has a non-empty key for this slot.
pub fn has_stored_key(slot: KeySlot) -> bool {
    load_key(slot).map(|k| !k.is_empty()).unwrap_or(false)
}

/// Env var present for this slot?
pub fn has_env_key(slot: KeySlot) -> bool {
    slot.env_names().iter().any(|name| {
        std::env::var(name)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    })
}

pub fn env_key(slot: KeySlot) -> Option<String> {
    for name in slot.env_names() {
        if let Ok(v) = std::env::var(name) {
            let t = v.trim().to_string();
            if !t.is_empty() {
                return Some(t);
            }
        }
    }
    None
}

/// Human path for messaging.
pub fn store_path_display() -> String {
    store_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "~/.lumenshell/secrets/provider_keys.json".into())
}

/// Status line for pulse / api menu.
pub fn status_for(slot: KeySlot) -> (&'static str, String) {
    if has_env_key(slot) {
        ("ready", format!("{} · env", slot.label()))
    } else if has_stored_key(slot) {
        ("ready", format!("{} · keystore", slot.label()))
    } else {
        (
            "setup",
            format!("api key {} save  · or set env", slot.as_str()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_obfuscation() {
        let s = "sk-test-secret-12345";
        let o = obfuscate(s);
        assert!(o.starts_with(OBFUSCATE_TAG));
        assert_eq!(deobfuscate(&o).unwrap(), s);
    }
}
