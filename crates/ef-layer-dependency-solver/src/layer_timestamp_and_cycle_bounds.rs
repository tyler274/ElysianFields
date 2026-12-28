//! Pure-integer CR 613 layer index bounds (`1..=7`), strict monotonic
//! timestamp progression with deterministic tie-breaking, and bounded
//! dependency cycle-detection step caps.

use crate::types::{EffectId, Layer, Timestamp};

/// Lowest CR 613 object layer index.
pub const MIN_CR613_LAYER_INDEX: u8 = 1;

/// Highest CR 613 object layer index.
pub const MAX_CR613_LAYER_INDEX: u8 = 7;

/// Minimum allowed dependency cycle-detection step cap.
pub const MIN_CYCLE_STEP_CAP: u32 = 1;

/// Maximum allowed dependency cycle-detection step cap.
pub const MAX_CYCLE_STEP_CAP: u32 = 4096;

/// Default dependency cycle-detection step cap.
pub const DEFAULT_CYCLE_STEP_CAP: u32 = 256;

/// Number of unconditional Kani proof harnesses in this module.
pub const LAYER_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded CR 613 layer, timestamp, or cycle-step checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerBoundsError {
    /// Layer index fell outside `1..=7`.
    LayerIndexOutOfRange {
        /// Out-of-range layer index.
        index: u8,
    },
    /// Candidate timestamp did not strictly increase beyond the prior value.
    NonMonotonicTimestamp {
        /// Previous timestamp.
        prev: Timestamp,
        /// Rejected candidate timestamp (`<= prev`).
        next: Timestamp,
    },
    /// Advancing the timestamp would overflow `u64::MAX`.
    TimestampOverflow,
    /// Cycle-detection traversal reached its step ceiling.
    CycleStepCapExhausted {
        /// Steps already taken (`>= cap`).
        steps: u32,
        /// Effective clamped step cap.
        cap: u32,
    },
}

/// Winner returned by deterministic CR 613.7 timestamp tie-breaking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampTieBreakWinner {
    /// First effect applies earlier.
    First,
    /// Second effect applies earlier.
    Second,
}

/// Clamps any byte into the CR 613 object-layer range `1..=7`.
#[must_use]
pub const fn clamp_cr613_layer_index_pure(index: u8) -> u8 {
    if index < MIN_CR613_LAYER_INDEX {
        MIN_CR613_LAYER_INDEX
    } else if index > MAX_CR613_LAYER_INDEX {
        MAX_CR613_LAYER_INDEX
    } else {
        index
    }
}

/// Validates that `index` lies strictly inside the CR 613 object-layer range
/// `1..=7`.
///
/// # Errors
///
/// Returns [`LayerBoundsError::LayerIndexOutOfRange`] if `index` is outside
/// `1..=7`.
pub const fn validate_cr613_layer_index_pure(index: u8) -> Result<u8, LayerBoundsError> {
    if index < MIN_CR613_LAYER_INDEX || index > MAX_CR613_LAYER_INDEX {
        return Err(LayerBoundsError::LayerIndexOutOfRange { index });
    }
    Ok(index)
}

/// Maps a crate [`Layer`] enum value to its CR 613 object-layer index `1..=7`.
/// Returns `None` for post-object layers (`Layer10Player`, `Layer11Rule`).
#[must_use]
pub const fn cr613_layer_index_of(layer: Layer) -> Option<u8> {
    match layer {
        Layer::Layer1a | Layer::Layer1b => Some(1),
        Layer::Layer2 => Some(2),
        Layer::Layer3 => Some(3),
        Layer::Layer4 => Some(4),
        Layer::Layer5 => Some(5),
        Layer::Layer6 => Some(6),
        Layer::Layer7a | Layer::Layer7b | Layer::Layer7c | Layer::Layer7d | Layer::Layer7e => {
            Some(7)
        }
        Layer::Layer10Player | Layer::Layer11Rule => None,
    }
}

/// Enforces strict monotonic timestamp progression (`next > prev`).
///
/// # Errors
///
/// Returns [`LayerBoundsError::NonMonotonicTimestamp`] when `next <= prev`.
pub const fn advance_monotonic_timestamp_pure(
    prev: Timestamp,
    next: Timestamp,
) -> Result<Timestamp, LayerBoundsError> {
    if next > prev {
        Ok(next)
    } else {
        Err(LayerBoundsError::NonMonotonicTimestamp { prev, next })
    }
}

/// Returns `prev + 1`, failing closed on `u64::MAX`.
///
/// # Errors
///
/// Returns [`LayerBoundsError::TimestampOverflow`] if `prev == u64::MAX`.
pub const fn next_timestamp_checked_pure(prev: Timestamp) -> Result<Timestamp, LayerBoundsError> {
    match prev.checked_add(1) {
        Some(next) => Ok(next),
        None => Err(LayerBoundsError::TimestampOverflow),
    }
}

/// Deterministically orders two continuous effects by `(timestamp, effect_id)`
/// ascending so smaller timestamps apply first and equal timestamps break ties
/// strictly by [`EffectId`].
#[must_use]
pub const fn compare_timestamp_tiebreak_pure(
    a_ts: Timestamp,
    a_id: EffectId,
    b_ts: Timestamp,
    b_id: EffectId,
) -> TimestampTieBreakWinner {
    if a_ts < b_ts || (a_ts == b_ts && a_id <= b_id) {
        TimestampTieBreakWinner::First
    } else {
        TimestampTieBreakWinner::Second
    }
}

/// Clamps a dependency cycle-detection step cap into
/// `[MIN_CYCLE_STEP_CAP, MAX_CYCLE_STEP_CAP]`.
#[must_use]
pub const fn clamp_cycle_step_cap_pure(requested_cap: u32) -> u32 {
    if requested_cap < MIN_CYCLE_STEP_CAP {
        MIN_CYCLE_STEP_CAP
    } else if requested_cap > MAX_CYCLE_STEP_CAP {
        MAX_CYCLE_STEP_CAP
    } else {
        requested_cap
    }
}

/// Advances a dependency cycle-detection traversal by exactly one bounded step.
///
/// # Errors
///
/// Returns [`LayerBoundsError::CycleStepCapExhausted`] when
/// `steps_taken >= clamp_cycle_step_cap_pure(raw_cap)`.
pub const fn step_cycle_detector_pure(
    steps_taken: u32,
    raw_cap: u32,
) -> Result<u32, LayerBoundsError> {
    let eff_cap = clamp_cycle_step_cap_pure(raw_cap);
    if steps_taken >= eff_cap {
        return Err(LayerBoundsError::CycleStepCapExhausted {
            steps: steps_taken,
            cap: eff_cap,
        });
    }
    Ok(steps_taken + 1)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_cr613_layer_index_and_cycle_step_bounds() {
        let index: u8 = kani::any();
        let clamped = clamp_cr613_layer_index_pure(index);
        assert!(clamped >= MIN_CR613_LAYER_INDEX);
        assert!(clamped <= MAX_CR613_LAYER_INDEX);
        assert_eq!(clamp_cr613_layer_index_pure(clamped), clamped);

        match validate_cr613_layer_index_pure(index) {
            Ok(out) => {
                assert!(out >= MIN_CR613_LAYER_INDEX);
                assert!(out <= MAX_CR613_LAYER_INDEX);
                assert_eq!(out, index);
            }
            Err(LayerBoundsError::LayerIndexOutOfRange { index: err_idx }) => {
                assert_eq!(err_idx, index);
                assert!(index < MIN_CR613_LAYER_INDEX || index > MAX_CR613_LAYER_INDEX);
            }
            Err(_) => unreachable!(),
        }

        let steps_taken: u32 = kani::any();
        let raw_cap: u32 = kani::any();
        let eff_cap = clamp_cycle_step_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_CYCLE_STEP_CAP);
        assert!(eff_cap <= MAX_CYCLE_STEP_CAP);

        match step_cycle_detector_pure(steps_taken, raw_cap) {
            Ok(next) => {
                assert!(steps_taken < eff_cap);
                assert_eq!(next, steps_taken + 1);
                assert!(next <= eff_cap);
            }
            Err(LayerBoundsError::CycleStepCapExhausted { steps, cap }) => {
                assert_eq!(steps, steps_taken);
                assert_eq!(cap, eff_cap);
                assert!(steps_taken >= eff_cap);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_timestamp_monotonic_and_tiebreak_antisymmetric() {
        let prev: Timestamp = kani::any();
        let next: Timestamp = kani::any();
        match advance_monotonic_timestamp_pure(prev, next) {
            Ok(out) => {
                assert_eq!(out, next);
                assert!(next > prev);
            }
            Err(LayerBoundsError::NonMonotonicTimestamp {
                prev: err_prev,
                next: err_next,
            }) => {
                assert_eq!(err_prev, prev);
                assert_eq!(err_next, next);
                assert!(next <= prev);
            }
            Err(_) => unreachable!(),
        }

        match next_timestamp_checked_pure(prev) {
            Ok(inc) => {
                assert!(prev < u64::MAX);
                assert_eq!(inc, prev + 1);
                assert!(inc > prev);
            }
            Err(LayerBoundsError::TimestampOverflow) => assert_eq!(prev, u64::MAX),
            Err(_) => unreachable!(),
        }

        let a_ts: Timestamp = kani::any();
        let a_id: EffectId = kani::any();
        let b_ts: Timestamp = kani::any();
        let b_id: EffectId = kani::any();
        let ab = compare_timestamp_tiebreak_pure(a_ts, a_id, b_ts, b_id);
        let ba = compare_timestamp_tiebreak_pure(b_ts, b_id, a_ts, a_id);
        if a_ts != b_ts || a_id != b_id {
            assert!(ab != ba);
        }
        if a_ts < b_ts {
            assert_eq!(ab, TimestampTieBreakWinner::First);
        } else if a_ts > b_ts {
            assert_eq!(ab, TimestampTieBreakWinner::Second);
        }
    }
}
