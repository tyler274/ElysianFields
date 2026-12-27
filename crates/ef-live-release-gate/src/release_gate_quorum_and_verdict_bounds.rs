//! Fail-closed release gate quorum checking (`required_passed == required_total`,
//! zero skipped/failed mandatory gates), exact `pass + fail + skip`
//! conservation, and monotonic verdict downgrade (`Pass -> Hold -> Reject`).

use crate::gate::ReleaseDecision;
use crate::thresholds::DEFAULT_MAX_PROOF_ESCAPES;

/// Number of unconditional Kani proof harnesses in this module.
pub const RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Ordered release gate verdict supporting monotonic downgrade only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GateVerdict {
    /// All mandatory checks passed with zero proof escapes.
    Pass,
    /// Release held pending missing or skipped mandatory checks.
    Hold,
    /// Release rejected due to failure, unconserved counts, or proof escapes.
    Reject,
}

impl GateVerdict {
    /// Numeric severity rank (`Pass = 0`, `Hold = 1`, `Reject = 2`).
    #[must_use]
    pub const fn severity_rank(self) -> u8 {
        match self {
            Self::Pass => 0,
            Self::Hold => 1,
            Self::Reject => 2,
        }
    }

    /// Maps a crate [`ReleaseDecision`] into its corresponding [`GateVerdict`].
    #[must_use]
    pub const fn from_release_decision(decision: &ReleaseDecision) -> Self {
        match decision {
            ReleaseDecision::Approved => Self::Pass,
            ReleaseDecision::Blocked { .. } => Self::Reject,
        }
    }
}

/// Outcome recorded for one evaluated gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateOutcome {
    /// Gate passed.
    Pass,
    /// Gate failed.
    Fail,
    /// Gate was skipped.
    Skip,
}

/// Errors returned by bounded release-gate accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseGateBoundsError {
    /// Incrementing an accounting counter would overflow `u32::MAX`.
    CounterOverflow,
}

/// Exact disposition and mandatory-quorum counters for a release gate run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReleaseGateAccounting {
    /// Total passed gates (mandatory + advisory).
    pub pass: u32,
    /// Total failed gates (mandatory + advisory).
    pub fail: u32,
    /// Total skipped gates (mandatory + advisory).
    pub skip: u32,
    /// Total mandatory gates registered.
    pub required_total: u32,
    /// Passed mandatory gates.
    pub required_passed: u32,
    /// Failed mandatory gates.
    pub required_failed: u32,
    /// Skipped mandatory gates.
    pub required_skipped: u32,
}

impl ReleaseGateAccounting {
    /// Exact sum across `pass`, `fail`, and `skip`.
    #[must_use]
    pub const fn total_gates(self) -> u64 {
        (self.pass as u64) + (self.fail as u64) + (self.skip as u64)
    }

    /// Returns `true` when `pass + fail + skip == submitted`.
    #[must_use]
    pub const fn is_conserved(self, submitted: u64) -> bool {
        self.total_gates() == submitted
    }

    /// Returns `true` when mandatory pass/fail/skip counts sum exactly to
    /// `required_total`.
    #[must_use]
    pub const fn is_mandatory_conserved(self) -> bool {
        (self.required_passed as u64)
            + (self.required_failed as u64)
            + (self.required_skipped as u64)
            == (self.required_total as u64)
    }

    /// Records one gate outcome with checked arithmetic, failing closed on
    /// `u32::MAX` overflow.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseGateBoundsError::CounterOverflow`] if any target
    /// counter is already at `u32::MAX`.
    pub const fn step_checked(
        mut self,
        outcome: GateOutcome,
        mandatory: bool,
    ) -> Result<Self, ReleaseGateBoundsError> {
        let total_slot = match outcome {
            GateOutcome::Pass => &mut self.pass,
            GateOutcome::Fail => &mut self.fail,
            GateOutcome::Skip => &mut self.skip,
        };
        let Some(next_total) = total_slot.checked_add(1) else {
            return Err(ReleaseGateBoundsError::CounterOverflow);
        };
        *total_slot = next_total;

        if mandatory {
            let Some(next_req_total) = self.required_total.checked_add(1) else {
                return Err(ReleaseGateBoundsError::CounterOverflow);
            };
            self.required_total = next_req_total;

            let req_slot = match outcome {
                GateOutcome::Pass => &mut self.required_passed,
                GateOutcome::Fail => &mut self.required_failed,
                GateOutcome::Skip => &mut self.required_skipped,
            };
            let Some(next_req_slot) = req_slot.checked_add(1) else {
                return Err(ReleaseGateBoundsError::CounterOverflow);
            };
            *req_slot = next_req_slot;
        }
        Ok(self)
    }
}

/// Monotonic verdict downgrade combinator (`Pass -> Hold -> Reject`).
/// Never upgrades an existing verdict.
#[must_use]
pub const fn downgrade_pure(current: GateVerdict, incoming: GateVerdict) -> GateVerdict {
    if incoming.severity_rank() > current.severity_rank() {
        incoming
    } else {
        current
    }
}

/// Evaluates mandatory release-gate quorum fail-closed.
///
/// Returns `(true, GateVerdict::Pass)` strictly when:
/// - `required_total > 0`
/// - `required_passed == required_total`
/// - `required_failed == 0`
/// - `required_skipped == 0`
/// - `proof_escapes <= DEFAULT_MAX_PROOF_ESCAPES`
#[must_use]
pub const fn evaluate_quorum_pure(
    required_total: u32,
    required_passed: u32,
    required_failed: u32,
    required_skipped: u32,
    proof_escapes: u64,
) -> (bool, GateVerdict) {
    if required_total == 0 {
        return (false, GateVerdict::Hold);
    }
    let req_sum = (required_passed as u64) + (required_failed as u64) + (required_skipped as u64);
    if req_sum != (required_total as u64)
        || required_failed > 0
        || proof_escapes > (DEFAULT_MAX_PROOF_ESCAPES as u64)
    {
        return (false, GateVerdict::Reject);
    }
    if required_skipped > 0 || required_passed < required_total {
        return (false, GateVerdict::Hold);
    }
    (true, GateVerdict::Pass)
}

/// Combines an existing verdict with a quorum evaluation monotonically.
#[must_use]
pub const fn combine_quorum_with_verdict(
    current: GateVerdict,
    acct: ReleaseGateAccounting,
    proof_escapes: u64,
) -> GateVerdict {
    let (_, quorum_verdict) = evaluate_quorum_pure(
        acct.required_total,
        acct.required_passed,
        acct.required_failed,
        acct.required_skipped,
        proof_escapes,
    );
    downgrade_pure(current, quorum_verdict)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_quorum_fail_closed_and_verdict_downgrade_monotonic() {
        let a_tag: u8 = kani::any();
        let b_tag: u8 = kani::any();
        let a = match a_tag % 3 {
            0 => GateVerdict::Pass,
            1 => GateVerdict::Hold,
            _ => GateVerdict::Reject,
        };
        let b = match b_tag % 3 {
            0 => GateVerdict::Pass,
            1 => GateVerdict::Hold,
            _ => GateVerdict::Reject,
        };
        let ab = downgrade_pure(a, b);
        let ba = downgrade_pure(b, a);
        assert_eq!(ab, ba);
        assert!(ab.severity_rank() >= a.severity_rank());
        assert!(ab.severity_rank() >= b.severity_rank());
        assert_eq!(downgrade_pure(ab, ab), ab);

        let required_total: u32 = kani::any();
        let required_passed: u32 = kani::any();
        let required_failed: u32 = kani::any();
        let required_skipped: u32 = kani::any();
        let proof_escapes: u64 = kani::any();

        let (ok, verdict) = evaluate_quorum_pure(
            required_total,
            required_passed,
            required_failed,
            required_skipped,
            proof_escapes,
        );
        let expected_ok = required_total > 0
            && required_passed == required_total
            && required_failed == 0
            && required_skipped == 0
            && proof_escapes <= (DEFAULT_MAX_PROOF_ESCAPES as u64);
        assert_eq!(ok, expected_ok);
        if ok {
            assert_eq!(verdict, GateVerdict::Pass);
        } else {
            assert!(verdict != GateVerdict::Pass);
        }
    }

    #[kani::proof]
    fn kani_release_gate_accounting_exact_conservation() {
        let acct = ReleaseGateAccounting {
            pass: kani::any(),
            fail: kani::any(),
            skip: kani::any(),
            required_total: kani::any(),
            required_passed: kani::any(),
            required_failed: kani::any(),
            required_skipped: kani::any(),
        };
        let outcome_tag: u8 = kani::any();
        let mandatory: bool = kani::any();
        let outcome = match outcome_tag % 3 {
            0 => GateOutcome::Pass,
            1 => GateOutcome::Fail,
            _ => GateOutcome::Skip,
        };
        let was_mand_conserved = acct.is_mandatory_conserved();

        match acct.step_checked(outcome, mandatory) {
            Ok(next) => {
                assert_eq!(next.total_gates(), acct.total_gates() + 1);
                if mandatory {
                    assert_eq!(next.required_total, acct.required_total + 1);
                    if was_mand_conserved {
                        assert!(next.is_mandatory_conserved());
                    }
                } else {
                    assert_eq!(next.required_total, acct.required_total);
                    assert_eq!(next.required_passed, acct.required_passed);
                    assert_eq!(next.required_failed, acct.required_failed);
                    assert_eq!(next.required_skipped, acct.required_skipped);
                }
            }
            Err(ReleaseGateBoundsError::CounterOverflow) => {
                let any_max = match outcome {
                    GateOutcome::Pass => {
                        acct.pass == u32::MAX
                            || (mandatory
                                && (acct.required_total == u32::MAX
                                    || acct.required_passed == u32::MAX))
                    }
                    GateOutcome::Fail => {
                        acct.fail == u32::MAX
                            || (mandatory
                                && (acct.required_total == u32::MAX
                                    || acct.required_failed == u32::MAX))
                    }
                    GateOutcome::Skip => {
                        acct.skip == u32::MAX
                            || (mandatory
                                && (acct.required_total == u32::MAX
                                    || acct.required_skipped == u32::MAX))
                    }
                };
                assert!(any_max);
            }
        }
    }
}
