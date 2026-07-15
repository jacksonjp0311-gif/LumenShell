//! Bridge health checks.

use std::path::Path;

use chrono::Utc;

use super::model::{DoctorCheck, DoctorReport};
use super::paths::{bridge_root, index_path, packets_dir, receipts_dir, state_path};
use super::scan::{load_index, load_state};
use crate::error::LumenResult;

pub fn run_doctor(repo: &Path) -> LumenResult<DoctorReport> {
    let mut checks = Vec::new();

    let bridge = bridge_root(repo);
    checks.push(DoctorCheck {
        name: "bridge_dir".into(),
        status: if bridge.is_dir() {
            "pass".into()
        } else {
            "warn".into()
        },
        detail: bridge.display().to_string(),
    });

    let state = load_state(repo).unwrap_or_default();
    checks.push(DoctorCheck {
        name: "initialized".into(),
        status: if state.initialized {
            "pass".into()
        } else {
            "warn".into()
        },
        detail: if state.initialized {
            "bridge state present".into()
        } else {
            "run: forge bridge init".into()
        },
    });

    let index_p = index_path(repo);
    let index = load_index(repo).ok().flatten();
    checks.push(DoctorCheck {
        name: "index".into(),
        status: if index.is_some() {
            "pass".into()
        } else if index_p.exists() {
            "fail".into()
        } else {
            "warn".into()
        },
        detail: match &index {
            Some(i) => format!(
                "{} documents ({} excluded) scan={}",
                i.document_count, i.excluded_count, i.scan_id
            ),
            None => "no index — run: forge bridge scan".into(),
        },
    });

    checks.push(DoctorCheck {
        name: "state_file".into(),
        status: if state_path(repo).is_file() {
            "pass".into()
        } else {
            "warn".into()
        },
        detail: state_path(repo).display().to_string(),
    });

    checks.push(DoctorCheck {
        name: "packets_dir".into(),
        status: if packets_dir(repo).is_dir() {
            "pass".into()
        } else {
            "warn".into()
        },
        detail: format!("packet_count≈{}", state.packet_count),
    });

    checks.push(DoctorCheck {
        name: "receipts_dir".into(),
        status: if receipts_dir(repo).is_dir() {
            "pass".into()
        } else {
            "warn".into()
        },
        detail: receipts_dir(repo).display().to_string(),
    });

    // Fingerprint integrity sample
    if let Some(idx) = &index {
        let bad = idx
            .documents
            .iter()
            .filter(|d| d.fingerprint.is_empty() || d.path.is_empty())
            .count();
        checks.push(DoctorCheck {
            name: "fingerprint_integrity".into(),
            status: if bad == 0 {
                "pass".into()
            } else {
                "fail".into()
            },
            detail: format!("{bad} incomplete records"),
        });
    }

    let status = if checks.iter().any(|c| c.status == "fail") {
        "unhealthy"
    } else if checks.iter().any(|c| c.status == "warn") {
        "healthy_with_warnings"
    } else {
        "healthy"
    };

    Ok(DoctorReport {
        schema: "lumen.forge.bridge.doctor.v1".into(),
        generated_at: Utc::now(),
        status: status.into(),
        checks,
    })
}
