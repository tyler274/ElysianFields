//! Pure-integer E2E scenario step-cap clamping (`1..=MAX_E2E_STEPS`), strict
//! monotonic step progression, and exact pass/fail/skip assertion conservation
//! (`passed + failed + skipped == total`) for `ef-arena-gui-e2e`.

/// Minimum allowed E2E scenario step cap.
pub const MIN_E2E_STEPS: u32 = 1;

/// Maximum allowed E2E scenario step cap.
pub const MAX_E2E_STEPS: u32 = 2_048;

/// Default E2E scenario step cap when unspecified.
pub const DEFAULT_E2E_STEP_CAP: u32 = 128;

/// Number of unconditional Kani proof harnesses in this module.
pub const E2E_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded E2E step or assertion checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum E2eBoundsError {
    /// Candidate step index did not strictly exceed the previous step.
    NonMonotonicStep {
        /// Prior step index.
        prev: u32,
        /// Rejected candidate step index (`<= prev`).
        next: u32,
    },
    /// Step index reached or exceeded the effective clamped cap.
    StepCapExhausted {
        /// Rejected 0-based step index.
        step: u32,
        /// Effective clamped cap.
        cap: u32,
    },
    /// Assertion counters violated `passed + failed + skipped == total`.
    AssertionConservationMismatch {
        /// Exact `u128` sum across passed, failed, and skipped.
        sum: u128,
        /// Declared total assertion count.
        total: u64,
    },
    /// Incrementing an assertion counter would overflow `u64::MAX`.
    CounterOverflow,
}

/// Outcome of a single executed E2E assertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum E2eAssertionOutcome {
    /// Assertion passed.
    Passed,
    /// Assertion failed.
    Failed,
    /// Assertion was skipped.
    Skipped,
}

/// Exact conservation ledger for E2E assertions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct E2eAssertionAccounting {
    /// Passed assertion count.
    pub passed: u64,
    /// Failed assertion count.
    pub failed: u64,
    /// Skipped assertion count.
    pub skipped: u64,
    /// Declared total assertion count.
    pub total: u64,
}

impl E2eAssertionAccounting {
    /// Exact `u128` sum across `passed`, `failed`, and `skipped`.
    #[must_use]
    pub const fn sum_u128(self) -> u128 {
        (self.passed as u128) + (self.failed as u128) + (self.skipped as u128)
    }

    /// Returns `true` when `passed + failed + skipped == total`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.sum_u128() == (self.total as u128)
    }

    /// Validates `passed + failed + skipped == total`, returning `total`.
    ///
    /// # Errors
    ///
    /// Returns [`E2eBoundsError::AssertionConservationMismatch`] when counts
    /// fail to reconcile.
    pub const fn validate_conservation_pure(self) -> Result<u64, E2eBoundsError> {
        let sum = self.sum_u128();
        if sum == (self.total as u128) {
            Ok(self.total)
        } else {
            Err(E2eBoundsError::AssertionConservationMismatch {
                sum,
                total: self.total,
            })
        }
    }

    /// Records one assertion outcome while conserving
    /// `passed + failed + skipped == total`.
    ///
    /// # Errors
    ///
    /// Returns [`E2eBoundsError::AssertionConservationMismatch`] on unconserved
    /// input or [`E2eBoundsError::CounterOverflow`] on `u64::MAX` overflow.
    pub const fn record_checked(
        mut self,
        outcome: E2eAssertionOutcome,
    ) -> Result<Self, E2eBoundsError> {
        if !self.is_conserved() {
            return Err(E2eBoundsError::AssertionConservationMismatch {
                sum: self.sum_u128(),
                total: self.total,
            });
        }
        let Some(next_total) = self.total.checked_add(1) else {
            return Err(E2eBoundsError::CounterOverflow);
        };
        let slot = match outcome {
            E2eAssertionOutcome::Passed => &mut self.passed,
            E2eAssertionOutcome::Failed => &mut self.failed,
            E2eAssertionOutcome::Skipped => &mut self.skipped,
        };
        let Some(next_slot) = slot.checked_add(1) else {
            return Err(E2eBoundsError::CounterOverflow);
        };
        *slot = next_slot;
        self.total = next_total;
        Ok(self)
    }
}

/// Clamps an E2E scenario step cap into `[MIN_E2E_STEPS, MAX_E2E_STEPS]`.
#[must_use]
pub const fn clamp_e2e_step_cap_pure(raw_cap: u32) -> u32 {
    if raw_cap < MIN_E2E_STEPS {
        MIN_E2E_STEPS
    } else if raw_cap > MAX_E2E_STEPS {
        MAX_E2E_STEPS
    } else {
        raw_cap
    }
}

/// Validates strict monotonic E2E step progression within `0..eff_cap`.
///
/// # Errors
///
/// Returns [`E2eBoundsError::StepCapExhausted`] if `next >= eff_cap` or
/// [`E2eBoundsError::NonMonotonicStep`] if `prev` is `Some(p)` and `next <= p`.
pub const fn advance_e2e_step_pure(
    prev: Option<u32>,
    next: u32,
    raw_cap: u32,
) -> Result<u32, E2eBoundsError> {
    let eff_cap = clamp_e2e_step_cap_pure(raw_cap);
    if next >= eff_cap {
        return Err(E2eBoundsError::StepCapExhausted {
            step: next,
            cap: eff_cap,
        });
    }
    if let Some(p) = prev
        && next <= p
    {
        return Err(E2eBoundsError::NonMonotonicStep { prev: p, next });
    }
    Ok(next)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_e2e_step_cap_and_monotonic_progression() {
        let has_prev: bool = kani::any();
        let prev_val: u32 = kani::any();
        let next: u32 = kani::any();
        let raw_cap: u32 = kani::any();
        let prev = if has_prev { Some(prev_val) } else { None };

        let eff_cap = clamp_e2e_step_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_E2E_STEPS);
        assert!(eff_cap <= MAX_E2E_STEPS);
        assert_eq!(clamp_e2e_step_cap_pure(eff_cap), eff_cap);

        match advance_e2e_step_pure(prev, next, raw_cap) {
            Ok(out) => {
                assert_eq!(out, next);
                assert!(next < eff_cap);
                if has_prev {
                    assert!(next > prev_val);
                }
            }
            Err(E2eBoundsError::StepCapExhausted { step, cap }) => {
                assert_eq!(step, next);
                assert_eq!(cap, eff_cap);
                assert!(next >= eff_cap);
            }
            Err(E2eBoundsError::NonMonotonicStep {
                prev: err_p,
                next: err_n,
            }) => {
                assert!(has_prev);
                assert_eq!(err_p, prev_val);
                assert_eq!(err_n, next);
                assert!(next < eff_cap);
                assert!(next <= prev_val);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_e2e_assertion_exact_conservation() {
        let acct = E2eAssertionAccounting {
            passed: kani::any(),
            failed: kani::any(),
            skipped: kani::any(),
            total: kani::any(),
        };
        let tag: u8 = kani::any();
        let outcome = match tag % 3 {
            0 => E2eAssertionOutcome::Passed,
            1 => E2eAssertionOutcome::Failed,
            _ => E2eAssertionOutcome::Skipped,
        };
        let was_conserved = acct.is_conserved();

        match acct.record_checked(outcome) {
            Ok(next) => {
                assert!(was_conserved);
                assert!(next.is_conserved());
                assert_eq!(next.total, acct.total + 1);
                match outcome {
                    E2eAssertionOutcome::Passed => {
                        assert_eq!(next.passed, acct.passed + 1);
                        assert_eq!(next.failed, acct.failed);
                        assert_eq!(next.skipped, acct.skipped);
                    }
                    E2eAssertionOutcome::Failed => {
                        assert_eq!(next.passed, acct.passed);
                        assert_eq!(next.failed, acct.failed + 1);
                        assert_eq!(next.skipped, acct.skipped);
                    }
                    E2eAssertionOutcome::Skipped => {
                        assert_eq!(next.passed, acct.passed);
                        assert_eq!(next.failed, acct.failed);
                        assert_eq!(next.skipped, acct.skipped + 1);
                    }
                }
            }
            Err(E2eBoundsError::AssertionConservationMismatch { .. }) => {
                assert!(!was_conserved);
            }
            Err(E2eBoundsError::CounterOverflow) => {
                assert!(was_conserved);
                let bucket_max = match outcome {
                    E2eAssertionOutcome::Passed => acct.passed == u64::MAX,
                    E2eAssertionOutcome::Failed => acct.failed == u64::MAX,
                    E2eAssertionOutcome::Skipped => acct.skipped == u64::MAX,
                };
                assert!(acct.total == u64::MAX || bucket_max);
            }
            Err(_) => unreachable!(),
        }
    }
}
