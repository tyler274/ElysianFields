//! Pure-integer scenario step-count clamping (`1..=cap`), exact assertion
//! conservation (`passed + failed == executed`), and strict monotonic
//! step-index validation for `ef-mtg-scenario-dsl`.

use crate::loop_guard::DEFAULT_LOOP_WINDOW;

/// Minimum allowed scenario step count ceiling.
pub const MIN_SCENARIO_STEPS: u32 = 1;

/// Maximum allowed scenario step count ceiling.
pub const MAX_SCENARIO_STEPS: u32 = 4_096;

/// Default scenario step cap aligned with [`DEFAULT_LOOP_WINDOW`].
#[allow(clippy::cast_possible_truncation)]
pub const DEFAULT_SCENARIO_STEP_CAP: u32 = DEFAULT_LOOP_WINDOW as u32;

/// Number of unconditional Kani proof harnesses in this module.
pub const SCENARIO_DSL_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded scenario step and assertion checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioBoundsError {
    /// Candidate step index did not strictly exceed the previous step index.
    NonMonotonicStepIndex {
        /// Prior step index.
        prev: u32,
        /// Rejected candidate step index (`<= prev`).
        candidate: u32,
    },
    /// Candidate step index reached or exceeded the effective step cap.
    StepCapExhausted {
        /// Rejected 0-based step index.
        step_index: u32,
        /// Effective clamped step cap.
        cap: u32,
    },
    /// Assertion counts violated `passed + failed == executed`.
    AssertionCountMismatch {
        /// Passed assertion count.
        passed: u32,
        /// Failed assertion count.
        failed: u32,
        /// Declared executed assertion count.
        executed: u32,
    },
    /// Incrementing an assertion counter would overflow `u32::MAX`.
    CounterOverflow,
}

/// Outcome of a single executed scenario assertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssertionOutcome {
    /// Assertion succeeded.
    Passed,
    /// Assertion failed.
    Failed,
}

/// Exact conservation ledger for executed scenario assertions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AssertionLedger {
    /// Assertions that passed.
    pub passed: u32,
    /// Assertions that failed.
    pub failed: u32,
    /// Total assertions executed.
    pub executed: u32,
}

impl AssertionLedger {
    /// Returns `true` when `passed + failed == executed`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        (self.passed as u64) + (self.failed as u64) == (self.executed as u64)
    }

    /// Validates `passed + failed == executed`, returning `executed` on success.
    ///
    /// # Errors
    ///
    /// Returns [`ScenarioBoundsError::AssertionCountMismatch`] when unconserved.
    pub const fn validate_conservation(self) -> Result<u32, ScenarioBoundsError> {
        if self.is_conserved() {
            Ok(self.executed)
        } else {
            Err(ScenarioBoundsError::AssertionCountMismatch {
                passed: self.passed,
                failed: self.failed,
                executed: self.executed,
            })
        }
    }

    /// Records one assertion outcome while conserving
    /// `passed + failed == executed`.
    ///
    /// # Errors
    ///
    /// Returns [`ScenarioBoundsError::AssertionCountMismatch`] if the starting
    /// ledger is unconserved, or [`ScenarioBoundsError::CounterOverflow`] if
    /// incrementing would exceed `u32::MAX`.
    pub const fn record_checked(
        mut self,
        outcome: AssertionOutcome,
    ) -> Result<Self, ScenarioBoundsError> {
        if !self.is_conserved() {
            return Err(ScenarioBoundsError::AssertionCountMismatch {
                passed: self.passed,
                failed: self.failed,
                executed: self.executed,
            });
        }
        let Some(next_exec) = self.executed.checked_add(1) else {
            return Err(ScenarioBoundsError::CounterOverflow);
        };
        let slot = match outcome {
            AssertionOutcome::Passed => &mut self.passed,
            AssertionOutcome::Failed => &mut self.failed,
        };
        let Some(next_slot) = slot.checked_add(1) else {
            return Err(ScenarioBoundsError::CounterOverflow);
        };
        *slot = next_slot;
        self.executed = next_exec;
        Ok(self)
    }
}

/// Clamps a requested scenario step cap into
/// `[MIN_SCENARIO_STEPS, MAX_SCENARIO_STEPS]`.
#[must_use]
pub const fn clamp_scenario_step_cap_pure(requested_cap: u32) -> u32 {
    if requested_cap < MIN_SCENARIO_STEPS {
        MIN_SCENARIO_STEPS
    } else if requested_cap > MAX_SCENARIO_STEPS {
        MAX_SCENARIO_STEPS
    } else {
        requested_cap
    }
}

/// Validates that a 0-based `candidate` step index lies within `0..eff_cap`
/// and strictly advances past `prev`.
///
/// # Errors
///
/// Returns [`ScenarioBoundsError::StepCapExhausted`] if `candidate >= eff_cap`
/// or [`ScenarioBoundsError::NonMonotonicStepIndex`] if `prev` is `Some(p)`
/// and `candidate <= p`.
pub const fn validate_monotonic_step_index_pure(
    prev: Option<u32>,
    candidate: u32,
    raw_cap: u32,
) -> Result<u32, ScenarioBoundsError> {
    let eff_cap = clamp_scenario_step_cap_pure(raw_cap);
    if candidate >= eff_cap {
        return Err(ScenarioBoundsError::StepCapExhausted {
            step_index: candidate,
            cap: eff_cap,
        });
    }
    if let Some(p) = prev
        && candidate <= p
    {
        return Err(ScenarioBoundsError::NonMonotonicStepIndex { prev: p, candidate });
    }
    Ok(candidate)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_scenario_step_cap_and_monotonic_index() {
        let has_prev: bool = kani::any();
        let prev_val: u32 = kani::any();
        let candidate: u32 = kani::any();
        let raw_cap: u32 = kani::any();
        let prev = if has_prev { Some(prev_val) } else { None };

        let eff_cap = clamp_scenario_step_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_SCENARIO_STEPS);
        assert!(eff_cap <= MAX_SCENARIO_STEPS);
        assert_eq!(clamp_scenario_step_cap_pure(eff_cap), eff_cap);

        match validate_monotonic_step_index_pure(prev, candidate, raw_cap) {
            Ok(out) => {
                assert_eq!(out, candidate);
                assert!(candidate < eff_cap);
                if has_prev {
                    assert!(candidate > prev_val);
                }
            }
            Err(ScenarioBoundsError::StepCapExhausted { step_index, cap }) => {
                assert_eq!(step_index, candidate);
                assert_eq!(cap, eff_cap);
                assert!(candidate >= eff_cap);
            }
            Err(ScenarioBoundsError::NonMonotonicStepIndex {
                prev: err_p,
                candidate: err_c,
            }) => {
                assert!(has_prev);
                assert_eq!(err_p, prev_val);
                assert_eq!(err_c, candidate);
                assert!(candidate < eff_cap);
                assert!(candidate <= prev_val);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_assertion_ledger_exact_conservation() {
        let ledger = AssertionLedger {
            passed: kani::any(),
            failed: kani::any(),
            executed: kani::any(),
        };
        let outcome = if kani::any::<bool>() {
            AssertionOutcome::Passed
        } else {
            AssertionOutcome::Failed
        };
        let was_conserved = ledger.is_conserved();

        match ledger.record_checked(outcome) {
            Ok(next) => {
                assert!(was_conserved);
                assert!(next.is_conserved());
                assert_eq!(next.executed, ledger.executed + 1);
                match outcome {
                    AssertionOutcome::Passed => {
                        assert_eq!(next.passed, ledger.passed + 1);
                        assert_eq!(next.failed, ledger.failed);
                    }
                    AssertionOutcome::Failed => {
                        assert_eq!(next.passed, ledger.passed);
                        assert_eq!(next.failed, ledger.failed + 1);
                    }
                }
            }
            Err(ScenarioBoundsError::AssertionCountMismatch { .. }) => {
                assert!(!was_conserved);
            }
            Err(ScenarioBoundsError::CounterOverflow) => {
                assert!(was_conserved);
                let bucket_max = match outcome {
                    AssertionOutcome::Passed => ledger.passed == u32::MAX,
                    AssertionOutcome::Failed => ledger.failed == u32::MAX,
                };
                assert!(ledger.executed == u32::MAX || bucket_max);
            }
            Err(_) => unreachable!(),
        }
    }
}
