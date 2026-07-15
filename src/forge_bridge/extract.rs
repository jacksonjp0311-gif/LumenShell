//! Deterministic, LLM-free extraction for bridge indexing.

use super::model::{
    DocumentKind, EXTRACTION_VERSION, MAX_EXTRACT_CHARS, MAX_HEADINGS, MAX_KEYWORDS, MAX_SYMBOLS,
};

#[derive(Debug, Clone, Default)]
pub struct Extracted {
    pub headings: Vec<String>,
    pub symbols: Vec<String>,
    pub config_keys: Vec<String>,
    pub keywords: Vec<String>,
    pub extract: String,
    pub extraction_version: String,
}

pub fn extract(kind: DocumentKind, text: &str) -> Extracted {
    let mut out = match kind {
        DocumentKind::Rust => extract_rust(text),
        DocumentKind::Markdown => extract_markdown(text),
        DocumentKind::Toml => extract_toml_like(text),
        DocumentKind::Json => extract_json_like(text),
        DocumentKind::Yaml => extract_yaml_like(text),
        DocumentKind::Text | DocumentKind::Other => extract_text(text),
    };
    out.headings.truncate(MAX_HEADINGS);
    out.symbols.truncate(MAX_SYMBOLS);
    out.config_keys.truncate(MAX_SYMBOLS);
    out.keywords.truncate(MAX_KEYWORDS);
    if out.extract.chars().count() > MAX_EXTRACT_CHARS {
        out.extract = out
            .extract
            .chars()
            .take(MAX_EXTRACT_CHARS)
            .collect::<String>()
            + "…";
    }
    out.extraction_version = EXTRACTION_VERSION.into();
    out
}

fn extract_rust(text: &str) -> Extracted {
    let mut headings = Vec::new();
    let mut symbols = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("//!") {
            let h = rest.trim();
            if !h.is_empty() && headings.len() < MAX_HEADINGS {
                headings.push(h.to_string());
            }
        }
        if let Some(name) = capture_rust_item(trimmed) {
            if !symbols.contains(&name) {
                symbols.push(name);
            }
        }
    }
    let keywords = keywords_from(text, &["fn", "struct", "enum", "mod", "impl", "pub", "use"]);
    let extract = first_non_empty_lines(text, 8);
    Extracted {
        headings,
        symbols,
        config_keys: Vec::new(),
        keywords,
        extract,
        extraction_version: String::new(),
    }
}

fn capture_rust_item(line: &str) -> Option<String> {
    let line = line.trim_start();
    // strip visibility / attributes prefixes roughly
    let line = line
        .strip_prefix("pub(crate) ")
        .or_else(|| line.strip_prefix("pub(super) "))
        .or_else(|| line.strip_prefix("pub "))
        .unwrap_or(line);
    for prefix in [
        "fn ", "struct ", "enum ", "trait ", "mod ", "type ", "const ", "static ",
    ] {
        if let Some(rest) = line.strip_prefix(prefix) {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    if let Some(rest) = line.strip_prefix("impl ") {
        // impl Trait for Type / impl Type
        let cleaned = rest.split('<').next().unwrap_or(rest).trim();
        let name = cleaned
            .split_whitespace()
            .last()
            .unwrap_or("")
            .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .to_string();
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn extract_markdown(text: &str) -> Extracted {
    let mut headings = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') {
            let h = trimmed.trim_start_matches('#').trim();
            if !h.is_empty() {
                headings.push(h.to_string());
            }
        }
    }
    let keywords = keywords_from(text, &[]);
    let extract = first_non_empty_lines(text, 10);
    Extracted {
        headings,
        symbols: Vec::new(),
        config_keys: Vec::new(),
        keywords,
        extract,
        extraction_version: String::new(),
    }
}

fn extract_toml_like(text: &str) -> Extracted {
    let mut headings = Vec::new();
    let mut config_keys = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            headings.push(trimmed.trim_matches(['[', ']']).to_string());
        } else if let Some((key, _)) = trimmed.split_once('=') {
            let key = key.trim();
            if !key.is_empty() && !key.starts_with('#') {
                config_keys.push(key.to_string());
            }
        }
    }
    let keywords = keywords_from(text, &[]);
    Extracted {
        headings,
        symbols: Vec::new(),
        config_keys,
        keywords,
        extract: first_non_empty_lines(text, 12),
        extraction_version: String::new(),
    }
}

fn extract_json_like(text: &str) -> Extracted {
    let mut config_keys = Vec::new();
    // Rough top-level / nested key grab: "key":
    for part in text.split('"').skip(1).step_by(2) {
        // only keep identifier-like keys
        if part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
            && !part.is_empty()
            && part.len() < 64
        {
            if !config_keys.contains(&part.to_string()) {
                config_keys.push(part.to_string());
            }
        }
        if config_keys.len() >= MAX_SYMBOLS {
            break;
        }
    }
    Extracted {
        headings: Vec::new(),
        symbols: Vec::new(),
        config_keys,
        keywords: keywords_from(text, &[]),
        extract: first_non_empty_lines(text, 8),
        extraction_version: String::new(),
    }
}

fn extract_yaml_like(text: &str) -> Extracted {
    let mut config_keys = Vec::new();
    let mut headings = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once(':') {
            let key = key.trim();
            if !key.is_empty() && !key.starts_with('-') {
                if line.starts_with(|c: char| !c.is_whitespace()) {
                    headings.push(key.to_string());
                }
                config_keys.push(key.to_string());
            }
        }
    }
    Extracted {
        headings,
        symbols: Vec::new(),
        config_keys,
        keywords: keywords_from(text, &[]),
        extract: first_non_empty_lines(text, 10),
        extraction_version: String::new(),
    }
}

fn extract_text(text: &str) -> Extracted {
    Extracted {
        headings: Vec::new(),
        symbols: Vec::new(),
        config_keys: Vec::new(),
        keywords: keywords_from(text, &[]),
        extract: first_non_empty_lines(text, 10),
        extraction_version: String::new(),
    }
}

fn first_non_empty_lines(text: &str, n: usize) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take(n)
        .collect::<Vec<_>>()
        .join("\n")
}

fn keywords_from(text: &str, extra_stop: &[&str]) -> Vec<String> {
    const STOP: &[&str] = &[
        "the", "and", "for", "with", "that", "this", "from", "into", "use", "let", "mut", "pub",
        "fn", "mod", "impl", "self", "super", "crate", "true", "false", "null", "none", "some",
        "type", "where", "return", "else", "then", "when", "what", "your", "have", "been", "will",
        "are", "was", "were", "not", "but", "can", "all", "any", "out", "via", "per",
    ];
    let mut counts: Vec<(String, usize)> = Vec::new();
    for raw in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-') {
        let w = raw.to_ascii_lowercase();
        if w.len() < 3 || w.len() > 40 {
            continue;
        }
        if STOP.contains(&w.as_str()) || extra_stop.contains(&w.as_str()) {
            continue;
        }
        if let Some((_, n)) = counts.iter_mut().find(|(k, _)| k == &w) {
            *n += 1;
        } else if counts.len() < 200 {
            counts.push((w, 1));
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    counts
        .into_iter()
        .take(MAX_KEYWORDS)
        .map(|(k, _)| k)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_rust_extraction() {
        let src = r#"
//! Bridge module
pub fn fingerprint(bytes: &[u8]) -> String { String::new() }
pub struct BridgeIndex { pub n: u32 }
enum Op { Read, Write }
"#;
        let a = extract(DocumentKind::Rust, src);
        let b = extract(DocumentKind::Rust, src);
        assert_eq!(a.symbols, b.symbols);
        assert!(a.symbols.iter().any(|s| s == "fingerprint"));
        assert!(a.symbols.iter().any(|s| s == "BridgeIndex"));
        assert!(a.symbols.iter().any(|s| s == "Op"));
        assert!(!a.extract.is_empty());
        assert_eq!(a.extraction_version, EXTRACTION_VERSION);
    }

    #[test]
    fn markdown_headings() {
        let md = "# Title\n\nBody\n\n## Section\n";
        let e = extract(DocumentKind::Markdown, md);
        assert_eq!(e.headings, vec!["Title".to_string(), "Section".to_string()]);
    }

    #[test]
    fn toml_keys() {
        let t = "[package]\nname = \"lumenshell\"\nversion = \"0.8.7\"\n";
        let e = extract(DocumentKind::Toml, t);
        assert!(e.headings.iter().any(|h| h == "package"));
        assert!(e.config_keys.iter().any(|k| k == "name"));
    }
}
