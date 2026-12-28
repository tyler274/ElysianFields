//! Pure-integer nesting-depth clamping, exact enter/exit stack symmetry, and
//! card-count partition conservation across CR 727 recursive subgames.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::types::MAX_SUBGAME_DEPTH;

/// Minimum allowed subgame nesting depth (root main game).
pub const MIN_SUBGAME_DEPTH: usize = 0;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const SUBGAME_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by subgame depth and card-partition checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubgameBoundsError {
    /// Attempted to enter a subgame while already at or beyond the clamped depth cap.
    MaxDepthReached { depth: usize, cap: usize },
    /// Attempted to exit a subgame while already at the root main game (`depth == 0`).
    EmptySubgameStack,
    /// Requested subgame card count exceeded the parent game's total card count.
    SubgameCardCountExceedsTotal {
        subgame_cards: u32,
        total_cards: u32,
    },
    /// `subgame_cards + remaining_cards` overflowed `u32` or did not equal `total_cards`.
    PartitionConservationMismatch {
        subgame_cards: u32,
        remaining_cards: u32,
        total_cards: u32,
    },
}

/// Pure-integer depth state tracking the active subgame stack level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubgameDepthState {
    /// Active nesting depth (`0` = root main game).
    pub current_depth: usize,
    /// Clamped ceiling (`0..=MAX_SUBGAME_DEPTH`).
    pub depth_cap: usize,
}

impl SubgameDepthState {
    /// Creates a new root depth state with `depth_cap` clamped into
    /// `0..=MAX_SUBGAME_DEPTH`.
    #[must_use]
    pub const fn new(requested_cap: usize) -> Self {
        Self {
            current_depth: MIN_SUBGAME_DEPTH,
            depth_cap: clamp_subgame_depth_cap_pure(requested_cap),
        }
    }

    /// Returns `true` iff execution is currently at the root main game.
    #[must_use]
    pub const fn is_at_root(self) -> bool {
        self.current_depth == MIN_SUBGAME_DEPTH
    }

    /// Enters one nested subgame level, failing closed at `depth_cap`.
    pub const fn push_subgame_pure(self) -> Result<Self, SubgameBoundsError> {
        let next = match push_subgame_depth_pure(self.current_depth, self.depth_cap) {
            Ok(d) => d,
            Err(err) => return Err(err),
        };
        Ok(Self {
            current_depth: next,
            depth_cap: self.depth_cap,
        })
    }

    /// Exits one nested subgame level, failing closed at root depth `0`.
    pub const fn pop_subgame_pure(self) -> Result<Self, SubgameBoundsError> {
        let prev = match pop_subgame_depth_pure(self.current_depth) {
            Ok(d) => d,
            Err(err) => return Err(err),
        };
        Ok(Self {
            current_depth: prev,
            depth_cap: self.depth_cap,
        })
    }
}

/// Exact card-count split between a nested subgame and its suspended parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardPartition {
    /// Total cards owned by the parent game before entering the subgame.
    pub total_cards: u32,
    /// Cards moved into the nested subgame.
    pub subgame_cards: u32,
    /// Cards remaining suspended in the parent game.
    pub remaining_cards: u32,
}

impl CardPartition {
    /// Returns `true` iff `subgame_cards + remaining_cards == total_cards`
    /// without integer overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        match self.subgame_cards.checked_add(self.remaining_cards) {
            Some(sum) => sum == self.total_cards,
            None => false,
        }
    }
}

/// Clamps a requested nesting-depth cap into `MIN_SUBGAME_DEPTH..=MAX_SUBGAME_DEPTH`.
#[must_use]
pub const fn clamp_subgame_depth_cap_pure(requested: usize) -> usize {
    if requested > MAX_SUBGAME_DEPTH {
        MAX_SUBGAME_DEPTH
    } else {
        requested
    }
}

/// Clamps an observed depth into `0..=clamp_subgame_depth_cap_pure(requested_cap)`.
#[must_use]
pub const fn clamp_subgame_depth_pure(depth: usize, requested_cap: usize) -> usize {
    let cap = clamp_subgame_depth_cap_pure(requested_cap);
    if depth > cap { cap } else { depth }
}

/// Pushes one subgame nesting level, rejecting pushes at or beyond the clamped cap.
pub const fn push_subgame_depth_pure(
    depth: usize,
    requested_cap: usize,
) -> Result<usize, SubgameBoundsError> {
    let cap = clamp_subgame_depth_cap_pure(requested_cap);
    if depth >= cap {
        return Err(SubgameBoundsError::MaxDepthReached { depth, cap });
    }
    Ok(depth + 1)
}

/// Pops one subgame nesting level, rejecting pops from root depth `0`.
pub const fn pop_subgame_depth_pure(depth: usize) -> Result<usize, SubgameBoundsError> {
    if depth == 0 {
        return Err(SubgameBoundsError::EmptySubgameStack);
    }
    Ok(depth - 1)
}

/// Partitions `total_cards` into `subgame_cards` and `remaining_cards`,
/// guaranteeing exact conservation (`subgame_cards + remaining_cards == total_cards`).
pub const fn partition_cards_pure(
    total_cards: u32,
    subgame_cards: u32,
) -> Result<CardPartition, SubgameBoundsError> {
    if subgame_cards > total_cards {
        return Err(SubgameBoundsError::SubgameCardCountExceedsTotal {
            subgame_cards,
            total_cards,
        });
    }
    Ok(CardPartition {
        total_cards,
        subgame_cards,
        remaining_cards: total_cards - subgame_cards,
    })
}

/// Verifies `subgame_cards + remaining_cards == total_cards` without `u32` overflow.
pub const fn validate_card_partition_conservation_pure(
    subgame_cards: u32,
    remaining_cards: u32,
    total_cards: u32,
) -> Result<u32, SubgameBoundsError> {
    match subgame_cards.checked_add(remaining_cards) {
        Some(sum) if sum == total_cards => Ok(sum),
        _ => Err(SubgameBoundsError::PartitionConservationMismatch {
            subgame_cards,
            remaining_cards,
            total_cards,
        }),
    }
}

/// Restores the parent game's card total after verifying partition conservation.
pub const fn restore_parent_cards_pure(
    partition: CardPartition,
) -> Result<u32, SubgameBoundsError> {
    validate_card_partition_conservation_pure(
        partition.subgame_cards,
        partition.remaining_cards,
        partition.total_cards,
    )
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        MAX_SUBGAME_DEPTH, clamp_subgame_depth_cap_pure, partition_cards_pure,
        pop_subgame_depth_pure, push_subgame_depth_pure, restore_parent_cards_pure,
        validate_card_partition_conservation_pure,
    };

    #[kani::proof]
    fn kani_subgame_depth_clamp_and_push_pop_symmetry() {
        let requested_cap: usize = kani::any();
        let depth: usize = kani::any();

        let eff_cap = clamp_subgame_depth_cap_pure(requested_cap);
        assert!(eff_cap <= MAX_SUBGAME_DEPTH);
        assert_eq!(clamp_subgame_depth_cap_pure(eff_cap), eff_cap);

        assert!(pop_subgame_depth_pure(0).is_err());

        let pushed = push_subgame_depth_pure(depth, requested_cap);
        assert_eq!(pushed.is_ok(), depth < eff_cap);
        if let Ok(next_depth) = pushed {
            assert!(next_depth <= eff_cap);
            assert!(next_depth <= MAX_SUBGAME_DEPTH);
            assert_eq!(pop_subgame_depth_pure(next_depth), Ok(depth));
        }
    }

    #[kani::proof]
    fn kani_subgame_card_partition_and_restoration_conservation() {
        let total_cards: u32 = kani::any();
        let subgame_cards: u32 = kani::any();
        let remaining_cards: u32 = kani::any();

        let conserved =
            validate_card_partition_conservation_pure(subgame_cards, remaining_cards, total_cards);
        assert_eq!(
            conserved.is_ok(),
            subgame_cards.checked_add(remaining_cards) == Some(total_cards)
        );

        let part = partition_cards_pure(total_cards, subgame_cards);
        assert_eq!(part.is_ok(), subgame_cards <= total_cards);
        if let Ok(p) = part {
            assert!(p.is_conserved());
            assert_eq!(p.subgame_cards + p.remaining_cards, total_cards);
            assert_eq!(restore_parent_cards_pure(p), Ok(total_cards));
        }
    }
}
