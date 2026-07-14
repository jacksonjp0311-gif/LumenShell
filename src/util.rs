//! Small shared utilities.

use std::fs;
use std::path::Path;

use crate::error::{LumenError, LumenResult};

/// Read a text file and strip a UTF-8 BOM if present (PowerShell Set-Content often adds one).
pub fn read_text_strip_bom(path: &Path) -> LumenResult<String> {
    let raw = fs::read_to_string(path).map_err(LumenError::Io)?;
    Ok(strip_bom(&raw))
}

pub fn strip_bom(s: &str) -> String {
    s.strip_prefix('\u{feff}').unwrap_or(s).to_string()
}
