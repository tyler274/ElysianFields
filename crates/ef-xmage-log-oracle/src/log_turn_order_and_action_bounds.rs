//! Pure-integer monotonic turn-number validation, bounded per-turn action caps,
//! and exact parsed/ignored/error action conservation for XMage and text game
//! log differential oracles.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Hard maximum turn number accepted by bounded log-oracle validation.
pub const MAX_LOG_TURN_CAP: u32 = 500;

/// Default turn ceiling for standard Commander and Constructed log audits.
pub const DEFAULT_LOG_TURN_CAP: u32 = 100;

/// Hard maximum actions permitted within a single logged turn.
pub const MAX_ACTIONS_PER_TURN_CAP: u32 = 512;

/// Default per-turn action ceiling for bounded log parsing.
pub const DEFAULT_ACTIONS_PER_TURN_CAP: u32 = 64;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const XMAGE_LOG_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by log turn-order and action-budget checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogBoundsError {
    /// Observed turn number moved backward (`next_turn < prev_turn`).
    TurnOrderRegression { prev_turn: u32, next_turn: u32 },
    /// Observed turn number exceeded the effective clamped ceiling.
    TurnCapExceeded { turn: u32, cap: u32 },
    /// Action count within a turn exceeded the effective clamped ceiling.
    TurnActionCapExceeded { actions: u32, cap: u32 },
    /// Recording another action overflowed a `u32` counter.
    CounterOverflow,
    /// `parsed + ignored + error` overflowed `u32` or did not equal `total`.
    ActionConservationMismatch {
        parsed: u32,
        ignored: u32,
        error: u32,
        total: u32,
    },
}

/// Classification outcome for a single logged game action line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogActionOutcome {
    /// Action line was parsed into structured trace state.
    Parsed,
    /// Action line was intentionally ignored (comment or flavor line).
    Ignored,
    /// Action line failed syntax or semantic parsing.
    Error,
}

/// Exact integer accounting across parsed, ignored, and error log actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogActionAccounting {
    /// Actions parsed cleanly into trace events.
    pub parsed: u32,
    /// Non-semantic lines intentionally ignored.
    pub ignored: u32,
    /// Lines that produced a parse or schema error.
    pub error: u32,
    /// Total action lines observed.
    pub total: u32,
}

impl LogActionAccounting {
    /// Returns `true` iff `parsed + ignored + error == total` without overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        let Some(pi) = self.parsed.checked_add(self.ignored) else {
            return false;
        };
        match pi.checked_add(self.error) {
            Some(sum) => sum == self.total,
            None => false,
        }
    }

    /// Validates `parsed + ignored + error == total` and returns the verified sum.
    pub const fn validate_conservation_pure(self) -> Result<u32, LogBoundsError> {
        validate_action_conservation_pure(self.parsed, self.ignored, self.error, self.total)
    }

    /// Records one action outcome with checked `u32` arithmetic while keeping
    /// exact conservation (`parsed + ignored + error == total`).
    pub const fn record_pure(self, outcome: LogActionOutcome) -> Result<Self, LogBoundsError> {
        let Some(next_total) = self.total.checked_add(1) else {
            return Err(LogBoundsError::CounterOverflow);
        };
        let (parsed, ignored, error) = match outcome {
            LogActionOutcome::Parsed => {
                let Some(next) = self.parsed.checked_add(1) else {
                    return Err(LogBoundsError::CounterOverflow);
                };
                (next, self.ignored, self.error)
            }
            LogActionOutcome::Ignored => {
                let Some(next) = self.ignored.checked_add(1) else {
                    return Err(LogBoundsError::CounterOverflow);
                };
                (self.parsed, next, self.error)
            }
            LogActionOutcome::Error => {
                let Some(next) = self.error.checked_add(1) else {
                    return Err(LogBoundsError::CounterOverflow);
                };
                (self.parsed, self.ignored, next)
            }
        };
        Ok(Self {
            parsed,
            ignored,
            error,
            total: next_total,
        })
    }
}

/// Clamps a requested turn ceiling into `1..=MAX_LOG_TURN_CAP`.
#[must_use]
pub const fn clamp_turn_cap_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_LOG_TURN_CAP {
        MAX_LOG_TURN_CAP
    } else {
        requested
    }
}

/// Validates monotonic turn progression (`next_turn >= prev_turn`) and enforces
/// `next_turn <= clamp_turn_cap_pure(requested_cap)`.
pub const fn validate_monotonic_turn_pure(
    prev_turn: u32,
    next_turn: u32,
    requested_cap: u32,
) -> Result<u32, LogBoundsError> {
    if next_turn < prev_turn {
        return Err(LogBoundsError::TurnOrderRegression {
            prev_turn,
            next_turn,
        });
    }
    let cap = clamp_turn_cap_pure(requested_cap);
    if next_turn > cap {
        return Err(LogBoundsError::TurnCapExceeded {
            turn: next_turn,
            cap,
        });
    }
    Ok(next_turn)
}

/// Clamps a requested per-turn action ceiling into `1..=MAX_ACTIONS_PER_TURN_CAP`.
#[must_use]
pub const fn clamp_actions_per_turn_cap_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_ACTIONS_PER_TURN_CAP {
        MAX_ACTIONS_PER_TURN_CAP
    } else {
        requested
    }
}

/// Validates that a turn's action count stays within
/// `clamp_actions_per_turn_cap_pure(requested_cap)`.
pub const fn validate_turn_action_count_pure(
    actions: u32,
    requested_cap: u32,
) -> Result<u32, LogBoundsError> {
    let cap = clamp_actions_per_turn_cap_pure(requested_cap);
    if actions > cap {
        return Err(LogBoundsError::TurnActionCapExceeded { actions, cap });
    }
    Ok(actions)
}

/// Verifies `parsed + ignored + error == total` without `u32` overflow.
pub const fn validate_action_conservation_pure(
    parsed: u32,
    ignored: u32,
    error: u32,
    total: u32,
) -> Result<u32, LogBoundsError> {
    let Some(pi) = parsed.checked_add(ignored) else {
        return Err(LogBoundsError::ActionConservationMismatch {
            parsed,
            ignored,
            error,
            total,
        });
    };
    match pi.checked_add(error) {
        Some(sum) if sum == total => Ok(sum),
        _ => Err(LogBoundsError::ActionConservationMismatch {
            parsed,
            ignored,
            error,
            total,
        }),
    }
}

/// Validates a full slice of turn numbers for monotonic ordering and ceiling compliance.
pub fn validate_turn_sequence(turns: &[u32], requested_cap: u32) -> Result<usize, LogBoundsError> {
    let mut prev = 0u32;
    for &turn in turns {
        prev = validate_monotonic_turn_pure(prev, turn, requested_cap)?;
    }
    Ok(turns.len())
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        LogActionAccounting, LogActionOutcome, MAX_ACTIONS_PER_TURN_CAP, MAX_LOG_TURN_CAP,
        clamp_actions_per_turn_cap_pure, clamp_turn_cap_pure, validate_action_conservation_pure,
        validate_monotonic_turn_pure, validate_turn_action_count_pure,
    };

    #[kani::proof]
    fn kani_turn_order_monotonic_and_action_cap_bounds() {
        let prev_turn: u32 = kani::any();
        let next_turn: u32 = kani::any();
        let requested_turn_cap: u32 = kani::any();
        let actions: u32 = kani::any();
        let requested_action_cap: u32 = kani::any();

        let eff_turn_cap = clamp_turn_cap_pure(requested_turn_cap);
        assert!(eff_turn_cap >= 1 && eff_turn_cap <= MAX_LOG_TURN_CAP);
        assert_eq!(clamp_turn_cap_pure(eff_turn_cap), eff_turn_cap);

        let turn_ok =
            validate_monotonic_turn_pure(prev_turn, next_turn, requested_turn_cap).is_ok();
        assert_eq!(turn_ok, next_turn >= prev_turn && next_turn <= eff_turn_cap);

        let eff_action_cap = clamp_actions_per_turn_cap_pure(requested_action_cap);
        assert!(eff_action_cap >= 1 && eff_action_cap <= MAX_ACTIONS_PER_TURN_CAP);
        assert_eq!(
            clamp_actions_per_turn_cap_pure(eff_action_cap),
            eff_action_cap
        );

        let action_ok = validate_turn_action_count_pure(actions, requested_action_cap).is_ok();
        assert_eq!(action_ok, actions <= eff_action_cap);
    }

    #[kani::proof]
    fn kani_log_action_conservation_exact() {
        let parsed: u32 = kani::any();
        let ignored: u32 = kani::any();
        let error: u32 = kani::any();
        let total: u32 = kani::any();
        let outcome_tag: u8 = kani::any();

        let expected_ok = parsed
            .checked_add(ignored)
            .and_then(|s| s.checked_add(error))
            == Some(total);
        assert_eq!(
            validate_action_conservation_pure(parsed, ignored, error, total).is_ok(),
            expected_ok
        );

        let acct = LogActionAccounting {
            parsed,
            ignored,
            error,
            total,
        };
        assert_eq!(acct.is_conserved(), expected_ok);
        assert_eq!(acct.validate_conservation_pure().is_ok(), expected_ok);

        let outcome = match outcome_tag % 3 {
            0 => LogActionOutcome::Parsed,
            1 => LogActionOutcome::Ignored,
            _ => LogActionOutcome::Error,
        };
        if let Ok(next) = acct.record_pure(outcome) {
            assert_eq!(next.total, acct.total + 1);
            assert_eq!(next.is_conserved(), expected_ok);
        }
    }
}
