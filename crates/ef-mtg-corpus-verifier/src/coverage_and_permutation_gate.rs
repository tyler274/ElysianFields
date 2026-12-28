//! Deterministic rule-family coverage accounting, fail-closed missing-coverage
//! gating, and 4-seat permutation bijection/hash-parity verification.
//!
//! Pure-Rust, pure-integer (zero floating-point math), `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, deterministic, and strictly pure ASCII.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::coverage::fnv1a_64;
use crate::cr_corner_cases::{CrCornerCaseError, CrCornerCaseReport, run_cr_corner_case_corpus};

/// Basis-point ceiling representing `100.00%` coverage.
pub const FULL_COVERAGE_BPS: u16 = 10_000;

/// Exact bitmask covering all four seats `{0, 1, 2, 3}`.
pub const FOUR_SEAT_MASK: u8 = 0b1111;

/// Corner-case MTG Comprehensive Rules families tracked by the coverage gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleFamily {
    /// CR 613 continuous-effect layer interactions.
    Cr613Layers,
    /// CR 603.3b APNAP trigger stack ordering.
    Cr603Apnap,
    /// CR 616.1 replacement-effect self-ordering permutations.
    Cr616Replacements,
    /// CR 903 Commander tax, zone change, and pairing rules.
    Cr903Commander,
    /// CR 702 combat keyword math and Ward interactions.
    Cr702Combat,
}

impl RuleFamily {
    /// Canonical list of all five tracked rule families.
    pub const ALL: [RuleFamily; 5] = [
        Self::Cr613Layers,
        Self::Cr603Apnap,
        Self::Cr616Replacements,
        Self::Cr903Commander,
        Self::Cr702Combat,
    ];

    /// Pure-ASCII slug for deterministic digest serialization.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Cr613Layers => "cr613_layers",
            Self::Cr603Apnap => "cr603_apnap",
            Self::Cr616Replacements => "cr616_replacements",
            Self::Cr903Commander => "cr903_commander",
            Self::Cr702Combat => "cr702_combat",
        }
    }
}

/// Deterministic tally across tracked rule families.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleFamilyCoverageReport {
    pub counts_by_family: BTreeMap<RuleFamily, u32>,
    pub covered_families: BTreeSet<RuleFamily>,
    pub covered_family_count: u32,
    pub total_family_count: u32,
    pub total_scenarios: u32,
    pub coverage_bps: u16,
    pub unresolved_violations: u32,
}

/// Fail-closed policy governing corpus coverage acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageGatePolicy {
    /// Minimum required coverage ratio in basis points (`0..=10_000`).
    pub min_coverage_bps: u16,
    /// Minimum scenarios required per covered family (`>= 1` to prove non-empty coverage).
    pub min_scenarios_per_family: u32,
}

impl Default for CoverageGatePolicy {
    fn default() -> Self {
        Self {
            min_coverage_bps: FULL_COVERAGE_BPS,
            min_scenarios_per_family: 1,
        }
    }
}

/// Fail-closed errors emitted by the coverage and permutation gate.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CoverageGateError {
    /// Underlying corner-case corpus runner reported an error.
    #[error("corner-case corpus error: {0}")]
    CornerCase(String),
    /// Unresolved verification violations remain (`count > 0`).
    #[error("coverage gate failed: {count} unresolved violation(s)")]
    UnresolvedViolations { count: u32 },
    /// One or more required rule families lacked minimum scenario coverage.
    #[error("coverage gate failed: missing or under-covered rule family '{family}'")]
    MissingRuleFamily { family: &'static str },
    /// Overall family coverage BPS fell strictly below required threshold.
    #[error("coverage gate failed: coverage {actual_bps} bps < required {required_bps} bps")]
    CoverageBelowThreshold { actual_bps: u16, required_bps: u16 },
    /// Supplied 4-seat permutation was not a bijection over `{0, 1, 2, 3}`.
    #[error("invalid 4-seat permutation: {perm:?}")]
    InvalidPermutation { perm: [u8; 4] },
    /// Canonical parity digest diverged across permutations.
    #[error("permutation hash parity mismatch: expected {expected:#018x}, got {actual:#018x}")]
    PermutationHashMismatch { expected: u64, actual: u64 },
}

impl From<CrCornerCaseError> for CoverageGateError {
    fn from(err: CrCornerCaseError) -> Self {
        Self::CornerCase(err.to_string())
    }
}

/// Exact integer coverage ratio in basis points (`0..=10_000`), zero floating-point math.
#[must_use]
pub const fn compute_coverage_bps(covered: u32, total: u32) -> u16 {
    if total == 0 || covered == 0 {
        return 0;
    }
    if covered >= total {
        return FULL_COVERAGE_BPS;
    }
    (((covered as u64) * (FULL_COVERAGE_BPS as u64)) / (total as u64)) as u16
}

/// Returns `true` strictly when `perm` is a bijection over `{0, 1, 2, 3}`.
#[must_use]
pub const fn is_valid_four_seat_bijection(perm: [u8; 4]) -> bool {
    let mut mask: u8 = 0;
    let mut i = 0usize;
    while i < 4 {
        let seat = perm[i];
        if seat >= 4 {
            return false;
        }
        let bit = 1u8 << seat;
        if (mask & bit) != 0 {
            return false;
        }
        mask |= bit;
        i += 1;
    }
    mask == FOUR_SEAT_MASK
}

/// Tallies deterministic rule-family coverage from a [`CrCornerCaseReport`].
#[must_use]
pub fn tally_rule_family_coverage(
    cr_report: &CrCornerCaseReport,
    min_scenarios_per_family: u32,
    unresolved_violations: u32,
) -> RuleFamilyCoverageReport {
    let mut counts_by_family = BTreeMap::new();
    let pairs = [
        (RuleFamily::Cr613Layers, cr_report.layer_scenarios as u32),
        (RuleFamily::Cr603Apnap, cr_report.apnap_scenarios as u32),
        (
            RuleFamily::Cr616Replacements,
            cr_report.replacement_permutations as u32,
        ),
        (
            RuleFamily::Cr903Commander,
            cr_report.commander_scenarios as u32,
        ),
        (RuleFamily::Cr702Combat, cr_report.combat_scenarios as u32),
    ];

    let threshold = min_scenarios_per_family.max(1);
    let mut covered_families = BTreeSet::new();
    for (family, count) in pairs {
        counts_by_family.insert(family, count);
        if count >= threshold {
            covered_families.insert(family);
        }
    }

    let covered_family_count = u32::try_from(covered_families.len()).unwrap_or(u32::MAX);
    let total_family_count = u32::try_from(RuleFamily::ALL.len()).unwrap_or(u32::MAX);
    let coverage_bps = compute_coverage_bps(covered_family_count, total_family_count);

    RuleFamilyCoverageReport {
        counts_by_family,
        covered_families,
        covered_family_count,
        total_family_count,
        total_scenarios: u32::try_from(cr_report.total_scenarios).unwrap_or(u32::MAX),
        coverage_bps,
        unresolved_violations,
    }
}

/// Enforces `policy` fail-closed against `report`.
pub fn evaluate_coverage_gate(
    report: &RuleFamilyCoverageReport,
    policy: CoverageGatePolicy,
) -> Result<(), CoverageGateError> {
    if report.unresolved_violations > 0 {
        return Err(CoverageGateError::UnresolvedViolations {
            count: report.unresolved_violations,
        });
    }
    let required_bps = if policy.min_coverage_bps > FULL_COVERAGE_BPS {
        FULL_COVERAGE_BPS
    } else {
        policy.min_coverage_bps
    };
    if report.coverage_bps < required_bps {
        return Err(CoverageGateError::CoverageBelowThreshold {
            actual_bps: report.coverage_bps,
            required_bps,
        });
    }
    let min_per_family = policy.min_scenarios_per_family.max(1);
    if required_bps == FULL_COVERAGE_BPS {
        for family in RuleFamily::ALL {
            let count = report.counts_by_family.get(&family).copied().unwrap_or(0);
            if !report.covered_families.contains(&family) || count < min_per_family {
                return Err(CoverageGateError::MissingRuleFamily {
                    family: family.slug(),
                });
            }
        }
    } else {
        let verified_covered = RuleFamily::ALL
            .iter()
            .filter(|family| {
                report.covered_families.contains(*family)
                    && report.counts_by_family.get(*family).copied().unwrap_or(0) >= min_per_family
            })
            .count();
        let actual_bps = compute_coverage_bps(
            u32::try_from(verified_covered).unwrap_or(u32::MAX),
            u32::try_from(RuleFamily::ALL.len()).unwrap_or(u32::MAX),
        );
        if actual_bps < required_bps {
            return Err(CoverageGateError::CoverageBelowThreshold {
                actual_bps,
                required_bps,
            });
        }
    }
    Ok(())
}

/// Generates all `4! = 24` canonical 4-seat permutations in deterministic order.
#[must_use]
pub fn canonical_four_seat_permutations() -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity(24);
    for a in 0u8..4 {
        for b in 0u8..4 {
            if b == a {
                continue;
            }
            for c in 0u8..4 {
                if c == a || c == b {
                    continue;
                }
                let d = 6 - a - b - c;
                out.push([a, b, c, d]);
            }
        }
    }
    out
}

/// Computes an order-invariant canonical seat-bag hash using `crate::coverage::fnv1a_64`.
fn canonical_seat_bag_digest(perm: [u8; 4], seat_tokens: &[u64; 4]) -> u64 {
    let mut mapped = [
        seat_tokens[usize::from(perm[0])],
        seat_tokens[usize::from(perm[1])],
        seat_tokens[usize::from(perm[2])],
        seat_tokens[usize::from(perm[3])],
    ];
    mapped.sort_unstable();
    let mut bytes = [0u8; 32];
    for (idx, val) in mapped.iter().enumerate() {
        let start = idx * 8;
        bytes[start..start + 8].copy_from_slice(&val.to_le_bytes());
    }
    fnv1a_64(&bytes)
}

/// Summary of the 4-seat permutation bijection and hash-parity check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermutationParityReport {
    pub permutations_checked: u32,
    pub canonical_bag_digest_hex: String,
    pub all_bijections_valid: bool,
    pub all_digests_matched: bool,
}

/// Verifies every permutation in `permutations` is a valid 4-seat bijection and
/// yields an identical canonical seat-bag digest over `seat_tokens`.
pub fn verify_four_seat_permutation_parity(
    permutations: &[[u8; 4]],
    seat_tokens: [u64; 4],
) -> Result<PermutationParityReport, CoverageGateError> {
    let mut expected: Option<u64> = None;
    for &perm in permutations {
        if !is_valid_four_seat_bijection(perm) {
            return Err(CoverageGateError::InvalidPermutation { perm });
        }
        let digest = canonical_seat_bag_digest(perm, &seat_tokens);
        match expected {
            None => expected = Some(digest),
            Some(exp) if exp != digest => {
                return Err(CoverageGateError::PermutationHashMismatch {
                    expected: exp,
                    actual: digest,
                });
            }
            Some(_) => {}
        }
    }

    let final_digest = expected.unwrap_or_else(|| fnv1a_64(&[]));
    Ok(PermutationParityReport {
        permutations_checked: u32::try_from(permutations.len()).unwrap_or(u32::MAX),
        canonical_bag_digest_hex: format!("{final_digest:016x}"),
        all_bijections_valid: true,
        all_digests_matched: true,
    })
}

/// Combined deterministic coverage and permutation gate report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusGateReport {
    pub coverage: RuleFamilyCoverageReport,
    pub permutation_parity: PermutationParityReport,
    pub corner_case_fnv1a_digest: u64,
    pub gate_digest_hex: String,
}

/// Runs the full offline CR corner-case corpus, checks coverage against `policy`,
/// and verifies all 24 4-seat permutations for bijection and hash parity.
pub fn run_corpus_coverage_and_permutation_gate(
    policy: CoverageGatePolicy,
) -> Result<CorpusGateReport, CoverageGateError> {
    let cr_report = run_cr_corner_case_corpus()?;
    let coverage = tally_rule_family_coverage(&cr_report, policy.min_scenarios_per_family, 0);
    evaluate_coverage_gate(&coverage, policy)?;

    let perms = canonical_four_seat_permutations();
    let seat_tokens = [
        fnv1a_64(b"seat_0_commander"),
        fnv1a_64(b"seat_1_commander"),
        fnv1a_64(b"seat_2_commander"),
        fnv1a_64(b"seat_3_commander"),
    ];
    let permutation_parity = verify_four_seat_permutation_parity(&perms, seat_tokens)?;

    let payload = format!(
        "cov={}|tot={}|perms={}|bag={}|cr={:016x}",
        coverage.coverage_bps,
        coverage.total_scenarios,
        permutation_parity.permutations_checked,
        permutation_parity.canonical_bag_digest_hex,
        cr_report.fnv1a_digest
    );
    let gate_digest_hex = format!("{:016x}", fnv1a_64(payload.as_bytes()));

    Ok(CorpusGateReport {
        coverage,
        permutation_parity,
        corner_case_fnv1a_digest: cr_report.fnv1a_digest,
        gate_digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): exact integer coverage BPS is always strictly
    /// bounded inside `0..=10_000` with exact zero and full boundary semantics.
    #[kani::proof]
    fn prove_coverage_bps_bounded_and_exact_endpoints() {
        let covered: u32 = kani::any();
        let total: u32 = kani::any();

        let bps = compute_coverage_bps(covered, total);
        assert!(bps <= FULL_COVERAGE_BPS);
        if total == 0 || covered == 0 {
            assert!(bps == 0);
        } else if covered >= total {
            assert!(bps == FULL_COVERAGE_BPS);
        }
    }

    /// Harness 2 (zero-escape): `is_valid_four_seat_bijection` returns `true`
    /// iff every element is `< 4` and all four elements are pairwise distinct.
    #[kani::proof]
    fn prove_four_seat_bijection_exact_mask() {
        let p0: u8 = kani::any();
        let p1: u8 = kani::any();
        let p2: u8 = kani::any();
        let p3: u8 = kani::any();

        let ok = is_valid_four_seat_bijection([p0, p1, p2, p3]);
        let in_range = p0 < 4 && p1 < 4 && p2 < 4 && p3 < 4;
        let distinct = p0 != p1 && p0 != p2 && p0 != p3 && p1 != p2 && p1 != p3 && p2 != p3;
        assert!(ok == (in_range && distinct));
    }
}
