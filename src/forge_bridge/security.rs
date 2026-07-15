//! Secret, binary, and size exclusion for bridge scanning.

use super::model::MAX_FILE_BYTES;
use super::paths::normalize_repo_path;

/// Why a path/content was excluded from indexing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exclusion {
    PathPrefix,
    SecretFilename,
    Oversized,
    Binary,
    SecretContent,
}

impl Exclusion {
    #[allow(dead_code)]
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::PathPrefix => "path_prefix",
            Self::SecretFilename => "secret_filename",
            Self::Oversized => "oversized",
            Self::Binary => "binary",
            Self::SecretContent => "secret_content",
        }
    }
}

const SKIP_PREFIXES: &[&str] = &[".git/", ".lumen/", "target/"];

const SECRET_NAME_MARKERS: &[&str] = &[
    ".env",
    "credentials",
    "credential",
    "secret",
    "secrets",
    "vault",
    "private_key",
    "private-key",
    "id_rsa",
    "id_ed25519",
    "id_ecdsa",
    ".pem",
    ".p12",
    ".pfx",
    ".keystore",
    "token",
    "tokens",
    "authorization",
    "auth_token",
    "api_key",
    "apikey",
    "passwd",
    "password",
];

const SECRET_CONTENT_PATTERNS: &[&str] = &[
    "api_key",
    "api-key",
    "apikey",
    "bearer ",
    "authorization:",
    "private_key",
    "private-key",
    "-----begin ",
    "password=",
    "password:",
    "client_secret",
    "access_token",
    "secret_key",
    "aws_secret",
    "x-api-key",
];

/// Exclude by path only (before reading content).
pub fn exclude_path(path: &str) -> Option<Exclusion> {
    let norm = normalize_repo_path(path);
    let lower = norm.to_ascii_lowercase();

    for prefix in SKIP_PREFIXES {
        if lower.starts_with(prefix) || lower == prefix.trim_end_matches('/') {
            return Some(Exclusion::PathPrefix);
        }
    }

    if lower.ends_with(".env") || lower.contains("/.env") || lower.starts_with(".env") {
        return Some(Exclusion::SecretFilename);
    }

    let file_name = lower.rsplit('/').next().unwrap_or(&lower);
    for marker in SECRET_NAME_MARKERS {
        if file_name == *marker
            || file_name.starts_with(&format!("{marker}."))
            || file_name.ends_with(marker)
            || file_name.contains(marker)
        {
            // avoid over-matching ordinary names like "tokenize" — require token-ish markers
            if matches!(
                *marker,
                "token"
                    | "tokens"
                    | "secret"
                    | "secrets"
                    | "credential"
                    | "credentials"
                    | "password"
                    | "passwd"
                    | "authorization"
            ) {
                // require separator adjacency for soft markers
                if file_name.contains(&format!("_{marker}"))
                    || file_name.contains(&format!("-{marker}"))
                    || file_name.contains(&format!("{marker}_"))
                    || file_name.contains(&format!("{marker}-"))
                    || file_name.contains(&format!(".{marker}"))
                    || file_name == *marker
                    || file_name.starts_with(marker)
                    || file_name.ends_with(marker)
                {
                    return Some(Exclusion::SecretFilename);
                }
            } else {
                return Some(Exclusion::SecretFilename);
            }
        }
    }

    // Binary extensions
    if is_binary_extension(&lower) {
        return Some(Exclusion::Binary);
    }

    None
}

pub fn exclude_size(byte_count: u64) -> Option<Exclusion> {
    if byte_count > MAX_FILE_BYTES {
        Some(Exclusion::Oversized)
    } else {
        None
    }
}

pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    // NUL byte is a strong binary signal
    if bytes.iter().any(|b| *b == 0) {
        return true;
    }
    let sample = &bytes[..bytes.len().min(8192)];
    let non_text = sample
        .iter()
        .filter(|b| {
            let c = **b;
            c < 0x09 || (c > 0x0d && c < 0x20 && c != 0x1b)
        })
        .count();
    // >30% control bytes → treat as binary
    non_text * 100 / sample.len() > 30
}

pub fn exclude_content(text: &str) -> Option<Exclusion> {
    let lower = text.to_ascii_lowercase();
    for pattern in SECRET_CONTENT_PATTERNS {
        if lower.contains(pattern) {
            return Some(Exclusion::SecretContent);
        }
    }
    // Heuristic: long high-entropy bearer-like tokens
    if contains_bearer_token_shape(&lower) {
        return Some(Exclusion::SecretContent);
    }
    None
}

fn contains_bearer_token_shape(lower: &str) -> bool {
    for token in lower.split_whitespace() {
        if token.starts_with("sk-") && token.len() > 20 {
            return true;
        }
        if token.starts_with("ghp_") && token.len() > 20 {
            return true;
        }
        if token.starts_with("xox") && token.len() > 20 {
            return true;
        }
    }
    false
}

fn is_binary_extension(lower_path: &str) -> bool {
    const EXTS: &[&str] = &[
        ".exe", ".dll", ".so", ".dylib", ".a", ".lib", ".o", ".obj", ".pdb", ".bin", ".png",
        ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".bmp", ".pdf", ".zip", ".gz", ".7z", ".rar",
        ".tar", ".wasm", ".class", ".jar", ".pyc", ".pyo", ".rlib", ".rmeta",
    ];
    EXTS.iter().any(|ext| lower_path.ends_with(ext))
}

/// Stable FNV-1a content fingerprint (hex + length).
pub fn fingerprint(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}:{}", hash, bytes.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_filename_exclusion() {
        assert_eq!(exclude_path(".env"), Some(Exclusion::SecretFilename));
        assert_eq!(
            exclude_path("config/.env.local"),
            Some(Exclusion::SecretFilename)
        );
        assert_eq!(
            exclude_path("secrets/api_key.txt"),
            Some(Exclusion::SecretFilename)
        );
        assert_eq!(
            exclude_path("certs/server.pem"),
            Some(Exclusion::SecretFilename)
        );
        assert_eq!(exclude_path("id_rsa"), Some(Exclusion::SecretFilename));
        assert!(exclude_path("src/lib.rs").is_none());
        assert!(exclude_path("README.md").is_none());
    }

    #[test]
    fn secret_content_exclusion() {
        assert_eq!(
            exclude_content("Authorization: Bearer abc"),
            Some(Exclusion::SecretContent)
        );
        assert_eq!(
            exclude_content("api_key = \"sk-test-12345678901234567890\""),
            Some(Exclusion::SecretContent)
        );
        assert_eq!(
            exclude_content("-----BEGIN PRIVATE KEY-----"),
            Some(Exclusion::SecretContent)
        );
        assert!(exclude_content("pub fn main() {}").is_none());
    }

    #[test]
    fn binary_detection() {
        assert!(looks_binary(&[0x00, 0x01, 0x02, 0xff]));
        assert!(!looks_binary(b"fn main() { println!(\"hi\"); }"));
        assert_eq!(
            exclude_path("target/debug/lumen.exe"),
            Some(Exclusion::PathPrefix)
        );
        assert_eq!(exclude_path("assets/icon.png"), Some(Exclusion::Binary));
    }

    #[test]
    fn file_size_exclusion() {
        assert_eq!(exclude_size(MAX_FILE_BYTES + 1), Some(Exclusion::Oversized));
        assert!(exclude_size(MAX_FILE_BYTES).is_none());
        assert!(exclude_size(100).is_none());
    }

    #[test]
    fn stable_fingerprints() {
        let a = fingerprint(b"hello bridge");
        let b = fingerprint(b"hello bridge");
        let c = fingerprint(b"hello bridge!");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a.contains(':'));
    }
}
