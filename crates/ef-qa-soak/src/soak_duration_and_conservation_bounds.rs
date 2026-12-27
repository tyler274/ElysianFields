//! Bounded QA soak tick/duration clamping, exact pass/fail/crash outcome
//! conservation (`passed + failed + crashed == total_runs`), and fail-closed
//! zero-crash release gate validation.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed soak tick count for a valid QA run.
pub const MIN_SOAK_TICKS: u32 = 1;

/// Hard ceiling for soak ticks in a single deterministic QA run.
pub const MAX_SOAK_TICKS: u32 = 100_000;

/// Default soak tick count.
pub const DEFAULT_SOAK_TICKS: u32 = 1_000;

/// Basis-point scale (`10_000 bps = 100.00%`).
pub const SOAK_BPS_SCALE: u16 = 10_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const QA_SOAK_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by soak duration, outcome conservation, and release gates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoakBoundsError {
    #[error("soak tick count must be at least {min}")]
    ZeroSoakTicks { min: u32 },
    #[error("soak tick count {ticks} exceeds maximum {max}")]
    SoakTicksTooLarge { ticks: u32, max: u32 },
    #[error("soak total_runs must be at least 1")]
    ZeroSoakRuns,
    #[error("soak outcome mismatch: {passed} + {failed} + {crashed} != {total_runs}")]
    OutcomeConservationMismatch {
        passed: u64,
        failed: u64,
        crashed: u64,
        total_runs: u64,
    },
    #[error("soak release gate blocked by {crashed} crash(es)")]
    CrashDetected { crashed: u64 },
    #[error("soak release gate blocked by {failed} failure(s)")]
    FailuresDetected { failed: u64 },
}

/// Verified outcome conservation record for a QA soak run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoakOutcomeAccounting {
    pub passed: u64,
    pub failed: u64,
    pub crashed: u64,
    pub total_runs: u64,
    pub pass_rate_bps: u16,
}

/// Clamps any soak tick/duration value strictly within `MIN_SOAK_TICKS..=MAX_SOAK_TICKS`.
#[must_use]
pub const fn clamp_soak_ticks_pure(raw_ticks: u32) -> u32 {
    if raw_ticks < MIN_SOAK_TICKS {
        MIN_SOAK_TICKS
    } else if raw_ticks > MAX_SOAK_TICKS {
        MAX_SOAK_TICKS
    } else {
        raw_ticks
    }
}

/// Validates that `ticks` lies strictly inside `MIN_SOAK_TICKS..=MAX_SOAK_TICKS`.
pub const fn validate_soak_ticks_pure(ticks: u32) -> Result<u32, SoakBoundsError> {
    if ticks < MIN_SOAK_TICKS {
        return Err(SoakBoundsError::ZeroSoakTicks {
            min: MIN_SOAK_TICKS,
        });
    }
    if ticks > MAX_SOAK_TICKS {
        return Err(SoakBoundsError::SoakTicksTooLarge {
            ticks,
            max: MAX_SOAK_TICKS,
        });
    }
    Ok(ticks)
}

/// Verifies exact outcome conservation with overflow-checked `u64` arithmetic
/// (`passed + failed + crashed == total_runs`).
#[must_use]
pub const fn check_soak_outcome_conservation_pure(
    passed: u64,
    failed: u64,
    crashed: u64,
    total_runs: u64,
) -> bool {
    let partial = match passed.checked_add(failed) {
        Some(sum) => sum,
        None => return false,
    };
    match partial.checked_add(crashed) {
        Some(sum) => sum == total_runs,
        None => false,
    }
}

/// Computes integer pass rate strictly in `0..=10_000` bps with a safe zero floor.
#[must_use]
pub const fn pass_rate_bps_pure(passed: u64, total_runs: u64) -> u16 {
    if total_runs == 0 {
        return 0;
    }
    if passed >= total_runs {
        return SOAK_BPS_SCALE;
    }
    let scaled = (passed as u128) * (SOAK_BPS_SCALE as u128);
    (scaled / (total_runs as u128)) as u16
}

/// Validates exact outcome conservation and enforces a fail-closed zero-crash,
/// zero-failure release gate.
pub const fn validate_soak_release_gate_pure(
    passed: u64,
    failed: u64,
    crashed: u64,
    total_runs: u64,
) -> Result<SoakOutcomeAccounting, SoakBoundsError> {
    if total_runs == 0 {
        return Err(SoakBoundsError::ZeroSoakRuns);
    }
    if !check_soak_outcome_conservation_pure(passed, failed, crashed, total_runs) {
        return Err(SoakBoundsError::OutcomeConservationMismatch {
            passed,
            failed,
            crashed,
            total_runs,
        });
    }
    if crashed > 0 {
        return Err(SoakBoundsError::CrashDetected { crashed });
    }
    if failed > 0 {
        return Err(SoakBoundsError::FailuresDetected { failed });
    }
    Ok(SoakOutcomeAccounting {
        passed,
        failed,
        crashed,
        total_runs,
        pass_rate_bps: pass_rate_bps_pure(passed, total_runs),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that soak tick clamping stays within
    /// `MIN_SOAK_TICKS..=MAX_SOAK_TICKS` and matches exact validation semantics.
    #[kani::proof]
    fn proof_soak_ticks_clamp_and_validate_exact() {
        let raw_ticks: u32 = kani::any();
        let clamped = clamp_soak_ticks_pure(raw_ticks);
        assert!(clamped >= MIN_SOAK_TICKS && clamped <= MAX_SOAK_TICKS);
        assert!(validate_soak_ticks_pure(clamped) == Ok(clamped));
        if raw_ticks < MIN_SOAK_TICKS || raw_ticks > MAX_SOAK_TICKS {
            assert!(validate_soak_ticks_pure(raw_ticks).is_err());
        } else {
            assert!(validate_soak_ticks_pure(raw_ticks) == Ok(raw_ticks));
        }
    }

    /// Proves unconditionally that soak outcome conservation rejects overflow/mismatch
    /// and the release gate fails closed on zero runs, any crash, or any failure.
    #[kani::proof]
    fn proof_soak_outcome_conservation_and_zero_crash_gate() {
        let passed: u64 = kani::any();
        let failed: u64 = kani::any();
        let crashed: u64 = kani::any();
        let total_runs: u64 = kani::any();

        let conserved = check_soak_outcome_conservation_pure(passed, failed, crashed, total_runs);
        let expected_conserved = passed
            .checked_add(failed)
            .and_then(|s| s.checked_add(crashed))
            == Some(total_runs);
        assert!(conserved == expected_conserved);

        let gate = validate_soak_release_gate_pure(passed, failed, crashed, total_runs);
        if total_runs == 0 || !conserved || crashed > 0 || failed > 0 {
            assert!(gate.is_err());
        } else {
            let ok = gate.unwrap();
            assert!(ok.passed == total_runs);
            assert!(ok.crashed == 0);
            assert!(ok.failed == 0);
            assert!(ok.pass_rate_bps == SOAK_BPS_SCALE);
        }
    }
}
