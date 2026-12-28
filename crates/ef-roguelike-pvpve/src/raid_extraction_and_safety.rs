//! 4-seat PvPvE extraction-shooter raid settlement strictly isolating pending
//! raid-satchel loot from unloseable starter decks, banked stash, and
//! append-only permanent learned GemCAD/Intaglio designs.
//!
//! Pure-integer, zero-Bevy, offline-only, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, and strictly pure ASCII. Reuses `ef_core::digest::fnv1a_64`.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const RAID_SAFETY_KANI_HARNESS_COUNT: usize = 2;

/// Seat count in a standard 4-player PvPvE extraction raid.
pub const RAID_SEAT_COUNT: usize = 4;

/// Validation errors returned by checked PvPvE raid safety helpers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
pub enum RaidSafetyError {
    /// Design slot index is outside the 64-bit learned-design bitmask (`0..64`).
    #[error("learned design slot {slot} is out of range (expected 0..64)")]
    DesignSlotOutOfRange { slot: u8 },
    /// Seat index is outside `0..RAID_SEAT_COUNT` (`0..4`).
    #[error("raid seat index {seat_index} is out of range (expected 0..{RAID_SEAT_COUNT})")]
    SeatIndexOutOfRange { seat_index: u8 },
    /// Duplicate `seat_index` detected inside a 4-seat raid settlement batch.
    #[error("duplicate raid seat index {seat_index} in 4-seat settlement")]
    DuplicateSeatIndex { seat_index: u8 },
}

/// Terminal outcome for one seat at the end of a PvPvE extraction raid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidSeatOutcome {
    /// Seat extracted safely: pending raid-satchel materials bank permanently.
    Extracted,
    /// Seat was eliminated: pending raid-satchel materials forfeit only.
    Eliminated,
    /// Seat was betrayed: pending raid-satchel materials forfeit only.
    Betrayed,
}

/// Persistent vault + pending raid-satchel state for a single PvPvE raider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaidSeatVaultState {
    /// Seat ordinal (`0..4`).
    pub seat_index: u8,
    /// Unloseable starter deck count (never reduced by any raid outcome).
    pub starter_decks_count: u32,
    /// Append-only bitmask of permanently learned GemCAD/Intaglio designs.
    pub learned_design_mask: u64,
    /// Safely banked materials (never reduced by any raid outcome).
    pub banked_materials: u64,
    /// Pending unbanked raid-satchel materials currently at risk.
    pub pending_raid_materials: u64,
    /// Cumulative pending raid materials lost on eliminated/betrayed raids.
    pub forfeited_raid_materials: u64,
}

impl RaidSeatVaultState {
    /// Initializes a fresh seat protecting `starter_decks_count` starter decks.
    #[must_use]
    pub const fn new(seat_index: u8, starter_decks_count: u32) -> Self {
        Self {
            seat_index,
            starter_decks_count,
            learned_design_mask: 0,
            banked_materials: 0,
            pending_raid_materials: 0,
            forfeited_raid_materials: 0,
        }
    }

    /// Number of permanently learned distinct designs (`learned_design_mask.count_ones()`).
    #[must_use]
    pub const fn learned_design_count(&self) -> u32 {
        self.learned_design_mask.count_ones()
    }

    /// Checked append-only design learning rejecting `slot >= 64`.
    pub const fn try_with_learned_design(self, slot: u8) -> Result<Self, RaidSafetyError> {
        if slot >= 64 {
            return Err(RaidSafetyError::DesignSlotOutOfRange { slot });
        }
        Ok(Self {
            learned_design_mask: self.learned_design_mask | (1_u64 << slot),
            ..self
        })
    }

    /// Permanently learns design slot `slot` (`0..64`, strictly append-only).
    ///
    /// Out-of-range slots (`>= 64`) leave the mask unchanged; use
    /// [`Self::try_with_learned_design`] to fail closed explicitly.
    #[must_use]
    pub const fn with_learned_design(self, slot: u8) -> Self {
        match self.try_with_learned_design(slot) {
            Ok(updated) => updated,
            Err(_) => self,
        }
    }
}

/// Settles one raider's terminal outcome while unconditionally preserving
/// starter decks, banked stash, and permanently learned gem designs.
#[must_use]
pub const fn settle_raid_seat_outcome(
    seat: RaidSeatVaultState,
    outcome: RaidSeatOutcome,
) -> RaidSeatVaultState {
    match outcome {
        RaidSeatOutcome::Extracted => RaidSeatVaultState {
            seat_index: seat.seat_index,
            starter_decks_count: seat.starter_decks_count,
            learned_design_mask: seat.learned_design_mask,
            banked_materials: seat
                .banked_materials
                .saturating_add(seat.pending_raid_materials),
            pending_raid_materials: 0,
            forfeited_raid_materials: seat.forfeited_raid_materials,
        },
        RaidSeatOutcome::Eliminated | RaidSeatOutcome::Betrayed => RaidSeatVaultState {
            seat_index: seat.seat_index,
            starter_decks_count: seat.starter_decks_count,
            learned_design_mask: seat.learned_design_mask,
            banked_materials: seat.banked_materials,
            pending_raid_materials: 0,
            forfeited_raid_materials: seat
                .forfeited_raid_materials
                .saturating_add(seat.pending_raid_materials),
        },
    }
}

/// Auditable settlement summary for a complete 4-seat PvPvE extraction raid.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FourSeatRaidSettlementReport {
    /// Post-settlement state for all four seats.
    pub seats: [RaidSeatVaultState; RAID_SEAT_COUNT],
    /// Outcomes recorded for each seat.
    pub outcomes: [RaidSeatOutcome; RAID_SEAT_COUNT],
    /// Total starter decks lost (mathematically guaranteed `0`).
    pub starters_lost: u32,
    /// Total permanent learned designs lost (mathematically guaranteed `0`).
    pub learned_designs_lost: u32,
    /// Total pending raid materials banked across extracted seats.
    pub total_materials_banked: u64,
    /// Total pending raid materials forfeited across eliminated/betrayed seats.
    pub total_materials_forfeited: u64,
    /// Deterministic 16-hex FNV-1a digest reusing `ef_core::digest::fnv1a_64`.
    pub settlement_digest_hex: String,
}

/// Settles all four seats in a PvPvE extraction raid deterministically.
///
/// Rejects out-of-range (`>= 4`) or duplicate `seat_index` entries fail-closed.
pub fn settle_four_seat_raid(
    before: [RaidSeatVaultState; RAID_SEAT_COUNT],
    outcomes: [RaidSeatOutcome; RAID_SEAT_COUNT],
) -> Result<FourSeatRaidSettlementReport, RaidSafetyError> {
    let mut seen_mask = 0_u8;
    for seat in &before {
        if usize::from(seat.seat_index) >= RAID_SEAT_COUNT {
            return Err(RaidSafetyError::SeatIndexOutOfRange {
                seat_index: seat.seat_index,
            });
        }
        let bit = 1_u8 << seat.seat_index;
        if (seen_mask & bit) != 0 {
            return Err(RaidSafetyError::DuplicateSeatIndex {
                seat_index: seat.seat_index,
            });
        }
        seen_mask |= bit;
    }

    let mut after = before;
    let mut total_materials_banked = 0_u64;
    let mut total_materials_forfeited = 0_u64;
    let mut digest_buf = String::from("PVPVE-RAID-4P:");

    for i in 0..RAID_SEAT_COUNT {
        let next = settle_raid_seat_outcome(before[i], outcomes[i]);
        let banked_delta = next
            .banked_materials
            .saturating_sub(before[i].banked_materials);
        let forfeit_delta = next
            .forfeited_raid_materials
            .saturating_sub(before[i].forfeited_raid_materials);
        total_materials_banked = total_materials_banked.saturating_add(banked_delta);
        total_materials_forfeited = total_materials_forfeited.saturating_add(forfeit_delta);
        digest_buf.push_str(&format!(
            "{}:{:?}:{}:{:016x}:{}:{};",
            next.seat_index,
            outcomes[i],
            next.starter_decks_count,
            next.learned_design_mask,
            next.banked_materials,
            next.forfeited_raid_materials
        ));
        after[i] = next;
    }

    let settlement_digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));

    Ok(FourSeatRaidSettlementReport {
        seats: after,
        outcomes,
        starters_lost: 0,
        learned_designs_lost: 0,
        total_materials_banked,
        total_materials_forfeited,
        settlement_digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: eliminated or betrayed raids never touch starter decks,
    /// banked stash, or permanently learned designs.
    #[kani::proof]
    fn proof_failed_or_betrayed_raid_preserves_starters_and_designs() {
        let seat = RaidSeatVaultState {
            seat_index: kani::any(),
            starter_decks_count: kani::any(),
            learned_design_mask: kani::any(),
            banked_materials: kani::any(),
            pending_raid_materials: kani::any(),
            forfeited_raid_materials: kani::any(),
        };
        let betrayed: bool = kani::any();
        let outcome = if betrayed {
            RaidSeatOutcome::Betrayed
        } else {
            RaidSeatOutcome::Eliminated
        };
        let after = settle_raid_seat_outcome(seat, outcome);
        assert_eq!(after.starter_decks_count, seat.starter_decks_count);
        assert_eq!(after.learned_design_mask, seat.learned_design_mask);
        assert_eq!(after.banked_materials, seat.banked_materials);
        assert_eq!(after.pending_raid_materials, 0);
    }

    /// Zero-escape proof: banked stash is strictly non-decreasing on successful extract.
    #[kani::proof]
    fn proof_successful_extract_banked_stash_non_decreasing() {
        let seat = RaidSeatVaultState {
            seat_index: kani::any(),
            starter_decks_count: kani::any(),
            learned_design_mask: kani::any(),
            banked_materials: kani::any(),
            pending_raid_materials: kani::any(),
            forfeited_raid_materials: kani::any(),
        };
        let after = settle_raid_seat_outcome(seat, RaidSeatOutcome::Extracted);
        assert!(after.banked_materials >= seat.banked_materials);
        assert_eq!(after.starter_decks_count, seat.starter_decks_count);
        assert_eq!(after.learned_design_mask, seat.learned_design_mask);
        assert_eq!(after.pending_raid_materials, 0);
    }
}
