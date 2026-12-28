//! Monotonic permutation corpus ratchet loaded from `formal/permutation-corpus-ratchet.json`.

use serde::{Deserialize, Serialize};

use crate::axes::{BPS_SCALE, MechanicAxis, OracleEngine, PoliticsSubmode};
use crate::error::PermutationMatrixError;

/// Committed monotonic permutation corpus ratchet JSON embedded at compile time (`wasm32`-clean).
pub const COMMITTED_PERMUTATION_RATCHET_JSON: &str =
    include_str!("../../../formal/permutation-corpus-ratchet.json");

/// Monotonic coverage and oracle parity ratchet enforced fail-closed against permutation runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationCorpusRatchet {
    /// Schema version (`>= 1`).
    pub schema_version: u32,
    /// Minimum distinct mechanics axes covered (`12`).
    pub axes_covered: usize,
    /// Minimum unordered `t=2` interaction pairs covered (`66`).
    pub unordered_t2_pairs_covered: usize,
    /// Minimum ordered `t=2` interaction pairs covered (`132`).
    pub ordered_t2_pairs_covered: usize,
    /// Minimum curated targeted `t=3` wild-card triples covered (`24`).
    pub targeted_t3_triples_covered: usize,
    /// Minimum 4-player political submodes covered (`4`).
    pub politics_submodes_covered: usize,
    /// Minimum external oracle engines verified (`3`: XMage, Forge, MTGO).
    pub oracle_engines_verified: usize,
    /// Minimum `t=2` coverage ratio in basis points (`10_000` = `100.00%`).
    pub min_t2_coverage_bps: u32,
    /// Minimum targeted `t=3` coverage ratio in basis points (`10_000` = `100.00%`).
    pub min_t3_coverage_bps: u32,
    /// Minimum oracle parity ratio in basis points (`10_000` = `100.00%`).
    pub min_oracle_parity_bps: u32,
    /// Maximum allowed unverified oracle mismatches (`0` expected).
    pub max_unverified_mismatches: usize,
}

/// Measured metrics snapshot evaluated against [`PermutationCorpusRatchet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationRatchetMetrics {
    /// Distinct mechanics axes covered.
    pub axes_covered: usize,
    /// Distinct unordered `t=2` pairs covered.
    pub unordered_t2_pairs_covered: usize,
    /// Distinct ordered `t=2` pairs covered.
    pub ordered_t2_pairs_covered: usize,
    /// Distinct curated targeted `t=3` triples covered.
    pub targeted_t3_triples_covered: usize,
    /// Distinct political submodes covered.
    pub politics_submodes_covered: usize,
    /// Distinct primary oracle engines verified.
    pub oracle_engines_verified: usize,
    /// `t=2` coverage ratio in basis points (`0..=10_000`).
    pub t2_coverage_bps: u32,
    /// Targeted `t=3` coverage ratio in basis points (`0..=10_000`).
    pub t3_coverage_bps: u32,
    /// Oracle parity ratio in basis points (`0..=10_000`).
    pub oracle_parity_bps: u32,
    /// Count of unverified oracle mismatches.
    pub unverified_mismatches: usize,
}

/// Outcome of checking [`PermutationRatchetMetrics`] against [`PermutationCorpusRatchet`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationRatchetCheckResult {
    /// `true` iff every monotonic ratchet invariant passed with zero regressions.
    pub passed: bool,
    /// Ordered human-readable violations explaining any regression.
    pub violations: Vec<String>,
}

/// Parses and validates a [`PermutationCorpusRatchet`] JSON string.
pub fn parse_permutation_ratchet_json(
    raw: &str,
) -> Result<PermutationCorpusRatchet, PermutationMatrixError> {
    let ratchet: PermutationCorpusRatchet = serde_json::from_str(raw)?;
    validate_ratchet(&ratchet)?;
    Ok(ratchet)
}

/// Loads and validates the committed ratchet from `formal/permutation-corpus-ratchet.json`.
pub fn load_committed_permutation_ratchet()
-> Result<PermutationCorpusRatchet, PermutationMatrixError> {
    parse_permutation_ratchet_json(COMMITTED_PERMUTATION_RATCHET_JSON)
}

/// Evaluates measured permutation metrics against the monotonic ratchet without panicking.
#[must_use]
pub fn evaluate_permutation_ratchet(
    ratchet: &PermutationCorpusRatchet,
    metrics: &PermutationRatchetMetrics,
) -> PermutationRatchetCheckResult {
    let mut violations = Vec::new();

    if metrics.axes_covered < ratchet.axes_covered {
        violations.push(format!(
            "axes_covered {} regressed below ratchet {}",
            metrics.axes_covered, ratchet.axes_covered
        ));
    }
    if metrics.unordered_t2_pairs_covered < ratchet.unordered_t2_pairs_covered {
        violations.push(format!(
            "unordered_t2_pairs_covered {} regressed below ratchet {}",
            metrics.unordered_t2_pairs_covered, ratchet.unordered_t2_pairs_covered
        ));
    }
    if metrics.ordered_t2_pairs_covered < ratchet.ordered_t2_pairs_covered {
        violations.push(format!(
            "ordered_t2_pairs_covered {} regressed below ratchet {}",
            metrics.ordered_t2_pairs_covered, ratchet.ordered_t2_pairs_covered
        ));
    }
    if metrics.targeted_t3_triples_covered < ratchet.targeted_t3_triples_covered {
        violations.push(format!(
            "targeted_t3_triples_covered {} regressed below ratchet {}",
            metrics.targeted_t3_triples_covered, ratchet.targeted_t3_triples_covered
        ));
    }
    if metrics.politics_submodes_covered < ratchet.politics_submodes_covered {
        violations.push(format!(
            "politics_submodes_covered {} regressed below ratchet {}",
            metrics.politics_submodes_covered, ratchet.politics_submodes_covered
        ));
    }
    if metrics.oracle_engines_verified < ratchet.oracle_engines_verified {
        violations.push(format!(
            "oracle_engines_verified {} regressed below ratchet {}",
            metrics.oracle_engines_verified, ratchet.oracle_engines_verified
        ));
    }
    if metrics.t2_coverage_bps < ratchet.min_t2_coverage_bps {
        violations.push(format!(
            "t2_coverage_bps {} regressed below ratchet {}",
            metrics.t2_coverage_bps, ratchet.min_t2_coverage_bps
        ));
    }
    if metrics.t3_coverage_bps < ratchet.min_t3_coverage_bps {
        violations.push(format!(
            "t3_coverage_bps {} regressed below ratchet {}",
            metrics.t3_coverage_bps, ratchet.min_t3_coverage_bps
        ));
    }
    if metrics.oracle_parity_bps < ratchet.min_oracle_parity_bps {
        violations.push(format!(
            "oracle_parity_bps {} regressed below ratchet {}",
            metrics.oracle_parity_bps, ratchet.min_oracle_parity_bps
        ));
    }
    if metrics.unverified_mismatches > ratchet.max_unverified_mismatches {
        violations.push(format!(
            "unverified_mismatches {} exceeded cap {}",
            metrics.unverified_mismatches, ratchet.max_unverified_mismatches
        ));
    }

    PermutationRatchetCheckResult {
        passed: violations.is_empty(),
        violations,
    }
}

/// Fail-closed ratchet check turning any violation into [`PermutationMatrixError::RatchetRegression`].
pub fn enforce_permutation_ratchet(
    ratchet: &PermutationCorpusRatchet,
    metrics: &PermutationRatchetMetrics,
) -> Result<PermutationRatchetCheckResult, PermutationMatrixError> {
    let result = evaluate_permutation_ratchet(ratchet, metrics);
    if result.passed {
        Ok(result)
    } else {
        Err(PermutationMatrixError::RatchetRegression {
            violations: result.violations,
        })
    }
}

fn validate_ratchet(ratchet: &PermutationCorpusRatchet) -> Result<(), PermutationMatrixError> {
    if ratchet.schema_version == 0 {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: "schema_version must be >= 1".to_owned(),
        });
    }
    if ratchet.axes_covered != MechanicAxis::COUNT {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: format!(
                "axes_covered must equal {}, got {}",
                MechanicAxis::COUNT,
                ratchet.axes_covered
            ),
        });
    }
    if ratchet.unordered_t2_pairs_covered == 0 || ratchet.ordered_t2_pairs_covered == 0 {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: "t=2 pair counts must be >= 1".to_owned(),
        });
    }
    if ratchet.ordered_t2_pairs_covered < ratchet.unordered_t2_pairs_covered
        || ratchet.ordered_t2_pairs_covered > ratchet.unordered_t2_pairs_covered.saturating_mul(2)
    {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: format!(
                "ordered_t2_pairs_covered {} inconsistent with unordered_t2_pairs_covered {}",
                ratchet.ordered_t2_pairs_covered, ratchet.unordered_t2_pairs_covered
            ),
        });
    }
    if ratchet.targeted_t3_triples_covered == 0 {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: "targeted_t3_triples_covered must be >= 1".to_owned(),
        });
    }
    if ratchet.politics_submodes_covered != PoliticsSubmode::COUNT {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: format!(
                "politics_submodes_covered must equal {}, got {}",
                PoliticsSubmode::COUNT,
                ratchet.politics_submodes_covered
            ),
        });
    }
    if ratchet.oracle_engines_verified != OracleEngine::PRIMARY_PARITY.len() {
        return Err(PermutationMatrixError::InvalidRatchet {
            reason: format!(
                "oracle_engines_verified must equal {}, got {}",
                OracleEngine::PRIMARY_PARITY.len(),
                ratchet.oracle_engines_verified
            ),
        });
    }
    for (name, bps) in [
        ("min_t2_coverage_bps", ratchet.min_t2_coverage_bps),
        ("min_t3_coverage_bps", ratchet.min_t3_coverage_bps),
        ("min_oracle_parity_bps", ratchet.min_oracle_parity_bps),
    ] {
        if bps > BPS_SCALE {
            return Err(PermutationMatrixError::InvalidRatchet {
                reason: format!("{name} {bps} exceeds {BPS_SCALE}"),
            });
        }
    }
    Ok(())
}
