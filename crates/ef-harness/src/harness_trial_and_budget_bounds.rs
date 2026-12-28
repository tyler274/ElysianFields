//! Pure-integer trial count clamping, exact pass/fail/skip conservation, and
//! timeout budget bounds for headless agent harness execution.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::DEFAULT_MAX_FAILURE_ATTEMPTS;

/// Minimum allowed trial count in a harness batch.
pub const MIN_HARNESS_TRIALS: u32 = 1;
/// Hard ceiling on trial count in a harness batch.
pub const MAX_HARNESS_TRIALS: u32 = 10_000;
/// Minimum allowed timeout budget in milliseconds.
pub const MIN_TIMEOUT_BUDGET_MS: u64 = 100;
/// Hard ceiling on timeout budget in milliseconds (1 hour).
pub const MAX_TIMEOUT_BUDGET_MS: u64 = 3_600_000;
/// Default timeout budget in milliseconds.
pub const DEFAULT_TIMEOUT_BUDGET_MS: u64 = 30_000;
/// Default retry cap reused from crate root.
pub const DEFAULT_TRIAL_RETRY_CAP: u32 = DEFAULT_MAX_FAILURE_ATTEMPTS;
/// Number of unconditional Kani proof harnesses in this module.
pub const HARNESS_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Outcome recorded for a single harness trial execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialOutcomeKind {
    /// Trial passed all checks.
    Pass,
    /// Trial failed one or more checks.
    Fail,
    /// Trial was skipped by gate or precondition.
    Skip,
}

/// Errors emitted by fail-closed harness trial and timeout guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum HarnessBoundsError {
    /// Trial count fell outside `MIN_HARNESS_TRIALS..=MAX_HARNESS_TRIALS`.
    #[error("invalid trial count {count}; expected {MIN_HARNESS_TRIALS}..={MAX_HARNESS_TRIALS}")]
    InvalidTrialCount {
        /// Requested trial count.
        count: u32,
    },
    /// Timeout budget fell outside `MIN_TIMEOUT_BUDGET_MS..=MAX_TIMEOUT_BUDGET_MS`.
    #[error(
        "invalid timeout budget {timeout_ms}ms; expected {MIN_TIMEOUT_BUDGET_MS}..={MAX_TIMEOUT_BUDGET_MS}"
    )]
    InvalidTimeoutBudgetMs {
        /// Requested timeout budget in milliseconds.
        timeout_ms: u64,
    },
    /// All scheduled trials have already been recorded.
    #[error("trial budget exhausted: executed {executed} >= total {total}")]
    TrialBudgetExhausted {
        /// Executed trial count.
        executed: u32,
        /// Scheduled total trial count.
        total: u32,
    },
    /// Timeout budget has already been exhausted.
    #[error("timeout budget exhausted: elapsed {elapsed_ms}ms >= budget {timeout_ms}ms")]
    TimeoutBudgetExhausted {
        /// Elapsed milliseconds recorded.
        elapsed_ms: u64,
        /// Configured ceiling in milliseconds.
        timeout_ms: u64,
    },
}

/// Clamps `raw` trial count into `MIN_HARNESS_TRIALS..=clamp(cap, 1..=MAX_HARNESS_TRIALS)`.
#[must_use]
pub const fn clamp_trial_count_pure(raw: u32, cap: u32) -> u32 {
    let eff_cap = if cap < MIN_HARNESS_TRIALS {
        MIN_HARNESS_TRIALS
    } else if cap > MAX_HARNESS_TRIALS {
        MAX_HARNESS_TRIALS
    } else {
        cap
    };
    if raw < MIN_HARNESS_TRIALS {
        MIN_HARNESS_TRIALS
    } else if raw > eff_cap {
        eff_cap
    } else {
        raw
    }
}

/// Clamps `raw` timeout budget into `MIN_TIMEOUT_BUDGET_MS..=MAX_TIMEOUT_BUDGET_MS`.
#[must_use]
pub const fn clamp_timeout_budget_ms_pure(raw: u64) -> u64 {
    if raw < MIN_TIMEOUT_BUDGET_MS {
        MIN_TIMEOUT_BUDGET_MS
    } else if raw > MAX_TIMEOUT_BUDGET_MS {
        MAX_TIMEOUT_BUDGET_MS
    } else {
        raw
    }
}

/// Pure pass/fail/skip accounting step preserving `pass + fail + skip == executed <= total`.
///
/// Returns `(new_passed, new_failed, new_skipped, recorded)`.
#[must_use]
pub const fn step_trial_accounting_pure(
    passed: u32,
    failed: u32,
    skipped: u32,
    total: u32,
    outcome: TrialOutcomeKind,
) -> (u32, u32, u32, bool) {
    let executed = (passed as u64) + (failed as u64) + (skipped as u64);
    if executed >= (total as u64) {
        return (passed, failed, skipped, false);
    }
    match outcome {
        TrialOutcomeKind::Pass => (passed + 1, failed, skipped, true),
        TrialOutcomeKind::Fail => (passed, failed + 1, skipped, true),
        TrialOutcomeKind::Skip => (passed, failed, skipped + 1, true),
    }
}

/// Pure saturating timeout budget decrement preserving `new_elapsed + remaining == timeout_ms`.
///
/// Returns `(new_elapsed_ms, remaining_ms, expired)`.
#[must_use]
pub const fn tick_timeout_budget_pure(
    elapsed_ms: u64,
    timeout_ms: u64,
    delta_ms: u64,
) -> (u64, u64, bool) {
    let eff_elapsed = if elapsed_ms < timeout_ms {
        elapsed_ms
    } else {
        timeout_ms
    };
    let headroom = timeout_ms - eff_elapsed;
    let consumed = if delta_ms < headroom {
        delta_ms
    } else {
        headroom
    };
    let new_elapsed = eff_elapsed + consumed;
    let remaining = timeout_ms - new_elapsed;
    (new_elapsed, remaining, remaining == 0)
}

/// Bounded harness batch accounting for trials and timeout milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HarnessTrialAccounting {
    total_trials: u32,
    passed: u32,
    failed: u32,
    skipped: u32,
    timeout_ms: u64,
    elapsed_ms: u64,
}

impl HarnessTrialAccounting {
    /// Creates a validated accounting tracker for `total_trials` and `timeout_ms`.
    ///
    /// # Errors
    /// Fails closed if `total_trials` or `timeout_ms` falls outside safe bounds.
    pub const fn new(total_trials: u32, timeout_ms: u64) -> Result<Self, HarnessBoundsError> {
        if total_trials < MIN_HARNESS_TRIALS || total_trials > MAX_HARNESS_TRIALS {
            return Err(HarnessBoundsError::InvalidTrialCount {
                count: total_trials,
            });
        }
        if timeout_ms < MIN_TIMEOUT_BUDGET_MS || timeout_ms > MAX_TIMEOUT_BUDGET_MS {
            return Err(HarnessBoundsError::InvalidTimeoutBudgetMs { timeout_ms });
        }
        Ok(Self {
            total_trials,
            passed: 0,
            failed: 0,
            skipped: 0,
            timeout_ms,
            elapsed_ms: 0,
        })
    }

    /// Scheduled trial count.
    #[must_use]
    pub const fn total_trials(self) -> u32 {
        self.total_trials
    }

    /// Passed trials recorded.
    #[must_use]
    pub const fn passed(self) -> u32 {
        self.passed
    }

    /// Failed trials recorded.
    #[must_use]
    pub const fn failed(self) -> u32 {
        self.failed
    }

    /// Skipped trials recorded.
    #[must_use]
    pub const fn skipped(self) -> u32 {
        self.skipped
    }

    /// Total executed trials (`passed + failed + skipped`).
    #[must_use]
    pub const fn executed(self) -> u64 {
        (self.passed as u64) + (self.failed as u64) + (self.skipped as u64)
    }

    /// Remaining scheduled trials.
    #[must_use]
    pub const fn remaining_trials(self) -> u32 {
        let exec = self.executed();
        let total = self.total_trials as u64;
        if exec >= total {
            0
        } else {
            (total - exec) as u32
        }
    }

    /// Configured timeout ceiling in milliseconds.
    #[must_use]
    pub const fn timeout_ms(self) -> u64 {
        self.timeout_ms
    }

    /// Cumulative elapsed milliseconds recorded.
    #[must_use]
    pub const fn elapsed_ms(self) -> u64 {
        self.elapsed_ms
    }

    /// Remaining milliseconds before timeout expiry.
    #[must_use]
    pub const fn remaining_ms(self) -> u64 {
        self.timeout_ms.saturating_sub(self.elapsed_ms)
    }

    /// Verifies `pass + fail + skip == executed <= total_trials` and `elapsed_ms <= timeout_ms`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.executed() <= (self.total_trials as u64) && self.elapsed_ms <= self.timeout_ms
    }

    /// Records a single trial outcome and duration fail-closed.
    ///
    /// # Errors
    /// Returns [`HarnessBoundsError::TimeoutBudgetExhausted`] or
    /// [`HarnessBoundsError::TrialBudgetExhausted`].
    pub fn record_trial(
        &mut self,
        outcome: TrialOutcomeKind,
        duration_ms: u64,
    ) -> Result<(), HarnessBoundsError> {
        if self.elapsed_ms >= self.timeout_ms {
            return Err(HarnessBoundsError::TimeoutBudgetExhausted {
                elapsed_ms: self.elapsed_ms,
                timeout_ms: self.timeout_ms,
            });
        }
        let (np, nf, ns, ok) = step_trial_accounting_pure(
            self.passed,
            self.failed,
            self.skipped,
            self.total_trials,
            outcome,
        );
        if !ok {
            return Err(HarnessBoundsError::TrialBudgetExhausted {
                executed: u32::try_from(self.executed()).unwrap_or(u32::MAX),
                total: self.total_trials,
            });
        }
        let (new_elapsed, _rem, _expired) =
            tick_timeout_budget_pure(self.elapsed_ms, self.timeout_ms, duration_ms);
        self.passed = np;
        self.failed = nf;
        self.skipped = ns;
        self.elapsed_ms = new_elapsed;
        Ok(())
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_trial_count_clamp_and_exact_conservation() {
        let raw: u32 = kani::any();
        let cap: u32 = kani::any();
        let clamped = clamp_trial_count_pure(raw, cap);
        let eff_cap = clamp_trial_count_pure(cap, MAX_HARNESS_TRIALS);
        assert!((MIN_HARNESS_TRIALS..=MAX_HARNESS_TRIALS).contains(&clamped));
        assert!(clamped <= eff_cap);

        let passed: u32 = kani::any();
        let failed: u32 = kani::any();
        let skipped: u32 = kani::any();
        let total: u32 = kani::any();
        let outcome_tag: u8 = kani::any();
        let outcome = match outcome_tag % 3 {
            0 => TrialOutcomeKind::Pass,
            1 => TrialOutcomeKind::Fail,
            _ => TrialOutcomeKind::Skip,
        };
        let executed_before = (passed as u64) + (failed as u64) + (skipped as u64);
        let (np, nf, ns, ok) = step_trial_accounting_pure(passed, failed, skipped, total, outcome);
        let executed_after = (np as u64) + (nf as u64) + (ns as u64);
        if ok {
            assert!(executed_after == executed_before + 1);
            assert!(executed_after <= (total as u64));
        } else {
            assert!(np == passed && nf == failed && ns == skipped);
            assert!(executed_before >= (total as u64));
        }
    }

    #[kani::proof]
    fn kani_timeout_budget_clamp_and_monotonic_conservation() {
        let raw_timeout: u64 = kani::any();
        let clamped_timeout = clamp_timeout_budget_ms_pure(raw_timeout);
        assert!((MIN_TIMEOUT_BUDGET_MS..=MAX_TIMEOUT_BUDGET_MS).contains(&clamped_timeout));

        let elapsed: u64 = kani::any();
        let timeout: u64 = kani::any();
        let delta: u64 = kani::any();
        let eff_elapsed = if elapsed < timeout { elapsed } else { timeout };
        let (new_elapsed, remaining, expired) = tick_timeout_budget_pure(elapsed, timeout, delta);
        assert!(new_elapsed <= timeout);
        assert!(new_elapsed >= eff_elapsed);
        assert!(new_elapsed.checked_add(remaining) == Some(timeout));
        assert!(expired == (remaining == 0));
    }
}
