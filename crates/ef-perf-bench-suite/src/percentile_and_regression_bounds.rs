#![forbid(unsafe_code)]
//! Monotonic percentile triple validation (`p50 <= p95 <= p99`), overflow-safe
//! regression basis-point delta computation (`u128`), and fail-closed threshold
//! gate checking (`<= max_regression_bps`).
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::complex_board_ux_stress_bench::{FRAME_BUDGET_60FPS_US, FRAME_BUDGET_120FPS_US};

/// Basis-point denominator (`10_000` bps = 100%).
pub const REGRESSION_BPS_SCALE: u128 = 10_000;

/// Default maximum allowable latency regression in basis points (`1_000` bps = 10%).
pub const DEFAULT_MAX_REGRESSION_BPS: u64 = 1_000;

/// Hard upper bound for configurable regression thresholds in basis points (`10_000` bps = 100%).
pub const HARD_MAX_REGRESSION_BPS: u64 = 10_000;

/// Re-exported 60 FPS frame budget in microseconds.
pub const BENCH_FRAME_BUDGET_60FPS_US: u64 = FRAME_BUDGET_60FPS_US;

/// Re-exported 120 FPS frame budget in microseconds.
pub const BENCH_FRAME_BUDGET_120FPS_US: u64 = FRAME_BUDGET_120FPS_US;

/// Monotonic latency percentile triple obeying `p50_us <= p95_us <= p99_us`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PercentileTripleUs {
    pub p50_us: u64,
    pub p95_us: u64,
    pub p99_us: u64,
}

impl PercentileTripleUs {
    /// Returns `true` iff `p50_us <= p95_us <= p99_us`.
    #[must_use]
    pub const fn is_monotonic(self) -> bool {
        self.p50_us <= self.p95_us && self.p95_us <= self.p99_us
    }
}

/// Deterministic error emitted when percentile ordering or regression gates fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PerfBoundError {
    /// Percentile triple violated `p50 <= p95 <= p99`.
    NonMonotonicPercentiles {
        p50_us: u64,
        p95_us: u64,
        p99_us: u64,
    },
    /// Baseline measurement was zero, making relative regression undefined.
    ZeroBaselineLatency,
    /// Computed regression exceeded the configured threshold in basis points.
    RegressionThresholdExceeded {
        regression_bps: u128,
        max_regression_bps: u64,
    },
}

/// Validates that a percentile triple obeys `p50_us <= p95_us <= p99_us`.
pub const fn validate_percentile_triple_pure(
    p50_us: u64,
    p95_us: u64,
    p99_us: u64,
) -> Result<PercentileTripleUs, PerfBoundError> {
    if p50_us > p95_us || p95_us > p99_us {
        return Err(PerfBoundError::NonMonotonicPercentiles {
            p50_us,
            p95_us,
            p99_us,
        });
    }
    Ok(PercentileTripleUs {
        p50_us,
        p95_us,
        p99_us,
    })
}

/// Repairs a percentile triple into non-decreasing order (`p50 <= p95 <= p99`).
#[must_use]
pub const fn normalize_percentile_triple_pure(
    p50_us: u64,
    p95_us: u64,
    p99_us: u64,
) -> PercentileTripleUs {
    let eff_p95 = if p95_us < p50_us { p50_us } else { p95_us };
    let eff_p99 = if p99_us < eff_p95 { eff_p95 } else { p99_us };
    PercentileTripleUs {
        p50_us,
        p95_us: eff_p95,
        p99_us: eff_p99,
    }
}

/// Clamps a regression threshold into `0..=HARD_MAX_REGRESSION_BPS`.
#[must_use]
pub const fn clamp_regression_threshold_bps_pure(max_regression_bps: u64) -> u64 {
    if max_regression_bps > HARD_MAX_REGRESSION_BPS {
        HARD_MAX_REGRESSION_BPS
    } else {
        max_regression_bps
    }
}

/// Computes the non-negative regression delta in basis points using overflow-safe `u128` math:
/// `0` when `candidate_us <= baseline_us`, else
/// `ceil((candidate_us - baseline_us) * 10_000 / baseline_us)`.
///
/// Fails closed on `baseline_us == 0`.
pub const fn regression_delta_bps_pure(
    baseline_us: u64,
    candidate_us: u64,
) -> Result<u128, PerfBoundError> {
    if baseline_us == 0 {
        return Err(PerfBoundError::ZeroBaselineLatency);
    }
    if candidate_us <= baseline_us {
        return Ok(0);
    }
    let delta = (candidate_us - baseline_us) as u128;
    let numer = delta * REGRESSION_BPS_SCALE;
    let denom = baseline_us as u128;
    Ok(numer.div_ceil(denom))
}

/// Fail-closed regression gate enforcing `regression_delta_bps_pure <= clamped_max_bps`.
pub const fn check_regression_gate_pure(
    baseline_us: u64,
    candidate_us: u64,
    max_regression_bps: u64,
) -> Result<u128, PerfBoundError> {
    let eff_max = clamp_regression_threshold_bps_pure(max_regression_bps);
    let regression_bps = match regression_delta_bps_pure(baseline_us, candidate_us) {
        Ok(bps) => bps,
        Err(err) => return Err(err),
    };
    if regression_bps > eff_max as u128 {
        return Err(PerfBoundError::RegressionThresholdExceeded {
            regression_bps,
            max_regression_bps: eff_max,
        });
    }
    Ok(regression_bps)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_percentile_triple_ordering_exact() {
        let p50: u64 = kani::any();
        let p95: u64 = kani::any();
        let p99: u64 = kani::any();

        let normalized = normalize_percentile_triple_pure(p50, p95, p99);
        assert!(normalized.is_monotonic());
        assert!(normalized.p50_us <= normalized.p95_us);
        assert!(normalized.p95_us <= normalized.p99_us);

        match validate_percentile_triple_pure(p50, p95, p99) {
            Ok(t) => {
                assert!(t.is_monotonic());
                assert!(t.p50_us == p50 && t.p95_us == p95 && t.p99_us == p99);
            }
            Err(PerfBoundError::NonMonotonicPercentiles { .. }) => {
                assert!(p50 > p95 || p95 > p99);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }

    #[kani::proof]
    fn kani_regression_bps_overflow_safe_and_fail_closed() {
        let baseline: u64 = kani::any();
        let candidate: u64 = kani::any();
        let max_bps: u64 = kani::any();

        let eff_max = clamp_regression_threshold_bps_pure(max_bps);
        assert!(eff_max <= HARD_MAX_REGRESSION_BPS);

        match check_regression_gate_pure(baseline, candidate, max_bps) {
            Ok(bps) => {
                assert!(baseline > 0);
                assert!(bps <= eff_max as u128);
                if candidate <= baseline {
                    assert!(bps == 0);
                } else {
                    assert!(bps > 0);
                }
            }
            Err(PerfBoundError::ZeroBaselineLatency) => {
                assert!(baseline == 0);
            }
            Err(PerfBoundError::RegressionThresholdExceeded {
                regression_bps,
                max_regression_bps,
            }) => {
                assert!(baseline > 0);
                assert!(max_regression_bps == eff_max);
                assert!(regression_bps > eff_max as u128);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }
}
