//! Differential oracle comparator emitting exact first-divergence diagnostics.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::ir::{OracleTrace, TraceAssertion, TraceSnapshot, TraceZone};

/// Category of mismatch detected between reference and candidate game state snapshots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DivergenceKind {
    /// Player life total mismatch.
    LifeTotal,
    /// Player zone card count mismatch.
    ZoneCount,
    /// Player permanent count mismatch for a named card.
    PermanentCount,
    /// Counter total mismatch on a named permanent.
    CounterCount,
    /// Creature power/toughness mismatch.
    PowerToughness,
    /// Winner mismatch.
    Winner,
    /// Player elimination status mismatch.
    Elimination,
}

/// Structured divergence record describing a single mismatch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateDivergence {
    /// Category of state mismatch.
    pub kind: DivergenceKind,
    /// Canonical key describing the mismatched slot (player, zone, or card).
    pub key: String,
    /// Reference (expected) value string.
    pub expected: String,
    /// Candidate (observed) value string.
    pub actual: String,
    /// Concise human-readable diagnostic.
    pub detail: String,
}

/// Result of comparing two [`TraceSnapshot`]s or two [`OracleTrace`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleDiffReport {
    /// Reference trace identifier.
    pub reference_id: String,
    /// Candidate trace identifier.
    pub candidate_id: String,
    /// `true` when zero divergences were detected.
    pub parity_passed: bool,
    /// First divergence in deterministic canonical order, if any.
    pub first_divergence: Option<StateDivergence>,
    /// Complete ordered list of divergences.
    pub divergences: Vec<StateDivergence>,
    /// Number of state slots checked.
    pub fields_checked: usize,
}

/// Compares two [`OracleTrace`]s by projecting each into a [`TraceSnapshot`].
#[must_use]
pub fn compare_traces(reference: &OracleTrace, candidate: &OracleTrace) -> OracleDiffReport {
    let ref_snap = reference.simulate_snapshot();
    let cand_snap = candidate.simulate_snapshot();
    compare_snapshots(&reference.id, &ref_snap, &candidate.id, &cand_snap)
}

/// Compares two materialized [`TraceSnapshot`]s in deterministic canonical order.
///
/// Order: `life` -> `zone_counts` -> `permanent_counts` -> `counters` -> `power_toughness`
/// -> `eliminated` -> `winner`.
#[must_use]
pub fn compare_snapshots(
    reference_id: &str,
    reference: &TraceSnapshot,
    candidate_id: &str,
    candidate: &TraceSnapshot,
) -> OracleDiffReport {
    let mut divergences = Vec::new();
    let mut fields_checked = 0usize;

    // 1. Life totals
    let players: BTreeSet<&String> = reference.life.keys().chain(candidate.life.keys()).collect();
    for player in players {
        fields_checked = fields_checked.saturating_add(1);
        let exp = reference.life.get(player).copied();
        let act = candidate.life.get(player).copied();
        if exp != act {
            divergences.push(StateDivergence {
                kind: DivergenceKind::LifeTotal,
                key: format!("life:{player}"),
                expected: format!("{exp:?}"),
                actual: format!("{act:?}"),
                detail: format!("life mismatch for `{player}`: expected {exp:?}, observed {act:?}"),
            });
        }
    }

    // 2. Zone counts
    let zones: BTreeSet<&(String, TraceZone)> = reference
        .zone_counts
        .keys()
        .chain(candidate.zone_counts.keys())
        .collect();
    for key in zones {
        fields_checked = fields_checked.saturating_add(1);
        let exp = reference.zone_counts.get(key).copied().unwrap_or(0);
        let act = candidate.zone_counts.get(key).copied().unwrap_or(0);
        if exp != act {
            divergences.push(StateDivergence {
                kind: DivergenceKind::ZoneCount,
                key: format!("zone:{}:{:?}", key.0, key.1),
                expected: exp.to_string(),
                actual: act.to_string(),
                detail: format!(
                    "zone count mismatch for `{}` in {:?}: expected {exp}, observed {act}",
                    key.0, key.1
                ),
            });
        }
    }

    // 3. Permanent counts
    let perms: BTreeSet<&(String, String)> = reference
        .permanent_counts
        .keys()
        .chain(candidate.permanent_counts.keys())
        .collect();
    for key in perms {
        fields_checked = fields_checked.saturating_add(1);
        let exp = reference.permanent_counts.get(key).copied().unwrap_or(0);
        let act = candidate.permanent_counts.get(key).copied().unwrap_or(0);
        if exp != act {
            divergences.push(StateDivergence {
                kind: DivergenceKind::PermanentCount,
                key: format!("permanent:{}:{}", key.0, key.1),
                expected: exp.to_string(),
                actual: act.to_string(),
                detail: format!(
                    "permanent count mismatch for `{}` controlling `{}`: expected {exp}, observed {act}",
                    key.0, key.1
                ),
            });
        }
    }

    // 4. Counters
    let counter_keys: BTreeSet<&(String, String, String)> = reference
        .counters
        .keys()
        .chain(candidate.counters.keys())
        .collect();
    for key in counter_keys {
        fields_checked = fields_checked.saturating_add(1);
        let exp = reference.counters.get(key).copied().unwrap_or(0);
        let act = candidate.counters.get(key).copied().unwrap_or(0);
        if exp != act {
            divergences.push(StateDivergence {
                kind: DivergenceKind::CounterCount,
                key: format!("counter:{}:{}:{}", key.0, key.1, key.2),
                expected: exp.to_string(),
                actual: act.to_string(),
                detail: format!(
                    "counter mismatch for `{}` on `{}` ({}): expected {exp}, observed {act}",
                    key.0, key.1, key.2
                ),
            });
        }
    }

    // 5. Power/toughness
    let pt_keys: BTreeSet<&(String, String)> = reference
        .power_toughness
        .keys()
        .chain(candidate.power_toughness.keys())
        .collect();
    for key in pt_keys {
        fields_checked = fields_checked.saturating_add(1);
        let exp = reference.power_toughness.get(key).copied();
        let act = candidate.power_toughness.get(key).copied();
        if exp != act {
            divergences.push(StateDivergence {
                kind: DivergenceKind::PowerToughness,
                key: format!("pt:{}:{}", key.0, key.1),
                expected: format!("{exp:?}"),
                actual: format!("{act:?}"),
                detail: format!(
                    "P/T mismatch for `{}` controlling `{}`: expected {exp:?}, observed {act:?}",
                    key.0, key.1
                ),
            });
        }
    }

    // 6. Eliminations
    fields_checked = fields_checked.saturating_add(1);
    if reference.eliminated != candidate.eliminated {
        divergences.push(StateDivergence {
            kind: DivergenceKind::Elimination,
            key: "eliminated".to_owned(),
            expected: format!("{:?}", reference.eliminated),
            actual: format!("{:?}", candidate.eliminated),
            detail: format!(
                "eliminated players mismatch: expected {:?}, observed {:?}",
                reference.eliminated, candidate.eliminated
            ),
        });
    }

    // 7. Winner
    fields_checked = fields_checked.saturating_add(1);
    if reference.winner != candidate.winner {
        divergences.push(StateDivergence {
            kind: DivergenceKind::Winner,
            key: "winner".to_owned(),
            expected: format!("{:?}", reference.winner),
            actual: format!("{:?}", candidate.winner),
            detail: format!(
                "winner mismatch: expected {:?}, observed {:?}",
                reference.winner, candidate.winner
            ),
        });
    }

    let first_divergence = divergences.first().cloned();
    let parity_passed = divergences.is_empty();

    OracleDiffReport {
        reference_id: reference_id.to_owned(),
        candidate_id: candidate_id.to_owned(),
        parity_passed,
        first_divergence,
        divergences,
        fields_checked,
    }
}

/// Evaluates all [`TraceAssertion`] entries attached to `trace` against `snapshot`.
#[must_use]
pub fn verify_trace_assertions(
    trace: &OracleTrace,
    snapshot: &TraceSnapshot,
) -> Vec<StateDivergence> {
    let mut failures = Vec::new();
    for assertion in &trace.assertions {
        match assertion {
            TraceAssertion::Life { player, expected } => {
                let actual = snapshot.life.get(player).copied();
                if actual != Some(*expected) {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::LifeTotal,
                        key: format!("life:{player}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                        detail: format!(
                            "assertion failed: life of `{player}` expected {expected}, got {actual:?}"
                        ),
                    });
                }
            }
            TraceAssertion::PermanentCount {
                player,
                card_name,
                expected,
            } => {
                let actual = snapshot
                    .permanent_counts
                    .get(&(player.clone(), card_name.clone()))
                    .copied()
                    .unwrap_or(0);
                if actual != *expected {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::PermanentCount,
                        key: format!("permanent:{player}:{card_name}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                        detail: format!(
                            "assertion failed: `{player}` permanent `{card_name}` expected {expected}, got {actual}"
                        ),
                    });
                }
            }
            TraceAssertion::GraveyardCount { player, expected } => {
                let actual = snapshot
                    .zone_counts
                    .get(&(player.clone(), TraceZone::Graveyard))
                    .copied()
                    .unwrap_or(0);
                if actual != *expected {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::ZoneCount,
                        key: format!("zone:{player}:Graveyard"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                        detail: format!(
                            "assertion failed: `{player}` graveyard count expected {expected}, got {actual}"
                        ),
                    });
                }
            }
            TraceAssertion::HandCount { player, expected } => {
                let actual = snapshot
                    .zone_counts
                    .get(&(player.clone(), TraceZone::Hand))
                    .copied()
                    .unwrap_or(0);
                if actual != *expected {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::ZoneCount,
                        key: format!("zone:{player}:Hand"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                        detail: format!(
                            "assertion failed: `{player}` hand count expected {expected}, got {actual}"
                        ),
                    });
                }
            }
            TraceAssertion::ZoneCardCount {
                player,
                zone,
                card_name,
                expected,
            } => {
                let actual = if let Some(name) = card_name
                    && *zone == TraceZone::Battlefield
                {
                    snapshot
                        .permanent_counts
                        .get(&(player.clone(), name.clone()))
                        .copied()
                        .unwrap_or(0)
                } else {
                    snapshot
                        .zone_counts
                        .get(&(player.clone(), *zone))
                        .copied()
                        .unwrap_or(0)
                };
                if actual != *expected {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::ZoneCount,
                        key: format!("zone:{player}:{zone:?}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                        detail: format!(
                            "assertion failed: `{player}` zone {zone:?} count expected {expected}, got {actual}"
                        ),
                    });
                }
            }
            TraceAssertion::PowerToughness {
                player,
                card_name,
                power,
                toughness,
            } => {
                let actual = snapshot
                    .power_toughness
                    .get(&(player.clone(), card_name.clone()))
                    .copied();
                if actual != Some((*power, *toughness)) {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::PowerToughness,
                        key: format!("pt:{player}:{card_name}"),
                        expected: format!("{power}/{toughness}"),
                        actual: format!("{actual:?}"),
                        detail: format!(
                            "assertion failed: `{player}` creature `{card_name}` expected {power}/{toughness}, got {actual:?}"
                        ),
                    });
                }
            }
            TraceAssertion::CounterCount {
                player,
                card_name,
                counter_kind,
                expected,
            } => {
                let actual = snapshot
                    .counters
                    .get(&(player.clone(), card_name.clone(), counter_kind.clone()))
                    .copied()
                    .unwrap_or(0);
                if actual != *expected {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::CounterCount,
                        key: format!("counter:{player}:{card_name}:{counter_kind}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                        detail: format!(
                            "assertion failed: `{player}` `{card_name}` counter `{counter_kind}` expected {expected}, got {actual}"
                        ),
                    });
                }
            }
            TraceAssertion::Winner { player } => {
                if snapshot.winner.as_deref() != Some(player.as_str()) {
                    failures.push(StateDivergence {
                        kind: DivergenceKind::Winner,
                        key: "winner".to_owned(),
                        expected: player.clone(),
                        actual: format!("{:?}", snapshot.winner),
                        detail: format!(
                            "assertion failed: winner expected `{player}`, got {:?}",
                            snapshot.winner
                        ),
                    });
                }
            }
        }
    }
    failures
}
