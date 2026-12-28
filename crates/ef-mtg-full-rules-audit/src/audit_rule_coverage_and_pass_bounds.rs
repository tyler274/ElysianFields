//! Pure-integer rule-audit accounting conservation, basis-point coverage calculation,
//! and fail-closed zero-total validation for `ef-mtg-full-rules-audit`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::fixtures::{FixtureSuiteReport, MIN_REQUIRED_FIXTURES}`.

use thiserror::Error;

use crate::fixtures::{FixtureSuiteReport, MIN_REQUIRED_FIXTURES};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const RULES_AUDIT_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Full-scale basis-point denominator (`100.00%`).
pub const BPS_SCALE: u32 = 10_000;
/// Default minimum pass-rate floor in basis points (`100.00%`).
pub const DEFAULT_PASS_RATE_FLOOR_BPS: u32 = BPS_SCALE;
/// Minimum required fixture count reused from `crate::fixtures`.
pub const MIN_REQUIRED_AUDIT_FIXTURES: usize = MIN_REQUIRED_FIXTURES;

/// Discrete outcome bucket for a single audited rule or fixture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleAuditOutcome {
    Passed,
    Failed,
    Skipped,
}

/// Fail-closed validation errors for rule-audit conservation and basis-point coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RuleAuditBoundsError {
    #[error("rule audit total count must be greater than zero")]
    ZeroTotalRules,
    #[error("rule audit counter overflowed u64")]
    CounterOverflow,
    #[error(
        "rule audit conservation mismatch: passed={passed} + failed={failed} + skipped={skipped} != total={total}"
    )]
    ConservationMismatch {
        passed: u64,
        failed: u64,
        skipped: u64,
        total: u64,
    },
    #[error("rule audit total {total} is below required minimum {minimum}")]
    TotalBelowMinimum { total: u64, minimum: u64 },
    #[error("rule audit coverage {coverage_bps} bps is below floor {floor_bps} bps")]
    CoverageBelowFloor { coverage_bps: u32, floor_bps: u32 },
    #[error("rule audit pass rate {pass_bps} bps is below floor {floor_bps} bps")]
    PassRateBelowFloor { pass_bps: u32, floor_bps: u32 },
}

/// Conserved, non-empty rule-audit accounting tuple (`passed + failed + skipped == total > 0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuleAuditCounts {
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub total: u64,
}

impl RuleAuditCounts {
    /// Validates and constructs a conserved non-empty audit count tuple.
    pub const fn new(
        passed: u64,
        failed: u64,
        skipped: u64,
        total: u64,
    ) -> Result<Self, RuleAuditBoundsError> {
        validate_rule_audit_counts(passed, failed, skipped, total)
    }

    /// Returns `passed + failed` with overflow protection.
    #[must_use]
    pub const fn executed(self) -> Option<u64> {
        self.passed.checked_add(self.failed)
    }

    /// Returns `true` when `total > 0` and `passed + failed + skipped == total` without overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        if self.total == 0 {
            return false;
        }
        match self.passed.checked_add(self.failed) {
            Some(exec) => match exec.checked_add(self.skipped) {
                Some(sum) => sum == self.total,
                None => false,
            },
            None => false,
        }
    }

    /// Computes executed coverage `(passed + failed) / total` in basis points `0..=10_000`.
    pub const fn coverage_bps(self) -> Result<u32, RuleAuditBoundsError> {
        if self.total == 0 {
            return Err(RuleAuditBoundsError::ZeroTotalRules);
        }
        let exec = match self.executed() {
            Some(e) => e,
            None => return Err(RuleAuditBoundsError::CounterOverflow),
        };
        let sum = match exec.checked_add(self.skipped) {
            Some(s) => s,
            None => return Err(RuleAuditBoundsError::CounterOverflow),
        };
        if sum != self.total {
            return Err(RuleAuditBoundsError::ConservationMismatch {
                passed: self.passed,
                failed: self.failed,
                skipped: self.skipped,
                total: self.total,
            });
        }
        ratio_bps_u128_pure(exec, self.total)
    }

    /// Computes pass rate `passed / total` in basis points `0..=10_000`.
    pub const fn pass_rate_bps(self) -> Result<u32, RuleAuditBoundsError> {
        if !self.is_conserved() {
            return Err(
                match validate_rule_audit_counts(self.passed, self.failed, self.skipped, self.total)
                {
                    Ok(_) => RuleAuditBoundsError::ZeroTotalRules,
                    Err(err) => err,
                },
            );
        }
        ratio_bps_u128_pure(self.passed, self.total)
    }

    /// Computes skip rate `skipped / total` in basis points `0..=10_000`.
    pub const fn skip_rate_bps(self) -> Result<u32, RuleAuditBoundsError> {
        if !self.is_conserved() {
            return Err(
                match validate_rule_audit_counts(self.passed, self.failed, self.skipped, self.total)
                {
                    Ok(_) => RuleAuditBoundsError::ZeroTotalRules,
                    Err(err) => err,
                },
            );
        }
        ratio_bps_u128_pure(self.skipped, self.total)
    }
}

/// Pure `const fn` clamp into `[0, BPS_SCALE]`.
#[must_use]
pub const fn clamp_bps(raw_bps: u32) -> u32 {
    if raw_bps > BPS_SCALE {
        BPS_SCALE
    } else {
        raw_bps
    }
}

/// Validates exact conservation `passed + failed + skipped == total` and rejects `total == 0`.
pub const fn validate_rule_audit_counts(
    passed: u64,
    failed: u64,
    skipped: u64,
    total: u64,
) -> Result<RuleAuditCounts, RuleAuditBoundsError> {
    if total == 0 {
        return Err(RuleAuditBoundsError::ZeroTotalRules);
    }
    let exec = match passed.checked_add(failed) {
        Some(e) => e,
        None => return Err(RuleAuditBoundsError::CounterOverflow),
    };
    let sum = match exec.checked_add(skipped) {
        Some(s) => s,
        None => return Err(RuleAuditBoundsError::CounterOverflow),
    };
    if sum != total {
        return Err(RuleAuditBoundsError::ConservationMismatch {
            passed,
            failed,
            skipped,
            total,
        });
    }
    Ok(RuleAuditCounts {
        passed,
        failed,
        skipped,
        total,
    })
}

/// Computes `floor(numerator * 10_000 / total)` via `u128`, rejecting `total == 0` and `numerator > total`.
pub const fn ratio_bps_u128_pure(numerator: u64, total: u64) -> Result<u32, RuleAuditBoundsError> {
    if total == 0 {
        return Err(RuleAuditBoundsError::ZeroTotalRules);
    }
    if numerator > total {
        return Err(RuleAuditBoundsError::ConservationMismatch {
            passed: numerator,
            failed: 0,
            skipped: 0,
            total,
        });
    }
    let scaled = (numerator as u128) * (BPS_SCALE as u128);
    Ok((scaled / (total as u128)) as u32)
}

/// Records one outcome into a conserved `RuleAuditCounts`, incrementing `total` atomically.
pub const fn record_rule_audit_outcome(
    counts: RuleAuditCounts,
    outcome: RuleAuditOutcome,
) -> Result<RuleAuditCounts, RuleAuditBoundsError> {
    if let Err(err) =
        validate_rule_audit_counts(counts.passed, counts.failed, counts.skipped, counts.total)
    {
        return Err(err);
    }
    let next_total = match counts.total.checked_add(1) {
        Some(t) => t,
        None => return Err(RuleAuditBoundsError::CounterOverflow),
    };
    let (passed, failed, skipped) = match outcome {
        RuleAuditOutcome::Passed => match counts.passed.checked_add(1) {
            Some(p) => (p, counts.failed, counts.skipped),
            None => return Err(RuleAuditBoundsError::CounterOverflow),
        },
        RuleAuditOutcome::Failed => match counts.failed.checked_add(1) {
            Some(f) => (counts.passed, f, counts.skipped),
            None => return Err(RuleAuditBoundsError::CounterOverflow),
        },
        RuleAuditOutcome::Skipped => match counts.skipped.checked_add(1) {
            Some(s) => (counts.passed, counts.failed, s),
            None => return Err(RuleAuditBoundsError::CounterOverflow),
        },
    };
    Ok(RuleAuditCounts {
        passed,
        failed,
        skipped,
        total: next_total,
    })
}

/// Validates conservation and enforces minimum executed-coverage and pass-rate basis-point floors.
pub const fn validate_coverage_and_pass_floors(
    passed: u64,
    failed: u64,
    skipped: u64,
    total: u64,
    min_coverage_bps: u32,
    min_pass_bps: u32,
) -> Result<(u32, u32), RuleAuditBoundsError> {
    let counts = match validate_rule_audit_counts(passed, failed, skipped, total) {
        Ok(c) => c,
        Err(err) => return Err(err),
    };
    let coverage_bps = match counts.coverage_bps() {
        Ok(c) => c,
        Err(err) => return Err(err),
    };
    let cov_floor = clamp_bps(min_coverage_bps);
    if coverage_bps < cov_floor {
        return Err(RuleAuditBoundsError::CoverageBelowFloor {
            coverage_bps,
            floor_bps: cov_floor,
        });
    }
    let pass_bps = match counts.pass_rate_bps() {
        Ok(p) => p,
        Err(err) => return Err(err),
    };
    let pass_floor = clamp_bps(min_pass_bps);
    if pass_bps < pass_floor {
        return Err(RuleAuditBoundsError::PassRateBelowFloor {
            pass_bps,
            floor_bps: pass_floor,
        });
    }
    Ok((coverage_bps, pass_bps))
}

/// Validates a live [`FixtureSuiteReport`] against `MIN_REQUIRED_FIXTURES`,
/// internal fixture-list consistency, and full pass coverage.
pub fn validate_fixture_suite_coverage(
    report: &FixtureSuiteReport,
) -> Result<(u32, u32), RuleAuditBoundsError> {
    let total = u64::try_from(report.total_fixtures)
        .map_err(|_err| RuleAuditBoundsError::CounterOverflow)?;
    let passed = u64::try_from(report.passed_fixtures)
        .map_err(|_err| RuleAuditBoundsError::CounterOverflow)?;
    if total == 0 {
        return Err(RuleAuditBoundsError::ZeroTotalRules);
    }
    let actual_total = u64::try_from(report.fixtures.len())
        .map_err(|_err| RuleAuditBoundsError::CounterOverflow)?;
    let actual_passed = u64::try_from(report.fixtures.iter().filter(|f| f.passed).count())
        .map_err(|_err| RuleAuditBoundsError::CounterOverflow)?;
    if actual_total != total || actual_passed != passed {
        return Err(RuleAuditBoundsError::ConservationMismatch {
            passed: actual_passed,
            failed: actual_total.saturating_sub(actual_passed),
            skipped: 0,
            total,
        });
    }
    let min_req = u64::try_from(MIN_REQUIRED_FIXTURES)
        .map_err(|_err| RuleAuditBoundsError::CounterOverflow)?;
    if total < min_req {
        return Err(RuleAuditBoundsError::TotalBelowMinimum {
            total,
            minimum: min_req,
        });
    }
    if passed > total {
        return Err(RuleAuditBoundsError::ConservationMismatch {
            passed,
            failed: 0,
            skipped: 0,
            total,
        });
    }
    let failed = total - passed;
    let verified = validate_coverage_and_pass_floors(
        passed,
        failed,
        0,
        total,
        BPS_SCALE,
        DEFAULT_PASS_RATE_FLOOR_BPS,
    )?;
    if !report.all_passed {
        return Err(RuleAuditBoundsError::ConservationMismatch {
            passed,
            failed,
            skipped: 0,
            total,
        });
    }
    Ok(verified)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_rule_audit_conservation_and_zero_total_fail_closed() {
        let passed: u64 = kani::any();
        let failed: u64 = kani::any();
        let skipped: u64 = kani::any();
        let total: u64 = kani::any();

        let sum_opt = passed
            .checked_add(failed)
            .and_then(|e| e.checked_add(skipped));
        match validate_rule_audit_counts(passed, failed, skipped, total) {
            Ok(counts) => {
                assert!(counts.total > 0);
                assert!(counts.passed == passed);
                assert!(counts.failed == failed);
                assert!(counts.skipped == skipped);
                assert!(counts.total == total);
                assert!(sum_opt == Some(total));
                assert!(counts.is_conserved());
            }
            Err(RuleAuditBoundsError::ZeroTotalRules) => {
                assert!(total == 0);
            }
            Err(RuleAuditBoundsError::CounterOverflow) => {
                assert!(total > 0 && sum_opt.is_none());
            }
            Err(RuleAuditBoundsError::ConservationMismatch { .. }) => {
                assert!(total > 0 && sum_opt.is_some() && sum_opt != Some(total));
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_rule_audit_bps_coverage_bounds_and_partition() {
        let passed: u64 = kani::any();
        let failed: u64 = kani::any();
        let skipped: u64 = kani::any();

        assert!(ratio_bps_u128_pure(passed, 0) == Err(RuleAuditBoundsError::ZeroTotalRules));

        if let Some(total) = passed
            .checked_add(failed)
            .and_then(|e| e.checked_add(skipped))
        {
            if total > 0 {
                let counts = validate_rule_audit_counts(passed, failed, skipped, total).unwrap();
                let coverage = counts.coverage_bps().unwrap();
                let pass = counts.pass_rate_bps().unwrap();
                let skip = counts.skip_rate_bps().unwrap();

                assert!(coverage <= BPS_SCALE);
                assert!(pass <= BPS_SCALE);
                assert!(skip <= BPS_SCALE);
                assert!(pass <= coverage);
                assert!(coverage + skip <= BPS_SCALE);
                assert!(coverage + skip + 1 >= BPS_SCALE);
            }
        }
    }
}
