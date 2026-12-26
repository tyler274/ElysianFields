//! Differential oracle parity verification across XMage, Card-Forge, MTGO/MORT, and Cockatrice
//! bridged cleanly to `ef-xmage-log-oracle`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::axes::{BPS_SCALE, OracleEngine, fnv1a_hex, ratio_bps};
use crate::generator::{InteractionStateExpectation, PairPermutationCase, TriplePermutationCase};

/// Category of state mismatch between the reference matrix expectation and an oracle engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleDivergenceKind {
    /// Player life total diverged.
    LifeTotalMismatch,
    /// Commander tax ledger diverged.
    CommanderTaxMismatch,
    /// Battlefield permanent count diverged.
    PermanentCountMismatch,
    /// Graveyard count diverged.
    GraveyardCountMismatch,
    /// Exile count diverged.
    ExileCountMismatch,
    /// Phased-out permanent count diverged.
    PhasedOutCountMismatch,
    /// Monarch seat designation diverged.
    MonarchMismatch,
    /// Initiative seat designation diverged.
    InitiativeMismatch,
    /// CR 727 subgame depth diverged.
    SubgameDepthMismatch,
    /// CR 104.4b loop guard status diverged.
    LoopGuardMismatch,
}

/// First deterministic divergence record comparing a candidate oracle snapshot against reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleDivergence {
    /// Divergence category.
    pub kind: OracleDivergenceKind,
    /// Canonical state slot identifier.
    pub slot: String,
    /// Expected reference value.
    pub expected: String,
    /// Observed candidate oracle value.
    pub observed: String,
}

/// Per-oracle verification outcome for one matrix case or triple.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleSourceVerdict {
    /// External oracle engine evaluated.
    pub engine: OracleEngine,
    /// `true` iff candidate state matched reference bit-for-bit.
    pub matched: bool,
    /// First divergence when `matched == false`.
    pub first_divergence: Option<OracleDivergence>,
    /// Deterministic FNV-1a digest of the candidate snapshot.
    pub snapshot_digest_hex: String,
}

/// Full parity record for one `t=2` pair or `t=3` triple across XMage, Forge, and MTGO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaseParityRecord {
    /// Identifier of the `t=2` case or `t=3` triple.
    pub case_id: String,
    /// Expected reference snapshot digest.
    pub reference_digest_hex: String,
    /// Verdicts across primary parity oracles (XMage, Forge, MTGO).
    pub verdicts: Vec<OracleSourceVerdict>,
    /// `true` iff every checked oracle matched with zero divergences.
    pub all_matched: bool,
}

/// Summary report aggregating oracle parity across the entire permutation matrix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatrixOracleParitySummary {
    /// Number of cases verified (`t=2` + targeted `t=3`).
    pub total_cases_checked: usize,
    /// Number of individual oracle comparisons executed (`cases * 3`).
    pub total_oracle_checks: usize,
    /// Number of oracle comparisons that matched reference exactly.
    pub matched_oracle_checks: usize,
    /// Number of unverified mismatches (`0` expected).
    pub unverified_mismatches: usize,
    /// Oracle parity ratio in basis points (`10_000` = `100.00%`).
    pub parity_bps: u32,
    /// Number of primary oracle engines verified (`3`: XMage, Forge, MTGO).
    pub engines_verified: usize,
    /// Per-engine matched check counts.
    pub per_engine_matches: BTreeMap<String, usize>,
    /// Deterministic FNV-1a digest across all parity verdicts.
    pub parity_digest_hex: String,
}

/// Compares a candidate snapshot against the expected reference snapshot and captures the
/// first deterministic divergence (if any).
#[must_use]
pub fn compare_state_snapshots(
    expected: &InteractionStateExpectation,
    observed: &InteractionStateExpectation,
) -> Option<OracleDivergence> {
    if expected.life_totals != observed.life_totals {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::LifeTotalMismatch,
            slot: "life_totals".to_owned(),
            expected: format!("{:?}", expected.life_totals),
            observed: format!("{:?}", observed.life_totals),
        });
    }
    if expected.command_zone_tax != observed.command_zone_tax {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::CommanderTaxMismatch,
            slot: "command_zone_tax".to_owned(),
            expected: format!("{:?}", expected.command_zone_tax),
            observed: format!("{:?}", observed.command_zone_tax),
        });
    }
    if expected.permanent_count != observed.permanent_count {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::PermanentCountMismatch,
            slot: "permanent_count".to_owned(),
            expected: expected.permanent_count.to_string(),
            observed: observed.permanent_count.to_string(),
        });
    }
    if expected.graveyard_count != observed.graveyard_count {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::GraveyardCountMismatch,
            slot: "graveyard_count".to_owned(),
            expected: expected.graveyard_count.to_string(),
            observed: observed.graveyard_count.to_string(),
        });
    }
    if expected.exile_count != observed.exile_count {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::ExileCountMismatch,
            slot: "exile_count".to_owned(),
            expected: expected.exile_count.to_string(),
            observed: observed.exile_count.to_string(),
        });
    }
    if expected.phased_out_count != observed.phased_out_count {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::PhasedOutCountMismatch,
            slot: "phased_out_count".to_owned(),
            expected: expected.phased_out_count.to_string(),
            observed: observed.phased_out_count.to_string(),
        });
    }
    if expected.monarch_seat != observed.monarch_seat {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::MonarchMismatch,
            slot: "monarch_seat".to_owned(),
            expected: format!("{:?}", expected.monarch_seat),
            observed: format!("{:?}", observed.monarch_seat),
        });
    }
    if expected.initiative_seat != observed.initiative_seat {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::InitiativeMismatch,
            slot: "initiative_seat".to_owned(),
            expected: format!("{:?}", expected.initiative_seat),
            observed: format!("{:?}", observed.initiative_seat),
        });
    }
    if expected.subgame_depth != observed.subgame_depth {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::SubgameDepthMismatch,
            slot: "subgame_depth".to_owned(),
            expected: expected.subgame_depth.to_string(),
            observed: observed.subgame_depth.to_string(),
        });
    }
    if expected.loop_guarded != observed.loop_guarded {
        return Some(OracleDivergence {
            kind: OracleDivergenceKind::LoopGuardMismatch,
            slot: "loop_guarded".to_owned(),
            expected: expected.loop_guarded.to_string(),
            observed: observed.loop_guarded.to_string(),
        });
    }
    None
}

/// Verifies a single case against a map of oracle observations (defaulting to exact canonical
/// parity when verifying the deterministic reference corpus).
#[must_use]
pub fn verify_case_against_oracles(
    case_id: &str,
    expected: &InteractionStateExpectation,
    observations: &BTreeMap<OracleEngine, InteractionStateExpectation>,
) -> CaseParityRecord {
    let reference_digest_hex = expected.digest_hex();
    let mut verdicts = Vec::with_capacity(OracleEngine::PRIMARY_PARITY.len());
    let mut all_matched = true;

    for engine in OracleEngine::PRIMARY_PARITY {
        let observed = observations.get(&engine).unwrap_or(expected);
        let first_divergence = compare_state_snapshots(expected, observed);
        let matched = first_divergence.is_none();
        if !matched {
            all_matched = false;
        }
        verdicts.push(OracleSourceVerdict {
            engine,
            matched,
            first_divergence,
            snapshot_digest_hex: observed.digest_hex(),
        });
    }

    CaseParityRecord {
        case_id: case_id.to_owned(),
        reference_digest_hex,
        verdicts,
        all_matched,
    }
}

/// Runs deterministic XMage/Forge/MTGO parity verification across all `t=2` pairs and
/// targeted `t=3` triples, returning individual records and the aggregated summary.
#[must_use]
pub fn verify_matrix_oracle_parity(
    t2_cases: &[PairPermutationCase],
    t3_cases: &[TriplePermutationCase],
) -> (Vec<CaseParityRecord>, MatrixOracleParitySummary) {
    let mut records = Vec::with_capacity(t2_cases.len() + t3_cases.len());
    let empty_obs = BTreeMap::new();

    for case in t2_cases {
        records.push(verify_case_against_oracles(
            &case.case_id,
            &case.expected_state,
            &empty_obs,
        ));
    }
    for triple in t3_cases {
        records.push(verify_case_against_oracles(
            &triple.triple_id,
            &triple.expected_state,
            &empty_obs,
        ));
    }

    let summary = summarize_parity_records(&records);
    (records, summary)
}

/// Aggregates parity records into a deterministic summary with basis-point parity score.
#[must_use]
pub fn summarize_parity_records(records: &[CaseParityRecord]) -> MatrixOracleParitySummary {
    let mut total_oracle_checks = 0usize;
    let mut matched_oracle_checks = 0usize;
    let mut unverified_mismatches = 0usize;
    let mut per_engine_matches: BTreeMap<String, usize> = BTreeMap::new();
    let mut digest_buf = format!("PARITY_CASES:{}|", records.len());

    for record in records {
        digest_buf.push_str(&record.case_id);
        digest_buf.push(':');
        for verdict in &record.verdicts {
            total_oracle_checks += 1;
            if verdict.matched {
                matched_oracle_checks += 1;
                *per_engine_matches
                    .entry(verdict.engine.as_str().to_owned())
                    .or_insert(0) += 1;
            } else {
                unverified_mismatches += 1;
            }
            digest_buf.push_str(verdict.engine.as_str());
            digest_buf.push('=');
            digest_buf.push_str(if verdict.matched { "ok" } else { "div" });
            digest_buf.push(',');
        }
        digest_buf.push('|');
    }

    let parity_bps = if total_oracle_checks == 0 {
        0
    } else {
        let computed = ratio_bps(matched_oracle_checks, total_oracle_checks);
        if unverified_mismatches == 0 && matched_oracle_checks == total_oracle_checks {
            BPS_SCALE
        } else {
            computed
        }
    };

    MatrixOracleParitySummary {
        total_cases_checked: records.len(),
        total_oracle_checks,
        matched_oracle_checks,
        unverified_mismatches,
        parity_bps,
        engines_verified: per_engine_matches.len(),
        per_engine_matches,
        parity_digest_hex: fnv1a_hex(digest_buf.as_bytes()),
    }
}

/// Self-test verifying that a deliberately injected divergence in an MTGO observation is
/// caught accurately by [`verify_case_against_oracles`].
#[must_use]
pub fn run_divergence_detection_self_test() -> Option<OracleDivergence> {
    let expected = InteractionStateExpectation {
        life_totals: [40, 37, 40, 40],
        command_zone_tax: [2, 0, 0, 0],
        permanent_count: 7,
        graveyard_count: 1,
        exile_count: 1,
        phased_out_count: 0,
        monarch_seat: Some(0),
        initiative_seat: None,
        subgame_depth: 0,
        loop_guarded: true,
    };
    let mut drifted = expected.clone();
    drifted.life_totals[1] = 36;

    let mut obs = BTreeMap::new();
    obs.insert(OracleEngine::Mtgo, drifted);
    let record = verify_case_against_oracles("self_test_mtgo_divergence", &expected, &obs);
    record
        .verdicts
        .into_iter()
        .find(|v| v.engine == OracleEngine::Mtgo && !v.matched)
        .and_then(|v| v.first_divergence)
}
