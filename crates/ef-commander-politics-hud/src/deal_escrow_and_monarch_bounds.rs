//! Pure-integer political deal duration/expiration bounds, goad targeting
//! invariants, and Monarch/Initiative single-holder conservation guards.
//!
//! Zero-Bevy (`default = []`), `#![forbid(unsafe_code)]`, pure integer, zero
//! floats, zero `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and
//! pure ASCII. Reuses `crate::hash_digest`, `crate::DEFAULT_COMMANDER_SEATS`,
//! and `crate::trackers::SpecialTrackersState`.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{DEFAULT_COMMANDER_SEATS, hash_digest, trackers::SpecialTrackersState};

/// Minimum legal duration in turns for a bounded political deal or goad.
pub const MIN_DEAL_DURATION_TURNS: u32 = 1;

/// Maximum legal duration in turns for a bounded political deal or goad.
pub const MAX_DEAL_DURATION_TURNS: u32 = 12;

/// Validation failures emitted by politics deal, goad, and crown guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum DealBoundsError {
    #[error(
        "deal duration {turns} turns outside [{MIN_DEAL_DURATION_TURNS}, {MAX_DEAL_DURATION_TURNS}]"
    )]
    InvalidDuration { turns: u32 },
    #[error("seat {seat} out of bounds for {seat_count}-seat pod")]
    SeatOutOfBounds { seat: u8, seat_count: u8 },
    #[error("self-goad disallowed on seat {seat}")]
    SelfGoadDisallowed { seat: u8 },
    #[error("deal participants must be distinct (seat {seat})")]
    SelfDealDisallowed { seat: u8 },
}

/// Validates a bounded political deal duration (`1..=12` turns).
///
/// # Errors
///
/// Returns [`DealBoundsError::InvalidDuration`] when outside `1..=12`.
pub const fn validate_deal_duration_pure(turns: u32) -> Result<u32, DealBoundsError> {
    if turns < MIN_DEAL_DURATION_TURNS || turns > MAX_DEAL_DURATION_TURNS {
        return Err(DealBoundsError::InvalidDuration { turns });
    }
    Ok(turns)
}

/// Overflow-safe expiration predicate for deals and goads.
/// Returns `true` when `current_turn >= created_turn + duration_turns`.
#[must_use]
pub const fn is_deal_expired_pure(
    created_turn: u32,
    duration_turns: u32,
    current_turn: u32,
) -> bool {
    current_turn >= created_turn.saturating_add(duration_turns)
}

/// Bounded political deal record tracked for deterministic expiry cleanup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoundedDealRecord {
    pub deal_id: u64,
    pub proposer_seat: u8,
    pub counterparty_seat: u8,
    pub created_turn: u32,
    pub duration_turns: u32,
}

impl BoundedDealRecord {
    /// Constructs a validated bounded deal between two distinct seats.
    ///
    /// # Errors
    ///
    /// Rejects self-deals, out-of-bounds seats, and invalid durations.
    pub const fn new(
        deal_id: u64,
        proposer_seat: u8,
        counterparty_seat: u8,
        seat_count: u8,
        created_turn: u32,
        duration_turns: u32,
    ) -> Result<Self, DealBoundsError> {
        if proposer_seat >= seat_count {
            return Err(DealBoundsError::SeatOutOfBounds {
                seat: proposer_seat,
                seat_count,
            });
        }
        if counterparty_seat >= seat_count {
            return Err(DealBoundsError::SeatOutOfBounds {
                seat: counterparty_seat,
                seat_count,
            });
        }
        if proposer_seat == counterparty_seat {
            return Err(DealBoundsError::SelfDealDisallowed {
                seat: proposer_seat,
            });
        }
        let duration_turns = match validate_deal_duration_pure(duration_turns) {
            Ok(d) => d,
            Err(err) => return Err(err),
        };
        Ok(Self {
            deal_id,
            proposer_seat,
            counterparty_seat,
            created_turn,
            duration_turns,
        })
    }
}

/// Removes all expired deals at `current_turn`, returning the count purged.
pub fn purge_expired_deals(deals: &mut Vec<BoundedDealRecord>, current_turn: u32) -> usize {
    let before = deals.len();
    deals.retain(|d| !is_deal_expired_pure(d.created_turn, d.duration_turns, current_turn));
    before.saturating_sub(deals.len())
}

/// Validates a goad assignment: both seats must be valid and self-goad is disallowed.
///
/// # Errors
///
/// Returns [`DealBoundsError`] for out-of-bounds seats or self-goad attempts.
pub const fn validate_goad_cast_pure(
    goader_seat: u8,
    target_seat: u8,
    seat_count: u8,
) -> Result<(), DealBoundsError> {
    if goader_seat >= seat_count {
        return Err(DealBoundsError::SeatOutOfBounds {
            seat: goader_seat,
            seat_count,
        });
    }
    if target_seat >= seat_count {
        return Err(DealBoundsError::SeatOutOfBounds {
            seat: target_seat,
            seat_count,
        });
    }
    if goader_seat == target_seat {
        return Err(DealBoundsError::SelfGoadDisallowed { seat: goader_seat });
    }
    Ok(())
}

/// Returns `true` when a goaded creature attacking `chosen_defender` obeys the
/// non-goader rule (must attack someone other than `goader_seat` whenever able).
#[must_use]
pub const fn is_goaded_attack_legal_pure(
    attacker_seat: u8,
    goader_seat: u8,
    chosen_defender: u8,
    has_non_goader_target: bool,
) -> bool {
    if chosen_defender == attacker_seat {
        return false;
    }
    if has_non_goader_target {
        chosen_defender != goader_seat
    } else {
        chosen_defender == goader_seat
    }
}

/// Active bounded goad binding between `goader_seat` and `target_seat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoadBinding {
    pub goader_seat: u8,
    pub target_seat: u8,
    pub created_turn: u32,
    pub duration_turns: u32,
}

impl GoadBinding {
    /// Creates a validated bounded goad binding (`1..=12` turns, no self-goad).
    ///
    /// # Errors
    ///
    /// Rejects invalid seats, self-goad, and invalid duration.
    pub const fn new(
        goader_seat: u8,
        target_seat: u8,
        seat_count: u8,
        created_turn: u32,
        duration_turns: u32,
    ) -> Result<Self, DealBoundsError> {
        if let Err(err) = validate_goad_cast_pure(goader_seat, target_seat, seat_count) {
            return Err(err);
        }
        let duration_turns = match validate_deal_duration_pure(duration_turns) {
            Ok(d) => d,
            Err(err) => return Err(err),
        };
        Ok(Self {
            goader_seat,
            target_seat,
            created_turn,
            duration_turns,
        })
    }
}

/// Removes all expired goad bindings at `current_turn`, returning the count cleared.
pub fn clear_expired_goads(goads: &mut Vec<GoadBinding>, current_turn: u32) -> usize {
    let before = goads.len();
    goads.retain(|g| !is_deal_expired_pure(g.created_turn, g.duration_turns, current_turn));
    before.saturating_sub(goads.len())
}

/// Counts active crown holders encoded in a seat bitmask (`0..=8` seats).
#[must_use]
pub const fn count_crown_holders_pure(holder_mask: u8) -> u32 {
    holder_mask.count_ones()
}

/// Returns an exclusive single-holder bitmask for `next_holder` (`count_ones() == 1`).
///
/// # Errors
///
/// Returns [`DealBoundsError::SeatOutOfBounds`] if `next_holder >= seat_count` or `seat_count > 8`.
pub const fn assign_crown_exclusive_pure(
    next_holder: u8,
    seat_count: u8,
) -> Result<u8, DealBoundsError> {
    if seat_count == 0 || seat_count > 8 || next_holder >= seat_count {
        return Err(DealBoundsError::SeatOutOfBounds {
            seat: next_holder,
            seat_count,
        });
    }
    Ok(1_u8 << next_holder)
}

/// Transfers a crown (Monarch or Initiative) exclusively to `attacker` when
/// unblocked combat damage (`> 0`) hits the current holder. Preserves the
/// invariant `count_ones() <= 1` unconditionally.
#[must_use]
pub const fn transfer_crown_on_damage_pure(
    current_mask: u8,
    attacker: u8,
    defender: u8,
    damage: u32,
    seat_count: u8,
) -> u8 {
    if seat_count == 0 || seat_count > 8 || attacker >= seat_count || defender >= seat_count {
        return if current_mask.count_ones() <= 1 {
            current_mask
        } else {
            0
        };
    }
    let valid_mask = if current_mask.count_ones() <= 1 {
        current_mask
    } else {
        // Fail closed on corrupted multi-holder input mask.
        0
    };
    if damage > 0 && valid_mask == (1_u8 << defender) {
        1_u8 << attacker
    } else {
        valid_mask
    }
}

/// Verifies Monarch and Initiative on [`SpecialTrackersState`] each name at most
/// one valid seat holder across `0..seat_count`.
#[must_use]
pub fn verify_trackers_crown_conservation(trackers: &SpecialTrackersState, seat_count: u8) -> bool {
    let monarch_ok = trackers.monarch.is_none_or(|seat| seat < seat_count);
    let initiative_ok = trackers.initiative.is_none_or(|seat| seat < seat_count);
    monarch_ok && initiative_ok
}

/// Computes a deterministic digest over bounded deals, goads, and crown masks
/// reusing [`crate::hash_digest`].
#[must_use]
pub fn compute_politics_bounds_digest(
    deals: &[BoundedDealRecord],
    goads: &[GoadBinding],
    monarch_mask: u8,
    initiative_mask: u8,
) -> u64 {
    let mut parts = Vec::with_capacity(deals.len() + goads.len() + 2);
    parts.push(format!(
        "seats:{DEFAULT_COMMANDER_SEATS}:m={monarch_mask}:i={initiative_mask}"
    ));
    for d in deals {
        parts.push(format!(
            "d:{}:{}:{}:{}:{}",
            d.deal_id, d.proposer_seat, d.counterparty_seat, d.created_turn, d.duration_turns
        ));
    }
    for g in goads {
        parts.push(format!(
            "g:{}:{}:{}:{}",
            g.goader_seat, g.target_seat, g.created_turn, g.duration_turns
        ));
    }
    hash_digest(&parts)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_deal_expiration_and_self_goad_rejected() {
        let dur: u32 = kani::any();
        let dur_res = validate_deal_duration_pure(dur);
        assert_eq!(
            dur_res.is_ok(),
            dur >= MIN_DEAL_DURATION_TURNS && dur <= MAX_DEAL_DURATION_TURNS
        );

        let seat: u8 = kani::any::<u8>() % 4;
        assert!(matches!(
            validate_goad_cast_pure(seat, seat, 4),
            Err(DealBoundsError::SelfGoadDisallowed { .. })
        ));

        let created: u32 = kani::any();
        let cur: u32 = kani::any();
        let exp = is_deal_expired_pure(created, dur, cur);
        assert_eq!(exp, cur >= created.saturating_add(dur));
    }

    #[kani::proof]
    fn kani_crown_holder_conservation_at_most_one() {
        let current_mask: u8 = kani::any();
        let attacker: u8 = kani::any();
        let defender: u8 = kani::any();
        let damage: u32 = kani::any();

        let next = transfer_crown_on_damage_pure(current_mask, attacker, defender, damage, 4);
        assert!(count_crown_holders_pure(next) <= 1);

        let next_holder: u8 = kani::any();
        if let Ok(mask) = assign_crown_exclusive_pure(next_holder, 4) {
            assert_eq!(count_crown_holders_pure(mask), 1);
            assert!(next_holder < 4);
        }
    }
}
