//! Pure-integer playable-slice turn cap clamping, legal-action index bounds,
//! and life-total / hand-size sanity clamping for `ef-arena-playable-slice`.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

/// Hard maximum turn count allowed inside a bounded playable arena slice.
pub const MAX_SLICE_TURNS: u32 = 100;

/// Default turn cap for a standard playable slice showcase match.
pub const DEFAULT_SLICE_TURN_CAP: u32 = 20;

/// Minimum clamped life total inside the playable slice (`-100`).
pub const MIN_SLICE_LIFE: i32 = -100;

/// Maximum clamped life total inside the playable slice (`1_000`).
pub const MAX_SLICE_LIFE: i32 = 1_000;

/// Standard starting life total for a 1v1 playable slice duel.
pub const DEFAULT_SLICE_STARTING_LIFE: i32 = 20;

/// Hard maximum hand size allowed by slice sanity clamping.
pub const MAX_SLICE_HAND_SIZE: usize = 60;

/// Standard maximum hand size at cleanup step.
pub const SLICE_DEFAULT_HAND_LIMIT: usize = 7;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const SLICE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by playable-slice turn, action, and hand checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceBoundsError {
    /// Turn number was zero or exceeded the clamped slice turn cap.
    TurnOutOfBounds { turn: u32, cap: u32 },
    /// Legal-action menu contained zero selectable actions.
    EmptyLegalActionMenu,
    /// Selected legal-action index was at or beyond `legal_count`.
    LegalActionIndexOutOfBounds { index: usize, legal_count: usize },
    /// Observed hand size exceeded the clamped maximum hand cap.
    HandSizeExceeded { hand_size: usize, cap: usize },
}

/// Clamps a requested slice turn cap into `1..=MAX_SLICE_TURNS`.
#[must_use]
pub const fn clamp_slice_turn_cap_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_SLICE_TURNS {
        MAX_SLICE_TURNS
    } else {
        requested
    }
}

/// Validates that `turn` lies in `1..=clamp_slice_turn_cap_pure(requested_cap)`.
pub const fn validate_slice_turn_pure(
    turn: u32,
    requested_cap: u32,
) -> Result<u32, SliceBoundsError> {
    let cap = clamp_slice_turn_cap_pure(requested_cap);
    if turn == 0 || turn > cap {
        return Err(SliceBoundsError::TurnOutOfBounds { turn, cap });
    }
    Ok(turn)
}

/// Validates that `index < legal_count` and that at least one legal action exists.
pub const fn validate_legal_action_index_pure(
    index: usize,
    legal_count: usize,
) -> Result<usize, SliceBoundsError> {
    if legal_count == 0 {
        return Err(SliceBoundsError::EmptyLegalActionMenu);
    }
    if index >= legal_count {
        return Err(SliceBoundsError::LegalActionIndexOutOfBounds { index, legal_count });
    }
    Ok(index)
}

/// Idempotently clamps a player life total into `MIN_SLICE_LIFE..=MAX_SLICE_LIFE`.
#[must_use]
pub const fn clamp_life_total_pure(life: i32) -> i32 {
    if life < MIN_SLICE_LIFE {
        MIN_SLICE_LIFE
    } else if life > MAX_SLICE_LIFE {
        MAX_SLICE_LIFE
    } else {
        life
    }
}

/// Applies a signed life delta with saturating math and clamps the result into
/// `MIN_SLICE_LIFE..=MAX_SLICE_LIFE`.
#[must_use]
pub const fn apply_life_delta_clamped_pure(life: i32, delta: i32) -> i32 {
    clamp_life_total_pure(life.saturating_add(delta))
}

/// Idempotently clamps a hand size into `0..=MAX_SLICE_HAND_SIZE`.
#[must_use]
pub const fn clamp_hand_size_pure(hand_size: usize) -> usize {
    if hand_size > MAX_SLICE_HAND_SIZE {
        MAX_SLICE_HAND_SIZE
    } else {
        hand_size
    }
}

/// Validates that `hand_size <= clamp_hand_size_pure(max_hand)`.
pub const fn validate_hand_size_pure(
    hand_size: usize,
    max_hand: usize,
) -> Result<usize, SliceBoundsError> {
    let cap = clamp_hand_size_pure(max_hand);
    if hand_size > cap {
        return Err(SliceBoundsError::HandSizeExceeded { hand_size, cap });
    }
    Ok(hand_size)
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_SLICE_HAND_SIZE, MAX_SLICE_LIFE, MAX_SLICE_TURNS, MIN_SLICE_LIFE,
        apply_life_delta_clamped_pure, clamp_hand_size_pure, clamp_life_total_pure,
        clamp_slice_turn_cap_pure, validate_hand_size_pure, validate_legal_action_index_pure,
        validate_slice_turn_pure,
    };

    #[kani::proof]
    fn kani_slice_turn_cap_and_legal_action_bounds() {
        let requested_cap: u32 = kani::any();
        let turn: u32 = kani::any();
        let index: usize = kani::any();
        let legal_count: usize = kani::any();

        let eff_cap = clamp_slice_turn_cap_pure(requested_cap);
        assert!(eff_cap >= 1 && eff_cap <= MAX_SLICE_TURNS);
        assert_eq!(clamp_slice_turn_cap_pure(eff_cap), eff_cap);

        assert_eq!(
            validate_slice_turn_pure(turn, requested_cap).is_ok(),
            turn >= 1 && turn <= eff_cap
        );
        assert_eq!(
            validate_legal_action_index_pure(index, legal_count).is_ok(),
            legal_count > 0 && index < legal_count
        );
    }

    #[kani::proof]
    fn kani_slice_life_total_and_hand_size_clamping() {
        let life: i32 = kani::any();
        let delta: i32 = kani::any();
        let hand_size: usize = kani::any();
        let max_hand: usize = kani::any();

        let clamped_life = clamp_life_total_pure(life);
        assert!(clamped_life >= MIN_SLICE_LIFE && clamped_life <= MAX_SLICE_LIFE);
        assert_eq!(clamp_life_total_pure(clamped_life), clamped_life);

        let after_delta = apply_life_delta_clamped_pure(life, delta);
        assert!(after_delta >= MIN_SLICE_LIFE && after_delta <= MAX_SLICE_LIFE);

        let clamped_hand = clamp_hand_size_pure(hand_size);
        assert!(clamped_hand <= MAX_SLICE_HAND_SIZE);
        assert_eq!(clamp_hand_size_pure(clamped_hand), clamped_hand);

        let eff_hand_cap = clamp_hand_size_pure(max_hand);
        assert_eq!(
            validate_hand_size_pure(hand_size, max_hand).is_ok(),
            hand_size <= eff_hand_cap
        );
    }
}
