//! Lightweight, local learning receipts for PHI.
//!
//! This does not mutate model weights. It records explicit human feedback and
//! approved corrections as replayable JSONL examples for retrieval/evaluation
//! and, later, curated fine-tuning.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackKind {
    Good,
    Bad,
    Correction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearningReceipt {
    pub id: String,
    pub created: DateTime<Utc>,
    pub kind: FeedbackKind,
    pub prompt: String,
    pub response: String,
    pub feedback: String,
    pub provider: String,
    pub model: String,
    pub approved: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LearningStore {
    pub receipts: Vec<LearningReceipt>,
}

impl LearningStore {
    pub fn path() -> LumenResult<PathBuf> {
        Ok(Config::data_dir()?.join("learning").join("feedback.jsonl"))
    }

    pub fn load() -> LumenResult<Self> {
        let path = Self::path()?;
        let mut receipts = Vec::new();
        if path.exists() {
            let raw = crate::util::read_text_strip_bom(&path)?;
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                if let Ok(receipt) = serde_json::from_str(line) {
                    receipts.push(receipt);
                }
            }
        }
        if receipts.len() > 2_000 {
            receipts.drain(0..receipts.len() - 2_000);
        }
        Ok(Self { receipts })
    }

    pub fn record(
        &mut self,
        kind: FeedbackKind,
        prompt: &str,
        response: &str,
        feedback: &str,
        provider: &str,
        model: &str,
    ) -> LumenResult<&LearningReceipt> {
        if prompt.trim().is_empty() || response.trim().is_empty() {
            return Err(LumenError::Other(
                "no PHI exchange available to rate".into(),
            ));
        }
        let receipt = LearningReceipt {
            id: uuid::Uuid::new_v4().to_string(),
            created: Utc::now(),
            kind,
            prompt: truncate(prompt, 2_000),
            response: truncate(response, 4_000),
            feedback: truncate(feedback, 1_000),
            provider: provider.to_string(),
            model: model.to_string(),
            approved: true,
        };
        let path = Self::path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = OpenOptions::new().create(true).append(true).open(path)?;
        let json = serde_json::to_string(&receipt)
            .map_err(|e| LumenError::Other(format!("feedback encode: {e}")))?;
        writeln!(file, "{json}")?;
        self.receipts.push(receipt);
        Ok(self.receipts.last().expect("receipt was just appended"))
    }

    pub fn export_jsonl(&self) -> LumenResult<PathBuf> {
        let path = Config::data_dir()?
            .join("learning")
            .join("approved-training.jsonl");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create(&path)?;
        for r in self
            .receipts
            .iter()
            .filter(|r| r.approved && r.kind != FeedbackKind::Bad)
        {
            let preferred = if r.kind == FeedbackKind::Correction && !r.feedback.is_empty() {
                &r.feedback
            } else {
                &r.response
            };
            let row = serde_json::json!({
                "messages": [
                    {"role": "user", "content": r.prompt},
                    {"role": "assistant", "content": preferred}
                ],
                "receipt_id": r.id,
                "label": format!("{:?}", r.kind).to_lowercase()
            });
            writeln!(file, "{row}")?;
        }
        Ok(path)
    }
}

fn truncate(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_kind_serializes_stably() {
        assert_eq!(
            serde_json::to_string(&FeedbackKind::Correction).unwrap(),
            "\"correction\""
        );
    }
}
