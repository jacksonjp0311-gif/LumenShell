//! Deterministic weighted ranking over the bridge index.

use super::model::{BridgeIndex, DocumentKind, RankedHit, MAX_PROMPT_RECORDS};
use super::paths::normalize_repo_path;

#[derive(Debug, Clone)]
struct Scored {
    hit: RankedHit,
}

pub fn query_index(index: &BridgeIndex, query: &str, limit: usize) -> Vec<RankedHit> {
    let q = query.trim();
    if q.is_empty() || index.documents.is_empty() {
        return Vec::new();
    }
    let terms: Vec<String> = q
        .split_whitespace()
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| t.len() >= 2)
        .collect();
    if terms.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<Scored> = Vec::new();
    for doc in &index.documents {
        let mut score = 0.0_f64;
        let mut reasons = Vec::new();
        let path_l = doc.path.to_ascii_lowercase();
        let file_name = path_l.rsplit('/').next().unwrap_or(&path_l);

        // Exact path match
        let norm_q = normalize_repo_path(q).to_ascii_lowercase();
        if path_l == norm_q || path_l.ends_with(&norm_q) {
            score += 100.0;
            reasons.push("exact_path".into());
        }

        // Filename match
        for term in &terms {
            if file_name == term || file_name.contains(term) {
                score += 40.0;
                reasons.push(format!("filename:{term}"));
                break;
            }
        }

        // Path segment overlap
        for term in &terms {
            if path_l.contains(term) {
                score += 18.0;
                reasons.push(format!("path:{term}"));
            }
        }

        // Symbol match
        for term in &terms {
            for sym in &doc.symbols {
                if sym.eq_ignore_ascii_case(term) || sym.to_ascii_lowercase().contains(term) {
                    score += 35.0;
                    reasons.push(format!("symbol:{sym}"));
                    break;
                }
            }
        }

        // Heading match
        for term in &terms {
            for h in &doc.headings {
                if h.to_ascii_lowercase().contains(term) {
                    score += 22.0;
                    reasons.push(format!("heading:{h}"));
                    break;
                }
            }
        }

        // Keyword overlap
        let mut kw_hits = 0usize;
        for term in &terms {
            if doc.keywords.iter().any(|k| k == term || k.contains(term)) {
                kw_hits += 1;
            }
            if doc
                .config_keys
                .iter()
                .any(|k| k.eq_ignore_ascii_case(term) || k.to_ascii_lowercase().contains(term))
            {
                score += 12.0;
                reasons.push(format!("config_key:{term}"));
            }
        }
        if kw_hits > 0 {
            score += 10.0 * kw_hits as f64;
            reasons.push(format!("keywords:{kw_hits}"));
        }

        // Extract text weak overlap
        let extract_l = doc.extract.to_ascii_lowercase();
        for term in &terms {
            if extract_l.contains(term) {
                score += 6.0;
            }
        }

        // Document kind relevance (weak)
        score += kind_bonus(doc.kind, &terms);

        // Recency only as a weak signal (scan order already similar; use scanned_at offset)
        // Prefer documents from the latest scan_id if mixed (should not happen).
        if !doc.scan_id.is_empty() && doc.scan_id == index.scan_id {
            score += 1.0;
        }

        if score > 0.0 {
            reasons.sort();
            reasons.dedup();
            scored.push(Scored {
                hit: RankedHit {
                    path: doc.path.clone(),
                    fingerprint: doc.fingerprint.clone(),
                    kind: doc.kind,
                    score,
                    reasons,
                    extract: doc.extract.clone(),
                    symbols: doc.symbols.iter().take(12).cloned().collect(),
                    headings: doc.headings.iter().take(8).cloned().collect(),
                },
            });
        }
    }

    scored.sort_by(|a, b| {
        b.hit
            .score
            .partial_cmp(&a.hit.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.hit.path.cmp(&b.hit.path))
    });

    let limit = limit.max(1);
    scored.into_iter().take(limit).map(|s| s.hit).collect()
}

fn kind_bonus(kind: DocumentKind, terms: &[String]) -> f64 {
    let rusty = terms.iter().any(|t| {
        matches!(
            t.as_str(),
            "rust" | "mod" | "fn" | "struct" | "cargo" | "crate" | "module"
        )
    });
    let docs = terms.iter().any(|t| {
        matches!(
            t.as_str(),
            "readme" | "docs" | "doc" | "guide" | "markdown" | "md"
        )
    });
    match kind {
        DocumentKind::Rust if rusty => 8.0,
        DocumentKind::Markdown if docs => 8.0,
        DocumentKind::Toml if terms.iter().any(|t| t == "cargo" || t == "config") => 6.0,
        DocumentKind::Rust => 2.0,
        DocumentKind::Markdown => 1.5,
        _ => 0.5,
    }
}

/// Bound for prompt injection — max six records.
pub fn for_prompt(hits: &[RankedHit]) -> Vec<&RankedHit> {
    hits.iter().take(MAX_PROMPT_RECORDS).collect()
}

#[cfg(test)]
mod tests {
    use super::super::model::{IndexedDocument, EXTRACTION_VERSION};
    use super::*;
    use chrono::Utc;

    fn doc(
        path: &str,
        symbols: &[&str],
        headings: &[&str],
        keywords: &[&str],
        extract: &str,
    ) -> IndexedDocument {
        IndexedDocument {
            path: path.into(),
            fingerprint: format!("fp-{path}"),
            byte_count: 100,
            kind: DocumentKind::from_path(path),
            headings: headings.iter().map(|s| (*s).into()).collect(),
            symbols: symbols.iter().map(|s| (*s).into()).collect(),
            config_keys: Vec::new(),
            keywords: keywords.iter().map(|s| (*s).into()).collect(),
            extract: extract.into(),
            extraction_version: EXTRACTION_VERSION.into(),
            scanned_at: Utc::now(),
            scan_id: "s1".into(),
        }
    }

    #[test]
    fn weighted_ranking_prefers_symbol_and_path() {
        let index = BridgeIndex {
            schema: "t".into(),
            generated_at: Utc::now(),
            scan_id: "s1".into(),
            root: "/tmp".into(),
            document_count: 3,
            excluded_count: 0,
            documents: vec![
                doc(
                    "src/memory.rs",
                    &["store"],
                    &["memory"],
                    &["memory"],
                    "session memory helpers",
                ),
                doc(
                    "src/forge_bridge/query.rs",
                    &["query_index", "RankedHit"],
                    &["Deterministic weighted ranking"],
                    &["bridge", "query", "ranking"],
                    "weighted ranking over the bridge index",
                ),
                doc(
                    "README.md",
                    &[],
                    &["LumenShell"],
                    &["shell"],
                    "an AI-human shell",
                ),
            ],
        };

        let hits = query_index(&index, "bridge query workspace", 6);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].path, "src/forge_bridge/query.rs");
        assert!(hits[0].score > hits.get(1).map(|h| h.score).unwrap_or(0.0));
        assert!(!hits[0].reasons.is_empty());
        assert_eq!(for_prompt(&hits).len(), hits.len().min(6));
    }
}
