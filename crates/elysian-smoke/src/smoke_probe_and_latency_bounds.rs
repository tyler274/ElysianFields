//! `no_std`, pure-integer smoke probe-count clamping (`1..=MAX_SMOKE_PROBES`),
//! exact pass/fail/skip outcome conservation, and per-probe latency ms budget
//! checking for `elysian-smoke`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic, `no_std`, and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Hard maximum smoke probes executed in a single bounded smoke sweep.
pub const MAX_SMOKE_PROBES: u32 = 256;

/// Default smoke probe cap.
pub const DEFAULT_SMOKE_PROBE_CAP: u32 = 32;

/// Minimum per-probe latency budget in milliseconds.
pub const MIN_PROBE_LATENCY_BUDGET_MS: u32 = 10;

/// Default per-probe latency budget in milliseconds.
pub const DEFAULT_PROBE_LATENCY_BUDGET_MS: u32 = 2_000;

/// Maximum per-probe latency budget in milliseconds.
pub const MAX_PROBE_LATENCY_BUDGET_MS: u32 = 60_000;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const SMOKE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Classification outcome for a single smoke probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmokeProbeOutcome {
    /// Probe satisfied all checks.
    Passed,
    /// Probe failed a check.
    Failed,
    /// Probe was skipped by target configuration.
    Skipped,
}

/// Validation failures returned by smoke probe and latency bound checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmokeBoundsError {
    /// Smoke sweep declared zero probes.
    ZeroProbes,
    /// Probe count exceeded the clamped cap.
    ProbeCountExceeded { count: u32, cap: u32 },
    /// Recording another outcome overflowed a `u32` counter.
    CounterOverflow,
    /// `passed + failed + skipped` overflowed `u32` or did not equal `total`.
    OutcomeConservationMismatch {
        passed: u32,
        failed: u32,
        skipped: u32,
        total: u32,
    },
    /// Probe latency exceeded the clamped millisecond budget.
    ProbeLatencyExceeded { latency_ms: u32, budget_ms: u32 },
}

/// Exact integer outcome accounting across passed, failed, and skipped probes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SmokeOutcomeAccounting {
    /// Probes that passed.
    pub passed: u32,
    /// Probes that failed.
    pub failed: u32,
    /// Probes that were skipped.
    pub skipped: u32,
    /// Total probes recorded.
    pub total: u32,
}

impl SmokeOutcomeAccounting {
    /// Returns `true` iff `passed + failed + skipped == total` without overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        let Some(pf) = self.passed.checked_add(self.failed) else {
            return false;
        };
        match pf.checked_add(self.skipped) {
            Some(sum) => sum == self.total,
            None => false,
        }
    }

    /// Validates `passed + failed + skipped == total` and returns the sum.
    pub const fn validate_conservation_pure(self) -> Result<u32, SmokeBoundsError> {
        validate_smoke_outcome_conservation_pure(self.passed, self.failed, self.skipped, self.total)
    }

    /// Records one probe outcome using checked `u32` arithmetic while preserving
    /// exact conservation.
    pub const fn record_pure(self, outcome: SmokeProbeOutcome) -> Result<Self, SmokeBoundsError> {
        let Some(next_total) = self.total.checked_add(1) else {
            return Err(SmokeBoundsError::CounterOverflow);
        };
        let (passed, failed, skipped) = match outcome {
            SmokeProbeOutcome::Passed => {
                let Some(next) = self.passed.checked_add(1) else {
                    return Err(SmokeBoundsError::CounterOverflow);
                };
                (next, self.failed, self.skipped)
            }
            SmokeProbeOutcome::Failed => {
                let Some(next) = self.failed.checked_add(1) else {
                    return Err(SmokeBoundsError::CounterOverflow);
                };
                (self.passed, next, self.skipped)
            }
            SmokeProbeOutcome::Skipped => {
                let Some(next) = self.skipped.checked_add(1) else {
                    return Err(SmokeBoundsError::CounterOverflow);
                };
                (self.passed, self.failed, next)
            }
        };
        Ok(Self {
            passed,
            failed,
            skipped,
            total: next_total,
        })
    }
}

/// Idempotently clamps a smoke probe cap into `1..=MAX_SMOKE_PROBES`.
#[must_use]
pub const fn clamp_smoke_probe_cap_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_SMOKE_PROBES {
        MAX_SMOKE_PROBES
    } else {
        requested
    }
}

/// Validates that `count` lies in `1..=clamp_smoke_probe_cap_pure(requested_cap)`.
pub const fn validate_smoke_probe_count_pure(
    count: u32,
    requested_cap: u32,
) -> Result<u32, SmokeBoundsError> {
    if count == 0 {
        return Err(SmokeBoundsError::ZeroProbes);
    }
    let cap = clamp_smoke_probe_cap_pure(requested_cap);
    if count > cap {
        return Err(SmokeBoundsError::ProbeCountExceeded { count, cap });
    }
    Ok(count)
}

/// Verifies `passed + failed + skipped == total` without `u32` overflow.
pub const fn validate_smoke_outcome_conservation_pure(
    passed: u32,
    failed: u32,
    skipped: u32,
    total: u32,
) -> Result<u32, SmokeBoundsError> {
    let Some(pf) = passed.checked_add(failed) else {
        return Err(SmokeBoundsError::OutcomeConservationMismatch {
            passed,
            failed,
            skipped,
            total,
        });
    };
    match pf.checked_add(skipped) {
        Some(sum) if sum == total => Ok(sum),
        _ => Err(SmokeBoundsError::OutcomeConservationMismatch {
            passed,
            failed,
            skipped,
            total,
        }),
    }
}

/// Idempotently clamps a per-probe latency budget into
/// `MIN_PROBE_LATENCY_BUDGET_MS..=MAX_PROBE_LATENCY_BUDGET_MS`.
#[must_use]
pub const fn clamp_probe_latency_budget_ms_pure(requested_ms: u32) -> u32 {
    if requested_ms < MIN_PROBE_LATENCY_BUDGET_MS {
        MIN_PROBE_LATENCY_BUDGET_MS
    } else if requested_ms > MAX_PROBE_LATENCY_BUDGET_MS {
        MAX_PROBE_LATENCY_BUDGET_MS
    } else {
        requested_ms
    }
}

/// Validates that `latency_ms <= clamp_probe_latency_budget_ms_pure(requested_budget_ms)`.
pub const fn check_probe_latency_ms_pure(
    latency_ms: u32,
    requested_budget_ms: u32,
) -> Result<u32, SmokeBoundsError> {
    let budget_ms = clamp_probe_latency_budget_ms_pure(requested_budget_ms);
    if latency_ms > budget_ms {
        return Err(SmokeBoundsError::ProbeLatencyExceeded {
            latency_ms,
            budget_ms,
        });
    }
    Ok(latency_ms)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_PROBE_LATENCY_BUDGET_MS, MAX_SMOKE_PROBES, MIN_PROBE_LATENCY_BUDGET_MS,
        SmokeOutcomeAccounting, SmokeProbeOutcome, check_probe_latency_ms_pure,
        clamp_probe_latency_budget_ms_pure, clamp_smoke_probe_cap_pure,
        validate_smoke_outcome_conservation_pure, validate_smoke_probe_count_pure,
    };

    #[kani::proof]
    fn kani_smoke_probe_cap_and_latency_bounds() {
        let requested_cap: u32 = kani::any();
        let count: u32 = kani::any();
        let latency_ms: u32 = kani::any();
        let requested_budget_ms: u32 = kani::any();

        let eff_cap = clamp_smoke_probe_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_SMOKE_PROBES);
        assert_eq!(clamp_smoke_probe_cap_pure(eff_cap), eff_cap);
        assert_eq!(
            validate_smoke_probe_count_pure(count, requested_cap).is_ok(),
            count >= 1 && count <= eff_cap
        );

        let eff_budget = clamp_probe_latency_budget_ms_pure(requested_budget_ms);
        assert!(eff_budget >= MIN_PROBE_LATENCY_BUDGET_MS);
        assert!(eff_budget <= MAX_PROBE_LATENCY_BUDGET_MS);
        assert_eq!(clamp_probe_latency_budget_ms_pure(eff_budget), eff_budget);
        assert_eq!(
            check_probe_latency_ms_pure(latency_ms, requested_budget_ms).is_ok(),
            latency_ms <= eff_budget
        );
    }

    #[kani::proof]
    fn kani_smoke_outcome_conservation_exact() {
        let passed: u32 = kani::any();
        let failed: u32 = kani::any();
        let skipped: u32 = kani::any();
        let total: u32 = kani::any();
        let outcome_tag: u8 = kani::any();

        let expected_ok = passed
            .checked_add(failed)
            .and_then(|s| s.checked_add(skipped))
            == Some(total);
        assert_eq!(
            validate_smoke_outcome_conservation_pure(passed, failed, skipped, total).is_ok(),
            expected_ok
        );

        let acct = SmokeOutcomeAccounting {
            passed,
            failed,
            skipped,
            total,
        };
        assert_eq!(acct.is_conserved(), expected_ok);
        assert_eq!(acct.validate_conservation_pure().is_ok(), expected_ok);

        let outcome = match outcome_tag % 3 {
            0 => SmokeProbeOutcome::Passed,
            1 => SmokeProbeOutcome::Failed,
            _ => SmokeProbeOutcome::Skipped,
        };
        if let Ok(next) = acct.record_pure(outcome) {
            assert_eq!(next.total, acct.total + 1);
            assert_eq!(next.is_conserved(), expected_ok);
        }
    }
}
