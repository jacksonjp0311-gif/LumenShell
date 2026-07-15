//! Codon helpers — vocabulary validation and sequencing limits.

use super::model::{AuthorityBoundary, Codon, MAX_OPERATIONS};

pub fn allowed_by_authority(codon: &Codon, auth: &AuthorityBoundary) -> Result<(), String> {
    if auth.allow_cortex_write {
        // should never happen — frozen default forbids cortex write
        return Err("RNA authority forbids cortex mutation channel".into());
    }
    match codon.class() {
        "observe" => {
            if auth.allow_observe {
                Ok(())
            } else {
                Err("observe class denied by authority boundary".into())
            }
        }
        "verify" => {
            if auth.allow_verify {
                Ok(())
            } else {
                Err("verify class denied by authority boundary".into())
            }
        }
        "mutate" => {
            if auth.allow_mutate {
                Ok(())
            } else {
                Err("mutate class denied — use Forge write/patch path".into())
            }
        }
        _ => Err(format!("unknown codon class: {}", codon.class())),
    }
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn clamp_sequence(ops: &mut Vec<Codon>, max: usize) {
    let max = max.min(MAX_OPERATIONS).max(1);
    ops.truncate(max);
}

/// Convert a bridge-backed mission sketch into codon sequence (deterministic).
#[cfg_attr(not(test), allow(dead_code))]
pub fn from_mission_paths(paths: &[String], mission: &str) -> Vec<Codon> {
    let mut ops = vec![
        Codon::Observe {
            target: "workspace".into(),
        },
        Codon::Plan {
            summary: mission.chars().take(120).collect(),
        },
    ];
    for path in paths.iter().take(4) {
        ops.push(Codon::Read { path: path.clone() });
        ops.push(Codon::Extract { path: path.clone() });
    }
    ops.push(Codon::Check);
    ops.push(Codon::Report {
        summary: "mission evidence".into(),
    });
    ops.push(Codon::Stop {
        reason: "sequence complete".into(),
    });
    clamp_sequence(&mut ops, MAX_OPERATIONS);
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mutate_denied_by_default_authority() {
        let auth = AuthorityBoundary::default();
        let patch = Codon::Patch {
            path: "src/x.rs".into(),
            note: "edit".into(),
        };
        assert!(allowed_by_authority(&patch, &auth).is_err());
        assert!(allowed_by_authority(&Codon::Check, &auth).is_ok());
        assert!(allowed_by_authority(
            &Codon::Read {
                path: "src/lib.rs".into()
            },
            &auth
        )
        .is_ok());
    }

    #[test]
    fn sequence_bounded() {
        let paths: Vec<String> = (0..20).map(|i| format!("src/f{i}.rs")).collect();
        let ops = from_mission_paths(&paths, "big mission");
        assert!(ops.len() <= MAX_OPERATIONS);
    }
}
