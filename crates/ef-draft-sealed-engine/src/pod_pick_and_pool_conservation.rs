//! Pure-integer guards for 8-seat Booster Draft pack rotation (L-R-L ring,
//! zero duplicate picks, exact pack conservation across rounds) and Sealed
//! 40-card deck + sideboard pool conservation (`main + side == total_opened`).
//!
//! Pure-Rust, zero-Bevy, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII.
//! Reuses `crate::draft::{DEFAULT_DRAFT_SEATS, PassDirection}` and
//! `crate::sealed::SEALED_MIN_DECK_SIZE`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::draft::{DEFAULT_DRAFT_SEATS, PassDirection};
use crate::sealed::SEALED_MIN_DECK_SIZE;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const POD_POOL_CONSERVATION_KANI_HARNESS_COUNT: usize = 2;

/// Errors emitted by Draft ring rotation or Sealed pool conservation checks.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PodConservationError {
    #[error("seat index {seat} out of bounds for seat count {seat_count}")]
    SeatOutOfBounds { seat: usize, seat_count: usize },
    #[error("card instance {card_id} not found in seat {seat}'s active pack")]
    CardNotInPack { seat: usize, card_id: u32 },
    #[error("duplicate card instance {card_id} already picked in pod")]
    DuplicatePick { card_id: u32 },
    #[error("duplicate card instance {card_id} detected in sealed pool")]
    DuplicateSealedCard { card_id: u32 },
    #[error("card instance {card_id} missing from expected sealed zone")]
    CardNotInSealedZone { card_id: u32 },
    #[error("sealed deck size {maindeck} below minimum {min_deck}")]
    DeckBelowMinimum { maindeck: usize, min_deck: usize },
    #[error("sealed pool conservation mismatch: main={main} + side={side} != total={total}")]
    PoolConservationMismatch {
        main: usize,
        side: usize,
        total: usize,
    },
    #[error("cannot open next draft round with {remaining} unpicked card(s) still in packs")]
    UnpickedCardsRemaining { remaining: usize },
}

/// Computes the destination seat when passing a pack one hop around the ring.
#[must_use]
pub const fn pass_target_seat_pure(
    seat: usize,
    seat_count: usize,
    direction: PassDirection,
) -> usize {
    if seat_count == 0 {
        return 0;
    }
    let s = seat % seat_count;
    match direction {
        PassDirection::Left => (s + 1) % seat_count,
        PassDirection::Right => (s + seat_count - 1) % seat_count,
    }
}

/// Advances draft pick counters by one card while enforcing exact conservation.
///
/// Returns `(next_cards_in_packs, next_picked, valid)`.
#[must_use]
pub const fn step_draft_pick_pure(
    cards_in_packs: u32,
    picked_so_far: u32,
    total_opened: u32,
) -> (u32, u32, bool) {
    let Some(sum) = cards_in_packs.checked_add(picked_so_far) else {
        return (cards_in_packs, picked_so_far, false);
    };
    if sum != total_opened || cards_in_packs == 0 {
        return (cards_in_packs, picked_so_far, false);
    }
    let Some(next_picked) = picked_so_far.checked_add(1) else {
        return (cards_in_packs, picked_so_far, false);
    };
    (cards_in_packs - 1, next_picked, true)
}

/// Stateful 8-seat booster draft passing ring enforcing zero duplicate picks
/// and exact card conservation across L-R-L rounds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftRingGuard {
    pub seat_count: usize,
    pub round: usize,
    pub total_opened: usize,
    pub active_packs: Vec<Vec<u32>>,
    pub picked_by_seat: Vec<Vec<u32>>,
    pub seen_picked_ids: BTreeSet<u32>,
}

impl DraftRingGuard {
    /// Constructs a new draft ring guard from per-seat initial packs.
    pub fn from_packs(
        round: usize,
        active_packs: Vec<Vec<u32>>,
    ) -> Result<Self, PodConservationError> {
        let seat_count = active_packs.len();
        let mut seen = BTreeSet::new();
        let mut total_opened = 0usize;
        for pack in &active_packs {
            for &id in pack {
                if !seen.insert(id) {
                    return Err(PodConservationError::DuplicatePick { card_id: id });
                }
                total_opened = total_opened.saturating_add(1);
            }
        }
        Ok(Self {
            seat_count,
            round,
            total_opened,
            active_packs,
            picked_by_seat: vec![Vec::new(); seat_count],
            seen_picked_ids: BTreeSet::new(),
        })
    }

    /// Returns the canonical L-R-L pass direction for the current round.
    #[must_use]
    pub const fn current_direction(&self) -> PassDirection {
        PassDirection::for_round(self.round)
    }

    /// Picks `card_id` from `seat`'s active pack, rejecting duplicates globally.
    pub fn pick_card(&mut self, seat: usize, card_id: u32) -> Result<(), PodConservationError> {
        if seat >= self.seat_count {
            return Err(PodConservationError::SeatOutOfBounds {
                seat,
                seat_count: self.seat_count,
            });
        }
        if self.seen_picked_ids.contains(&card_id) {
            return Err(PodConservationError::DuplicatePick { card_id });
        }
        let Some(pos) = self.active_packs[seat].iter().position(|&c| c == card_id) else {
            return Err(PodConservationError::CardNotInPack { seat, card_id });
        };
        let picked = self.active_packs[seat].swap_remove(pos);
        self.picked_by_seat[seat].push(picked);
        let _ = self.seen_picked_ids.insert(picked);
        Ok(())
    }

    /// Passes all active packs simultaneously one hop in `self.current_direction()`.
    #[must_use]
    pub fn rotate_packs(&mut self) -> PassDirection {
        let dir = self.current_direction();
        if self.seat_count <= 1 {
            return dir;
        }
        let mut next_packs = vec![Vec::new(); self.seat_count];
        for (seat, pack) in self.active_packs.drain(..).enumerate() {
            let target = pass_target_seat_pure(seat, self.seat_count, dir);
            next_packs[target] = pack;
        }
        self.active_packs = next_packs;
        dir
    }

    /// Loads the next round's freshly opened packs and increments `round`.
    pub fn open_next_round(
        &mut self,
        new_packs: Vec<Vec<u32>>,
    ) -> Result<(), PodConservationError> {
        let remaining: usize = self.active_packs.iter().map(Vec::len).sum();
        if remaining > 0 {
            return Err(PodConservationError::UnpickedCardsRemaining { remaining });
        }
        if new_packs.len() != self.seat_count {
            return Err(PodConservationError::SeatOutOfBounds {
                seat: new_packs.len(),
                seat_count: self.seat_count,
            });
        }
        let mut seen_all = self.seen_picked_ids.clone();
        for pack in &self.active_packs {
            for &id in pack {
                let _ = seen_all.insert(id);
            }
        }
        let mut added = 0usize;
        for pack in &new_packs {
            for &id in pack {
                if !seen_all.insert(id) {
                    return Err(PodConservationError::DuplicatePick { card_id: id });
                }
                added = added.saturating_add(1);
            }
        }
        self.active_packs = new_packs;
        self.round = self.round.saturating_add(1);
        self.total_opened = self.total_opened.saturating_add(added);
        Ok(())
    }

    /// Returns `true` iff every opened card is accounted for exactly once.
    #[must_use]
    pub fn is_conserved(&self) -> bool {
        let mut unique = BTreeSet::new();
        let mut total = 0usize;
        for pack in &self.active_packs {
            for &id in pack {
                if !unique.insert(id) {
                    return false;
                }
                total = total.saturating_add(1);
            }
        }
        for seat_picks in &self.picked_by_seat {
            for &id in seat_picks {
                if !unique.insert(id) {
                    return false;
                }
                total = total.saturating_add(1);
            }
        }
        total == self.total_opened && DEFAULT_DRAFT_SEATS > 0 && unique.len() == self.total_opened
    }
}

/// Pure-integer Sealed pool counts (`main + side == total_opened`, `main >= 40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPoolCounts {
    pub total_opened: u32,
    pub maindeck: u32,
    pub sideboard: u32,
    pub valid: bool,
}

/// Validates Sealed pool counts against the minimum 40-card deck and total conservation.
#[must_use]
pub const fn validate_sealed_pool_counts_pure(
    total_opened: u32,
    maindeck: u32,
    sideboard: u32,
) -> SealedPoolCounts {
    let min_deck = SEALED_MIN_DECK_SIZE as u32;
    let Some(sum) = maindeck.checked_add(sideboard) else {
        return SealedPoolCounts {
            total_opened,
            maindeck,
            sideboard,
            valid: false,
        };
    };
    let valid = sum == total_opened && maindeck >= min_deck;
    SealedPoolCounts {
        total_opened,
        maindeck,
        sideboard,
        valid,
    }
}

/// Moves `to_main` and `to_side` cards while guaranteeing `main >= 40` and exact conservation.
#[must_use]
pub const fn move_sealed_card_pure(
    main_before: u32,
    side_before: u32,
    to_main: u32,
    to_side: u32,
) -> SealedPoolCounts {
    let Some(total) = main_before.checked_add(side_before) else {
        return SealedPoolCounts {
            total_opened: 0,
            maindeck: main_before,
            sideboard: side_before,
            valid: false,
        };
    };
    if to_side > main_before || to_main > side_before {
        return SealedPoolCounts {
            total_opened: total,
            maindeck: main_before,
            sideboard: side_before,
            valid: false,
        };
    }
    let Some(main_after) = (main_before - to_side).checked_add(to_main) else {
        return SealedPoolCounts {
            total_opened: total,
            maindeck: main_before,
            sideboard: side_before,
            valid: false,
        };
    };
    let Some(side_after) = (side_before - to_main).checked_add(to_side) else {
        return SealedPoolCounts {
            total_opened: total,
            maindeck: main_before,
            sideboard: side_before,
            valid: false,
        };
    };
    validate_sealed_pool_counts_pure(total, main_after, side_after)
}

/// Stateful Sealed pool guard enforcing unique IDs, `main >= 40`, and `main + side == total_opened`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPoolGuard {
    pub total_opened: usize,
    pub maindeck_ids: Vec<u32>,
    pub sideboard_ids: Vec<u32>,
}

impl SealedPoolGuard {
    /// Builds and validates a Sealed pool split.
    pub fn new(
        maindeck_ids: Vec<u32>,
        sideboard_ids: Vec<u32>,
    ) -> Result<Self, PodConservationError> {
        if maindeck_ids.len() < SEALED_MIN_DECK_SIZE {
            return Err(PodConservationError::DeckBelowMinimum {
                maindeck: maindeck_ids.len(),
                min_deck: SEALED_MIN_DECK_SIZE,
            });
        }
        let mut unique = BTreeSet::new();
        for &id in &maindeck_ids {
            if !unique.insert(id) {
                return Err(PodConservationError::DuplicateSealedCard { card_id: id });
            }
        }
        for &id in &sideboard_ids {
            if !unique.insert(id) {
                return Err(PodConservationError::DuplicateSealedCard { card_id: id });
            }
        }
        let total_opened = maindeck_ids.len().saturating_add(sideboard_ids.len());
        Ok(Self {
            total_opened,
            maindeck_ids,
            sideboard_ids,
        })
    }

    /// Moves a card from sideboard to maindeck without violating pool conservation.
    pub fn move_to_main(&mut self, card_id: u32) -> Result<(), PodConservationError> {
        let Some(pos) = self.sideboard_ids.iter().position(|&c| c == card_id) else {
            return Err(PodConservationError::CardNotInSealedZone { card_id });
        };
        let moved = self.sideboard_ids.swap_remove(pos);
        self.maindeck_ids.push(moved);
        self.verify()
    }

    /// Moves a card from maindeck to sideboard while keeping `main >= 40`.
    pub fn move_to_side(&mut self, card_id: u32) -> Result<(), PodConservationError> {
        if self.maindeck_ids.len() <= SEALED_MIN_DECK_SIZE {
            return Err(PodConservationError::DeckBelowMinimum {
                maindeck: self.maindeck_ids.len().saturating_sub(1),
                min_deck: SEALED_MIN_DECK_SIZE,
            });
        }
        let Some(pos) = self.maindeck_ids.iter().position(|&c| c == card_id) else {
            return Err(PodConservationError::CardNotInSealedZone { card_id });
        };
        let moved = self.maindeck_ids.swap_remove(pos);
        self.sideboard_ids.push(moved);
        self.verify()
    }

    /// Verifies minimum deck size, zero duplicates, and exact total conservation.
    pub fn verify(&self) -> Result<(), PodConservationError> {
        if self.maindeck_ids.len() < SEALED_MIN_DECK_SIZE {
            return Err(PodConservationError::DeckBelowMinimum {
                maindeck: self.maindeck_ids.len(),
                min_deck: SEALED_MIN_DECK_SIZE,
            });
        }
        let sum = self
            .maindeck_ids
            .len()
            .saturating_add(self.sideboard_ids.len());
        if sum != self.total_opened {
            return Err(PodConservationError::PoolConservationMismatch {
                main: self.maindeck_ids.len(),
                side: self.sideboard_ids.len(),
                total: self.total_opened,
            });
        }
        Ok(())
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves 8-seat L-R-L passing ring bijectivity and exact draft pick
    /// conservation across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_draft_ring_bijection_and_pick_conservation() {
        let seat: usize = kani::any();
        let round: usize = kani::any();
        let dir = PassDirection::for_round(round);
        let opp = match dir {
            PassDirection::Left => PassDirection::Right,
            PassDirection::Right => PassDirection::Left,
        };
        let hopped = pass_target_seat_pure(seat, DEFAULT_DRAFT_SEATS, dir);
        let returned = pass_target_seat_pure(hopped, DEFAULT_DRAFT_SEATS, opp);
        assert!(hopped < DEFAULT_DRAFT_SEATS);
        assert!(returned == seat % DEFAULT_DRAFT_SEATS);

        let cards_in_packs: u32 = kani::any();
        let picked_so_far: u32 = kani::any();
        let total_opened: u32 = kani::any();
        let (next_packs, next_picked, valid) =
            step_draft_pick_pure(cards_in_packs, picked_so_far, total_opened);
        if valid {
            assert!(next_picked == picked_so_far + 1);
            assert!(next_packs + next_picked == total_opened);
        }
    }

    /// Proves Sealed 40-card minimum deck and exact `main + side == total_opened`
    /// conservation across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_sealed_pool_conservation_and_min_40() {
        let main_before: u32 = kani::any();
        let side_before: u32 = kani::any();
        let to_main: u32 = kani::any();
        let to_side: u32 = kani::any();

        let moved = move_sealed_card_pure(main_before, side_before, to_main, to_side);
        if moved.valid {
            assert!(moved.maindeck >= SEALED_MIN_DECK_SIZE as u32);
            assert!(moved.maindeck + moved.sideboard == moved.total_opened);
            assert!(moved.total_opened == main_before + side_before);
        }
    }
}
