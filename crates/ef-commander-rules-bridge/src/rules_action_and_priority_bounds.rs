//! Pure-integer priority seat rotation (`2..=6` seats), consecutive auto-pass
//! termination (stack resolve vs phase advance), and bounded legal-action index
//! validation for multiplayer Commander pods.
//!
//! Zero Bevy, zero floats, zero unordered maps, zero wall-clock calls, zero RNG,
//! zero local hash helpers, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const RULES_BRIDGE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum seat count supported for a multiplayer Commander pod.
pub const MIN_POD_SEATS: u8 = 2;

/// Maximum seat count supported for a multiplayer Commander pod.
pub const MAX_POD_SEATS: u8 = 6;

/// Errors emitted by priority rotation, auto-pass, and action-index guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RulesPriorityBoundsError {
    /// Pod seat count is outside `2..=6`.
    #[error("invalid pod seat count {count}; expected {MIN_POD_SEATS}..={MAX_POD_SEATS}")]
    InvalidSeatCount {
        /// Supplied seat count.
        count: u8,
    },

    /// Seat index is outside `0..seat_count`.
    #[error("invalid seat index {seat} for seat_count {seat_count}")]
    InvalidSeatIndex {
        /// Supplied seat index.
        seat: u8,
        /// Pod seat count.
        seat_count: u8,
    },

    /// Action dispatch attempted when zero legal actions are available.
    #[error("no legal actions available")]
    NoLegalActions,

    /// Requested legal-action index is out of bounds.
    #[error("invalid action index {index} for action_count {action_count}")]
    InvalidActionIndex {
        /// Requested action index.
        index: usize,
        /// Number of available legal actions.
        action_count: usize,
    },
}

/// Deterministic outcome produced by one priority pass step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityPassOutcome {
    /// Priority advances clockwise to `next_seat` with updated pass streak.
    PassToNextSeat {
        /// Next seat receiving priority (`0..seat_count`).
        next_seat: u8,
        /// Updated consecutive pass counter (`1..seat_count`).
        consecutive_passes: u8,
    },
    /// Every seat passed consecutively while the stack was non-empty.
    ResolveStackTop {
        /// Active player receiving priority after resolution.
        next_active_seat: u8,
    },
    /// Every seat passed consecutively while the stack was empty.
    AdvancePhase {
        /// Active player receiving priority in the next step/phase.
        next_active_seat: u8,
    },
}

/// Rotates priority clockwise by one seat (`(seat + 1) % seat_count`).
pub const fn next_priority_seat_pure(
    seat: u8,
    seat_count: u8,
) -> Result<u8, RulesPriorityBoundsError> {
    if seat_count < MIN_POD_SEATS || seat_count > MAX_POD_SEATS {
        return Err(RulesPriorityBoundsError::InvalidSeatCount { count: seat_count });
    }
    if seat >= seat_count {
        return Err(RulesPriorityBoundsError::InvalidSeatIndex { seat, seat_count });
    }
    Ok((seat + 1) % seat_count)
}

/// Evaluates one priority pass in a `2..=6`-seat pod, guaranteeing mutual
/// exclusion between stack resolution and phase advancement.
pub const fn step_priority_pass_pure(
    active_seat: u8,
    current_seat: u8,
    seat_count: u8,
    consecutive_passes: u8,
    stack_non_empty: bool,
) -> Result<PriorityPassOutcome, RulesPriorityBoundsError> {
    if seat_count < MIN_POD_SEATS || seat_count > MAX_POD_SEATS {
        return Err(RulesPriorityBoundsError::InvalidSeatCount { count: seat_count });
    }
    if active_seat >= seat_count {
        return Err(RulesPriorityBoundsError::InvalidSeatIndex {
            seat: active_seat,
            seat_count,
        });
    }
    if current_seat >= seat_count {
        return Err(RulesPriorityBoundsError::InvalidSeatIndex {
            seat: current_seat,
            seat_count,
        });
    }
    let next_passes = consecutive_passes.saturating_add(1);
    if next_passes >= seat_count {
        if stack_non_empty {
            Ok(PriorityPassOutcome::ResolveStackTop {
                next_active_seat: active_seat,
            })
        } else {
            Ok(PriorityPassOutcome::AdvancePhase {
                next_active_seat: active_seat,
            })
        }
    } else {
        Ok(PriorityPassOutcome::PassToNextSeat {
            next_seat: (current_seat + 1) % seat_count,
            consecutive_passes: next_passes,
        })
    }
}

/// Validates a selected legal-action index against `action_count`.
pub const fn validate_legal_action_index_pure(
    action_index: usize,
    action_count: usize,
) -> Result<usize, RulesPriorityBoundsError> {
    if action_count == 0 {
        return Err(RulesPriorityBoundsError::NoLegalActions);
    }
    if action_index >= action_count {
        return Err(RulesPriorityBoundsError::InvalidActionIndex {
            index: action_index,
            action_count,
        });
    }
    Ok(action_index)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_priority_rotation_and_autopass_termination() {
        let active = kani::any::<u8>();
        let current = kani::any::<u8>();
        let seat_count = kani::any::<u8>();
        let consecutive = kani::any::<u8>();
        let stack_non_empty = kani::any::<bool>();

        let rot = next_priority_seat_pure(current, seat_count);
        let valid_count = seat_count >= MIN_POD_SEATS && seat_count <= MAX_POD_SEATS;
        assert_eq!(rot.is_ok(), valid_count && current < seat_count);
        if let Ok(next) = rot {
            assert!(next < seat_count);
            assert_ne!(next, current);
        }

        let step =
            step_priority_pass_pure(active, current, seat_count, consecutive, stack_non_empty);
        if valid_count && active < seat_count && current < seat_count {
            let next_passes = consecutive.saturating_add(1);
            match step {
                Ok(PriorityPassOutcome::PassToNextSeat {
                    next_seat,
                    consecutive_passes,
                }) => {
                    assert!(next_passes < seat_count);
                    assert_eq!(consecutive_passes, next_passes);
                    assert!(next_seat < seat_count);
                    assert_ne!(next_seat, current);
                }
                Ok(PriorityPassOutcome::ResolveStackTop { next_active_seat }) => {
                    assert!(next_passes >= seat_count);
                    assert!(stack_non_empty);
                    assert_eq!(next_active_seat, active);
                }
                Ok(PriorityPassOutcome::AdvancePhase { next_active_seat }) => {
                    assert!(next_passes >= seat_count);
                    assert!(!stack_non_empty);
                    assert_eq!(next_active_seat, active);
                }
                Err(_) => panic!("valid inputs must succeed"),
            }
        } else {
            assert!(step.is_err());
        }
    }

    #[kani::proof]
    fn prove_legal_action_index_bounds_exact() {
        let action_index = kani::any::<usize>();
        let action_count = kani::any::<usize>();
        let res = validate_legal_action_index_pure(action_index, action_count);
        if action_count == 0 {
            assert_eq!(res, Err(RulesPriorityBoundsError::NoLegalActions));
        } else if action_index >= action_count {
            assert_eq!(
                res,
                Err(RulesPriorityBoundsError::InvalidActionIndex {
                    index: action_index,
                    action_count,
                })
            );
        } else {
            assert_eq!(res, Ok(action_index));
        }
    }
}
