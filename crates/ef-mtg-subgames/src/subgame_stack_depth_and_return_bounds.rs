//! Pure-integer CR 727 subgame nesting depth caps, parent-game state return
//! verification, and card ownership restoration on resolution or concession.
//!
//! Reuses [`SubgameLossPenalty`] and [`compute_life_loss`]. Zero Bevy, zero
//! floats, zero unordered maps, zero wall-clock calls, zero RNG, and
//! `wasm32-unknown-unknown`-clean.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::subgame::{SubgameLossPenalty, compute_life_loss};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const SUBGAME_STACK_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Default maximum subgame nesting depth.
pub const DEFAULT_SUBGAME_DEPTH_CAP: u8 = 4;

/// Hard ceiling for configured subgame nesting depth.
pub const HARD_SUBGAME_DEPTH_CAP: u8 = 8;

/// Errors emitted by subgame stack depth, return, and ownership guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SubgameStackBoundsError {
    /// Configured `max_depth` must lie in `1..=HARD_SUBGAME_DEPTH_CAP`.
    #[error("invalid subgame depth cap {cap}; expected 1..={HARD_SUBGAME_DEPTH_CAP}")]
    InvalidDepthCap {
        /// Supplied depth cap.
        cap: u8,
    },

    /// Entering another subgame would exceed the configured cap.
    #[error("subgame nesting depth limit reached ({current}/{cap})")]
    DepthLimitReached {
        /// Current nesting depth.
        current: u8,
        /// Configured ceiling.
        cap: u8,
    },

    /// Attempted to pop or restore from an empty subgame stack.
    #[error("subgame stack is empty")]
    EmptySubgameStack,

    /// Restored parent game card count did not match the pre-subgame snapshot.
    #[error("parent card count mismatch on subgame return: expected {expected}, actual {actual}")]
    CardCountMismatch {
        /// Pre-subgame card count.
        expected: usize,
        /// Post-subgame restored card count.
        actual: usize,
    },

    /// Restored parent game checksum did not match the pre-subgame snapshot.
    #[error("parent state checksum mismatch: expected {expected:#018x}, actual {actual:#018x}")]
    ParentChecksumMismatch {
        /// Expected pre-subgame checksum.
        expected: u64,
        /// Observed post-subgame checksum.
        actual: u64,
    },

    /// Card ID appeared more than once in an ownership snapshot.
    #[error("duplicate card_id {card_id} in ownership snapshot")]
    DuplicateCardId {
        /// Duplicated card identifier.
        card_id: u64,
    },

    /// Card returned missing or assigned to a different owner seat.
    #[error(
        "ownership mismatch for card_id {card_id}: expected seat {expected_owner}, actual {actual_owner:?}"
    )]
    OwnershipMismatch {
        /// Card identifier whose ownership diverged.
        card_id: u64,
        /// Original parent-game owner seat.
        expected_owner: u8,
        /// Post-subgame owner seat (`None` if missing).
        actual_owner: Option<u8>,
    },
}

/// Compact card ownership entry captured across a subgame boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OwnedCardSlot {
    /// Stable card identifier.
    pub card_id: u64,
    /// Original owner seat index.
    pub owner_seat: u8,
}

/// Suspended parent frame metadata tracked on the bounded subgame stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameReturnFrame {
    /// One-based nesting depth (`1..=max_depth`).
    pub depth: u8,
    /// Snapshot checksum captured before entering the subgame.
    pub parent_state_checksum: u64,
    /// Total parent card count captured before entering the subgame.
    pub parent_card_count: u16,
    /// CR 727.4 penalty applied to losers on unwind.
    pub penalty: SubgameLossPenalty,
    /// Whether the subgame ended via player concession rather than normal win.
    pub ended_by_concession: bool,
}

/// Validates entering one deeper subgame level without exceeding `max_depth`.
pub const fn can_push_subgame_pure(
    current_depth: u8,
    max_depth: u8,
) -> Result<u8, SubgameStackBoundsError> {
    if max_depth == 0 || max_depth > HARD_SUBGAME_DEPTH_CAP {
        return Err(SubgameStackBoundsError::InvalidDepthCap { cap: max_depth });
    }
    if current_depth >= max_depth {
        return Err(SubgameStackBoundsError::DepthLimitReached {
            current: current_depth,
            cap: max_depth,
        });
    }
    Ok(current_depth + 1)
}

/// Validates unwinding one subgame level and restoring the exact parent state.
pub const fn try_pop_subgame_pure(
    current_depth: u8,
    expected_checksum: u64,
    restored_checksum: u64,
    expected_cards: u16,
    restored_cards: u16,
) -> Result<u8, SubgameStackBoundsError> {
    if current_depth == 0 {
        return Err(SubgameStackBoundsError::EmptySubgameStack);
    }
    if restored_checksum != expected_checksum {
        return Err(SubgameStackBoundsError::ParentChecksumMismatch {
            expected: expected_checksum,
            actual: restored_checksum,
        });
    }
    if restored_cards != expected_cards {
        return Err(SubgameStackBoundsError::CardCountMismatch {
            expected: expected_cards as usize,
            actual: restored_cards as usize,
        });
    }
    Ok(current_depth - 1)
}

/// Applies the CR 727.4 life-loss penalty strictly to non-winners when returning
/// to the parent game. Reuses [`compute_life_loss`].
#[must_use]
pub fn resolve_parent_life_after_subgame_pure(
    parent_life: i32,
    penalty: SubgameLossPenalty,
    is_loser: bool,
) -> i32 {
    if !is_loser {
        return parent_life;
    }
    let loss = compute_life_loss(parent_life, penalty);
    parent_life.saturating_sub(loss)
}

/// Exact scalar check confirming a single card returned with identical ID and owner.
#[must_use]
pub const fn verify_ownership_restoration_pair_pure(
    before_card_id: u64,
    before_owner: u8,
    after_card_id: u64,
    after_owner: u8,
) -> bool {
    before_card_id == after_card_id && before_owner == after_owner
}

/// Verifies deterministic bijective card ownership restoration across a subgame
/// resolution or concession boundary using `BTreeMap`.
///
/// Rejects duplicates, missing/extra cards, and any cross-seat owner reassignment.
pub fn verify_ownership_restoration(
    before: &[OwnedCardSlot],
    after: &[OwnedCardSlot],
) -> Result<usize, SubgameStackBoundsError> {
    let mut expected_owners = BTreeMap::new();
    for slot in before {
        if expected_owners
            .insert(slot.card_id, slot.owner_seat)
            .is_some()
        {
            return Err(SubgameStackBoundsError::DuplicateCardId {
                card_id: slot.card_id,
            });
        }
    }

    let mut restored_owners = BTreeMap::new();
    for slot in after {
        if restored_owners
            .insert(slot.card_id, slot.owner_seat)
            .is_some()
        {
            return Err(SubgameStackBoundsError::DuplicateCardId {
                card_id: slot.card_id,
            });
        }
    }

    if expected_owners.len() != restored_owners.len() {
        return Err(SubgameStackBoundsError::CardCountMismatch {
            expected: expected_owners.len(),
            actual: restored_owners.len(),
        });
    }

    for (&card_id, &expected_owner) in &expected_owners {
        match restored_owners.get(&card_id).copied() {
            Some(actual_owner) if actual_owner == expected_owner => {}
            actual_owner => {
                return Err(SubgameStackBoundsError::OwnershipMismatch {
                    card_id,
                    expected_owner,
                    actual_owner,
                });
            }
        }
    }

    Ok(expected_owners.len())
}

/// Bounded stack controller tracking nested CR 727 subgame return frames.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedSubgameReturnStack {
    max_depth: u8,
    frames: Vec<SubgameReturnFrame>,
}

impl BoundedSubgameReturnStack {
    /// Creates a new bounded stack with `max_depth` in `1..=HARD_SUBGAME_DEPTH_CAP`.
    pub const fn new(max_depth: u8) -> Result<Self, SubgameStackBoundsError> {
        if max_depth == 0 || max_depth > HARD_SUBGAME_DEPTH_CAP {
            return Err(SubgameStackBoundsError::InvalidDepthCap { cap: max_depth });
        }
        Ok(Self {
            max_depth,
            frames: Vec::new(),
        })
    }

    /// Current nesting depth (`0` = main parent game).
    #[must_use]
    pub fn depth(&self) -> u8 {
        u8::try_from(self.frames.len()).unwrap_or(u8::MAX)
    }

    /// Pushes a new subgame frame after checking the configured depth cap.
    pub fn push_subgame(
        &mut self,
        parent_state_checksum: u64,
        parent_card_count: u16,
        penalty: SubgameLossPenalty,
    ) -> Result<u8, SubgameStackBoundsError> {
        let next_depth = can_push_subgame_pure(self.depth(), self.max_depth)?;
        self.frames.push(SubgameReturnFrame {
            depth: next_depth,
            parent_state_checksum,
            parent_card_count,
            penalty,
            ended_by_concession: false,
        });
        Ok(next_depth)
    }

    /// Pops the top subgame frame after verifying parent checksum, card count,
    /// and exact card ownership restoration (for either resolution or concession).
    pub fn pop_and_restore(
        &mut self,
        restored_checksum: u64,
        before_cards: &[OwnedCardSlot],
        after_cards: &[OwnedCardSlot],
        ended_by_concession: bool,
    ) -> Result<SubgameReturnFrame, SubgameStackBoundsError> {
        let top = self
            .frames
            .last()
            .copied()
            .ok_or(SubgameStackBoundsError::EmptySubgameStack)?;
        let after_card_count = u16::try_from(after_cards.len()).map_err(|_err| {
            SubgameStackBoundsError::CardCountMismatch {
                expected: usize::from(top.parent_card_count),
                actual: after_cards.len(),
            }
        })?;
        let _next_depth = try_pop_subgame_pure(
            self.depth(),
            top.parent_state_checksum,
            restored_checksum,
            top.parent_card_count,
            after_card_count,
        )?;
        let _verified = verify_ownership_restoration(before_cards, after_cards)?;
        let mut frame = self
            .frames
            .pop()
            .ok_or(SubgameStackBoundsError::EmptySubgameStack)?;
        frame.ended_by_concession = ended_by_concession;
        Ok(frame)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_subgame_depth_cap_push_pop_conserved() {
        let cur_depth = kani::any::<u8>();
        let max_depth = kani::any::<u8>();
        let push_res = can_push_subgame_pure(cur_depth, max_depth);
        let valid_cap = max_depth >= 1 && max_depth <= HARD_SUBGAME_DEPTH_CAP;
        assert_eq!(push_res.is_ok(), valid_cap && cur_depth < max_depth);
        if let Ok(next) = push_res {
            assert_eq!(next, cur_depth + 1);
            assert!(next <= max_depth);
        }

        let exp_ck = kani::any::<u64>();
        let got_ck = kani::any::<u64>();
        let exp_cards = kani::any::<u16>();
        let got_cards = kani::any::<u16>();
        let pop_res = try_pop_subgame_pure(cur_depth, exp_ck, got_ck, exp_cards, got_cards);
        let expected_pop_ok = cur_depth > 0 && exp_ck == got_ck && exp_cards == got_cards;
        assert_eq!(pop_res.is_ok(), expected_pop_ok);
        if let Ok(after) = pop_res {
            assert_eq!(after, cur_depth - 1);
        }
    }

    #[kani::proof]
    fn prove_subgame_return_restores_owner_and_life_safe() {
        let before_id = kani::any::<u64>();
        let before_owner = kani::any::<u8>();
        let after_id = kani::any::<u64>();
        let after_owner = kani::any::<u8>();
        let ok =
            verify_ownership_restoration_pair_pure(before_id, before_owner, after_id, after_owner);
        assert_eq!(ok, before_id == after_id && before_owner == after_owner);

        let parent_life = kani::any::<i32>();
        let is_loser = kani::any::<bool>();
        let after_life = resolve_parent_life_after_subgame_pure(
            parent_life,
            SubgameLossPenalty::HalveLifeRoundedUp,
            is_loser,
        );
        if !is_loser {
            assert_eq!(after_life, parent_life);
        } else if parent_life > 0 {
            assert!(after_life < parent_life);
            assert!(after_life >= 0);
        }
    }
}
