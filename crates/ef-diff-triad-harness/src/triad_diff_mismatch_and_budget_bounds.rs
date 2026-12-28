//! Bounded triad engine parity accounting (`matched + mismatched == compared <= budget`),
//! basis-point mismatch rates (`0..=10_000`), and fail-closed zero-budget guards.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::report::TriadDomainKind;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const TRIAD_BPS_SCALE: u16 = 10_000;

/// Hard ceiling for a single differential comparison budget.
pub const MAX_TRIAD_COMPARISON_BUDGET: u64 = 1_000_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const TRIAD_DIFF_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by triad diff parity and budget bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriadDiffBoundsError {
    #[error("triad comparison budget must be at least 1")]
    ZeroBudget,
    #[error("triad comparison budget {budget} exceeds maximum {max}")]
    BudgetTooLarge { budget: u64, max: u64 },
    #[error("compared count {compared} exceeds budget {budget}")]
    BudgetExceeded { compared: u64, budget: u64 },
    #[error("parity accounting mismatch: {matched} + {mismatched} != {compared}")]
    AccountingMismatch {
        matched: u64,
        mismatched: u64,
        compared: u64,
    },
    #[error("mismatch rate {rate_bps} bps exceeds threshold {threshold_bps} bps")]
    MismatchRateExceeded { rate_bps: u16, threshold_bps: u16 },
}

/// Verified parity accounting summary for a single differential check window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriadParityAccounting {
    pub domain: TriadDomainKind,
    pub matched: u64,
    pub mismatched: u64,
    pub compared: u64,
    pub budget: u64,
    pub mismatch_rate_bps: u16,
    pub threshold_bps: u16,
}

/// Computes mismatch rate strictly inside `0..=10_000` bps with a safe zero-compared floor.
#[must_use]
pub const fn mismatch_rate_bps_pure(mismatched: u64, compared: u64) -> u16 {
    if compared == 0 {
        return 0;
    }
    if mismatched >= compared {
        return TRIAD_BPS_SCALE;
    }
    let scaled = (mismatched as u128) * (TRIAD_BPS_SCALE as u128);
    (scaled / (compared as u128)) as u16
}

/// Pure scalar check verifying `budget > 0`, `compared <= budget`, and
/// overflow-checked `matched + mismatched == compared`.
#[must_use]
pub const fn check_triad_parity_accounting_pure(
    matched: u64,
    mismatched: u64,
    compared: u64,
    budget: u64,
) -> bool {
    if budget == 0 || compared > budget {
        return false;
    }
    match matched.checked_add(mismatched) {
        Some(total) => total == compared,
        None => false,
    }
}

/// Clamps any mismatch threshold in basis points strictly within `0..=10_000`.
#[must_use]
pub const fn clamp_mismatch_threshold_bps_pure(raw_bps: u16) -> u16 {
    if raw_bps > TRIAD_BPS_SCALE {
        TRIAD_BPS_SCALE
    } else {
        raw_bps
    }
}

/// Validates budget, exact parity accounting conservation, and mismatch-rate threshold.
pub const fn evaluate_triad_parity_pure(
    domain: TriadDomainKind,
    matched: u64,
    mismatched: u64,
    compared: u64,
    budget: u64,
    max_mismatch_bps: u16,
) -> Result<TriadParityAccounting, TriadDiffBoundsError> {
    if budget == 0 {
        return Err(TriadDiffBoundsError::ZeroBudget);
    }
    if budget > MAX_TRIAD_COMPARISON_BUDGET {
        return Err(TriadDiffBoundsError::BudgetTooLarge {
            budget,
            max: MAX_TRIAD_COMPARISON_BUDGET,
        });
    }
    if compared > budget {
        return Err(TriadDiffBoundsError::BudgetExceeded { compared, budget });
    }
    let sum_ok = match matched.checked_add(mismatched) {
        Some(total) => total == compared,
        None => false,
    };
    if !sum_ok {
        return Err(TriadDiffBoundsError::AccountingMismatch {
            matched,
            mismatched,
            compared,
        });
    }
    let rate_bps = mismatch_rate_bps_pure(mismatched, compared);
    let threshold_bps = clamp_mismatch_threshold_bps_pure(max_mismatch_bps);
    if rate_bps > threshold_bps || (threshold_bps == 0 && mismatched > 0) {
        return Err(TriadDiffBoundsError::MismatchRateExceeded {
            rate_bps,
            threshold_bps,
        });
    }
    Ok(TriadParityAccounting {
        domain,
        matched,
        mismatched,
        compared,
        budget,
        mismatch_rate_bps: rate_bps,
        threshold_bps,
    })
}

/// Convenience wrapper evaluating `(checks_passed, checks_total)` from a domain report
/// with zero mismatch tolerance (`0` bps).
pub const fn evaluate_domain_checks_strict(
    domain: TriadDomainKind,
    checks_passed: u64,
    checks_total: u64,
    budget: u64,
) -> Result<TriadParityAccounting, TriadDiffBoundsError> {
    let mismatched = checks_total.saturating_sub(checks_passed);
    evaluate_triad_parity_pure(domain, checks_passed, mismatched, checks_total, budget, 0)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `check_triad_parity_accounting_pure` fails closed
    /// on zero budget, over-budget comparisons, and mismatched or overflowing sums.
    #[kani::proof]
    fn proof_triad_parity_accounting_and_zero_budget_fail_closed() {
        let matched: u64 = kani::any();
        let mismatched: u64 = kani::any();
        let compared: u64 = kani::any();
        let budget: u64 = kani::any();

        let ok = check_triad_parity_accounting_pure(matched, mismatched, compared, budget);
        let expected =
            budget > 0 && compared <= budget && matched.checked_add(mismatched) == Some(compared);
        assert!(ok == expected);
        if budget == 0 {
            assert!(!ok);
        }
    }

    /// Proves unconditionally that `mismatch_rate_bps_pure` stays within `0..=10_000`
    /// bps, returns `0` when `compared == 0`, and returns `10_000` when `mismatched >= compared > 0`.
    #[kani::proof]
    fn proof_mismatch_rate_bps_bounded_and_exact() {
        let mismatched: u64 = kani::any();
        let compared: u64 = kani::any();
        let rate = mismatch_rate_bps_pure(mismatched, compared);
        assert!(rate <= TRIAD_BPS_SCALE);
        if compared == 0 {
            assert!(rate == 0);
        } else if mismatched >= compared {
            assert!(rate == TRIAD_BPS_SCALE);
        } else if mismatched == 0 {
            assert!(rate == 0);
        }
    }
}
