//! 4-seat PvPvE betrayal and extraction escrow settlement invariants.
//!
//! Strictly isolates volatile pending raid-satchel loot (which may be lost or
//! looted on failed extraction or betrayal) from protected player assets:
//! - unloseable starter decks,
//! - banked stash reserves, and
//! - append-only permanent learned GemCAD/Intaglio designs.
//!
//! Also enforces a unanimous 4-seat Ante opt-in gate, applies a deterministic
//! reputation breach penalty to betrayers, and seals a deterministic receipt
//! digest by reusing [`crate::betrayal::derive_secret_token`].

use std::fmt::Write as _;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::betrayal::derive_secret_token;

/// Canonical PvPvE betrayal pod size.
pub const ESCROW_SEAT_COUNT: usize = 4;

/// Reputation deduction applied when a seat executes a betrayal breach.
pub const BETRAYAL_REPUTATION_PENALTY: u32 = 250;

/// Baseline starting reputation for a clean seated raider.
pub const DEFAULT_STARTING_REPUTATION: u32 = 1_000;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const BETRAYAL_ESCROW_KANI_HARNESS_COUNT: usize = 2;

/// Asset slot classification governing lootability during betrayal/extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscrowSlotClass {
    /// Volatile loot carried in the active raid satchel (lost on wipe/betrayal).
    RaidSatchelPending,
    /// Soulbound unloseable starter deck slots.
    StarterDeckProtected,
    /// Already-banked safe stash reserves.
    BankedStashProtected,
    /// Append-only permanently learned GemCAD/Intaglio design blueprints.
    LearnedDesignProtected,
}

impl EscrowSlotClass {
    /// Returns `true` for every protected, non-lootable slot class.
    #[must_use]
    pub const fn is_protected(self) -> bool {
        !matches!(self, Self::RaidSatchelPending)
    }

    /// Returns `true` only for volatile pending raid-satchel loot.
    #[must_use]
    pub const fn can_be_looted(self) -> bool {
        matches!(self, Self::RaidSatchelPending)
    }
}

/// Terminal extraction/betrayal outcome for a single seat in a 4-player pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatExtractionOutcome {
    /// Loyal seat extracted cleanly; pending satchel banks into stash.
    ExtractedCleanly,
    /// Loyal seat wiped without betrayal; pending satchel is forfeited only.
    FailedExtraction,
    /// Loyal seat suffered a betrayal; pending satchel is forfeited/looted only.
    Betrayed,
    /// Betrayer extracted; pending satchel banks, reputation penalty applied.
    BetrayerExtracted,
    /// Betrayer was eliminated; pending satchel is forfeited, reputation penalty applied.
    BetrayerEliminated,
}

/// Per-seat escrow accounting snapshot isolating pending loot from protected assets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatEscrowLedger {
    /// Seat index in `0..4`.
    pub seat_index: u8,
    /// Explicit seat opt-in flag for Ante wagering rules.
    pub ante_opt_in: bool,
    /// Unloseable starter deck card count.
    pub starter_cards_count: u32,
    /// Already-banked stash units protected from raid wipes and betrayal.
    pub banked_stash_units: u32,
    /// Append-only permanently learned GemCAD/Intaglio design count.
    pub learned_designs_count: u32,
    /// Volatile pending loot carried in the raid satchel for the current run.
    pub pending_satchel_units: u32,
    /// Raider reputation score subject to betrayal breach penalties.
    pub reputation_score: u32,
}

impl SeatEscrowLedger {
    /// Returns a clean default ledger for the given seat index.
    #[must_use]
    pub const fn new(seat_index: u8) -> Self {
        Self {
            seat_index,
            ante_opt_in: false,
            starter_cards_count: 100,
            banked_stash_units: 0,
            learned_designs_count: 0,
            pending_satchel_units: 0,
            reputation_score: DEFAULT_STARTING_REPUTATION,
        }
    }
}

/// Validation failures returned by [`settle_pod_betrayal_escrow`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EscrowSettlementError {
    /// Ante rules were requested without unanimous opt-in across all 4 seats.
    #[error(
        "ante mode requires unanimous opt-in: {opted_in_seats}/{required_seats} seats opted in"
    )]
    NonUnanimousAnteOptIn {
        /// Count of seats that explicitly opted into Ante.
        opted_in_seats: u8,
        /// Required unanimous seat count (`4`).
        required_seats: u8,
    },
    /// Supplied betrayer seat index is outside `0..4`.
    #[error("betrayer seat index {seat_index} is out of range for a 4-seat pod")]
    BetrayerOutOfRange {
        /// Invalid betrayer seat index.
        seat_index: u8,
    },
}

/// Outcome of a single loot transfer attempt against a target slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowLootResult {
    /// Targeted slot classification.
    pub slot: EscrowSlotClass,
    /// Units actually transferred (`0` whenever `slot.is_protected()`).
    pub units_looted: u32,
    /// `true` when protection blocked the loot attempt completely.
    pub blocked_by_protection: bool,
}

/// Pure loot-transfer gate ensuring protected slots can never be looted.
#[must_use]
pub const fn resolve_loot_attempt_pure(
    slot: EscrowSlotClass,
    available_units: u32,
    requested_units: u32,
) -> EscrowLootResult {
    if slot.is_protected() {
        EscrowLootResult {
            slot,
            units_looted: 0,
            blocked_by_protection: true,
        }
    } else {
        let units_looted = if requested_units < available_units {
            requested_units
        } else {
            available_units
        };
        EscrowLootResult {
            slot,
            units_looted,
            blocked_by_protection: false,
        }
    }
}

/// Pure per-seat escrow settlement function.
///
/// Guarantees:
/// - `starter_cards_count` is never modified.
/// - `learned_designs_count` is never modified.
/// - `banked_stash_units` is never reduced (only monotonically increases on extraction).
/// - `pending_satchel_units` is always cleared (banked on extraction, lost on failure/betrayal).
/// - Betrayer outcomes deduct [`BETRAYAL_REPUTATION_PENALTY`] with saturation at `0`.
#[must_use]
pub const fn settle_seat_escrow_pure(
    ledger: SeatEscrowLedger,
    outcome: SeatExtractionOutcome,
) -> SeatEscrowLedger {
    match outcome {
        SeatExtractionOutcome::ExtractedCleanly => SeatEscrowLedger {
            banked_stash_units: ledger
                .banked_stash_units
                .saturating_add(ledger.pending_satchel_units),
            pending_satchel_units: 0,
            ..ledger
        },
        SeatExtractionOutcome::FailedExtraction | SeatExtractionOutcome::Betrayed => {
            SeatEscrowLedger {
                pending_satchel_units: 0,
                ..ledger
            }
        }
        SeatExtractionOutcome::BetrayerExtracted => SeatEscrowLedger {
            banked_stash_units: ledger
                .banked_stash_units
                .saturating_add(ledger.pending_satchel_units),
            pending_satchel_units: 0,
            reputation_score: ledger
                .reputation_score
                .saturating_sub(BETRAYAL_REPUTATION_PENALTY),
            ..ledger
        },
        SeatExtractionOutcome::BetrayerEliminated => SeatEscrowLedger {
            pending_satchel_units: 0,
            reputation_score: ledger
                .reputation_score
                .saturating_sub(BETRAYAL_REPUTATION_PENALTY),
            ..ledger
        },
    }
}

/// Counts how many seats in the 4-player pod opted into Ante wagering.
#[must_use]
pub const fn count_ante_opt_ins(seats: &[SeatEscrowLedger; ESCROW_SEAT_COUNT]) -> u8 {
    seats[0].ante_opt_in as u8
        + seats[1].ante_opt_in as u8
        + seats[2].ante_opt_in as u8
        + seats[3].ante_opt_in as u8
}

/// Returns `true` only when all 4 seats unanimously opted into Ante wagering.
#[must_use]
pub const fn check_unanimous_ante_gate(seats: &[SeatEscrowLedger; ESCROW_SEAT_COUNT]) -> bool {
    seats[0].ante_opt_in && seats[1].ante_opt_in && seats[2].ante_opt_in && seats[3].ante_opt_in
}

/// Complete receipt returned by [`settle_pod_betrayal_escrow`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PodEscrowSettlementReceipt {
    /// Session identifier bound into the receipt digest.
    pub session_id: String,
    /// Whether Ante wagering was active after unanimous opt-in verification.
    pub ante_active: bool,
    /// Seat index of the betrayer, if a betrayal occurred.
    pub betrayer_seat: Option<u8>,
    /// Total volatile pending satchel units banked by extracting seats.
    pub total_pending_banked: u64,
    /// Total volatile pending satchel units forfeited due to failed extraction or elimination.
    pub total_pending_forfeited_failed: u64,
    /// Total volatile pending satchel units lost specifically to betrayal.
    pub total_pending_looted_by_betrayal: u64,
    /// Total volatile pending satchel units forfeited or looted.
    pub total_pending_lost_or_looted: u64,
    /// `true` when `pre_pending == total_pending_banked + total_pending_lost_or_looted`.
    pub loot_conserved: bool,
    /// Total starter deck cards lost across the pod (always `0`).
    pub total_starter_cards_lost: u64,
    /// Total banked stash units lost across the pod (always `0`).
    pub total_banked_stash_lost: u64,
    /// Total permanently learned designs lost across the pod (always `0`).
    pub total_learned_designs_lost: u64,
    /// Reputation penalty applied to the betrayer (`0` if no betrayal).
    pub betrayer_reputation_penalty_applied: u32,
    /// Settled per-seat escrow ledgers.
    pub post_seats: [SeatEscrowLedger; ESCROW_SEAT_COUNT],
    /// Deterministic hex digest sealing the settlement outcome.
    pub settlement_digest: String,
}

/// Computes a deterministic, domain-separated settlement digest reusing
/// [`crate::betrayal::derive_secret_token`].
#[must_use]
pub fn compute_escrow_settlement_digest(
    session_id: &str,
    ante_active: bool,
    betrayer_seat: Option<u8>,
    seats: &[SeatEscrowLedger; ESCROW_SEAT_COUNT],
) -> String {
    let mut payload = String::with_capacity(256);
    let _ = write!(
        payload,
        "ESCROW-V2|sid_len={}:{session_id}|ante={}|betrayer={}",
        session_id.len(),
        u8::from(ante_active),
        betrayer_seat.map_or_else(|| "none".to_owned(), |s| s.to_string()),
    );
    for seat in seats {
        let _ = write!(
            payload,
            "|s={}:opt={}:st={}:bk={}:ld={}:pd={}:rp={}",
            seat.seat_index,
            u8::from(seat.ante_opt_in),
            seat.starter_cards_count,
            seat.banked_stash_units,
            seat.learned_designs_count,
            seat.pending_satchel_units,
            seat.reputation_score,
        );
    }
    let meta_seed = u64::from(ante_active) | (u64::from(betrayer_seat.unwrap_or(0xff)) << 8);
    let player = PlayerId(u32::from(betrayer_seat.unwrap_or(0)) + 1);
    derive_secret_token(&payload, player, meta_seed)
}

/// Settles a 4-seat PvPvE pod enforcing unanimous Ante opt-in, betrayal reputation
/// breach penalties, and strict isolation of starter decks, banked stash, and
/// permanently learned GemCAD/Intaglio designs.
pub fn settle_pod_betrayal_escrow(
    session_id: &str,
    ante_requested: bool,
    betrayer_seat: Option<u8>,
    failed_extraction_mask: u8,
    seats: [SeatEscrowLedger; ESCROW_SEAT_COUNT],
) -> Result<PodEscrowSettlementReceipt, EscrowSettlementError> {
    if ante_requested && !check_unanimous_ante_gate(&seats) {
        return Err(EscrowSettlementError::NonUnanimousAnteOptIn {
            opted_in_seats: count_ante_opt_ins(&seats),
            required_seats: u8::try_from(ESCROW_SEAT_COUNT).unwrap_or(4),
        });
    }
    if let Some(seat_idx) = betrayer_seat
        && usize::from(seat_idx) >= ESCROW_SEAT_COUNT
    {
        return Err(EscrowSettlementError::BetrayerOutOfRange {
            seat_index: seat_idx,
        });
    }

    let mut post_seats = seats;
    let mut pre_total_pending = 0u64;
    let mut total_pending_banked = 0u64;
    let mut total_pending_forfeited_failed = 0u64;
    let mut total_pending_looted_by_betrayal = 0u64;
    let mut total_starter_cards_lost = 0u64;
    let mut total_banked_stash_lost = 0u64;
    let mut total_learned_designs_lost = 0u64;
    let mut betrayer_reputation_penalty_applied = 0u32;

    for (idx, before) in seats.iter().enumerate() {
        let idx_u8 = u8::try_from(idx).unwrap_or(0);
        pre_total_pending =
            pre_total_pending.saturating_add(u64::from(before.pending_satchel_units));
        let failed = (failed_extraction_mask & (1u8 << idx_u8)) != 0;
        let outcome = if betrayer_seat == Some(idx_u8) {
            if failed {
                SeatExtractionOutcome::BetrayerEliminated
            } else {
                SeatExtractionOutcome::BetrayerExtracted
            }
        } else if failed {
            SeatExtractionOutcome::FailedExtraction
        } else if betrayer_seat.is_some() {
            SeatExtractionOutcome::Betrayed
        } else {
            SeatExtractionOutcome::ExtractedCleanly
        };

        let after = settle_seat_escrow_pure(*before, outcome);
        match outcome {
            SeatExtractionOutcome::ExtractedCleanly | SeatExtractionOutcome::BetrayerExtracted => {
                total_pending_banked = total_pending_banked.saturating_add(u64::from(
                    after
                        .banked_stash_units
                        .saturating_sub(before.banked_stash_units),
                ));
            }
            SeatExtractionOutcome::FailedExtraction | SeatExtractionOutcome::BetrayerEliminated => {
                total_pending_forfeited_failed = total_pending_forfeited_failed
                    .saturating_add(u64::from(before.pending_satchel_units));
            }
            SeatExtractionOutcome::Betrayed => {
                total_pending_looted_by_betrayal = total_pending_looted_by_betrayal
                    .saturating_add(u64::from(before.pending_satchel_units));
            }
        }
        if betrayer_seat == Some(idx_u8) {
            betrayer_reputation_penalty_applied = before
                .reputation_score
                .saturating_sub(after.reputation_score);
        }
        total_starter_cards_lost = total_starter_cards_lost.saturating_add(u64::from(
            before
                .starter_cards_count
                .saturating_sub(after.starter_cards_count),
        ));
        total_banked_stash_lost = total_banked_stash_lost.saturating_add(u64::from(
            before
                .banked_stash_units
                .saturating_sub(after.banked_stash_units),
        ));
        total_learned_designs_lost = total_learned_designs_lost.saturating_add(u64::from(
            before
                .learned_designs_count
                .saturating_sub(after.learned_designs_count),
        ));
        post_seats[idx] = after;
    }

    let total_pending_lost_or_looted =
        total_pending_forfeited_failed.saturating_add(total_pending_looted_by_betrayal);
    let loot_conserved =
        pre_total_pending == total_pending_banked.saturating_add(total_pending_lost_or_looted);

    let settlement_digest =
        compute_escrow_settlement_digest(session_id, ante_requested, betrayer_seat, &post_seats);

    Ok(PodEscrowSettlementReceipt {
        session_id: session_id.to_owned(),
        ante_active: ante_requested,
        betrayer_seat,
        total_pending_banked,
        total_pending_forfeited_failed,
        total_pending_looted_by_betrayal,
        total_pending_lost_or_looted,
        loot_conserved,
        total_starter_cards_lost,
        total_banked_stash_lost,
        total_learned_designs_lost,
        betrayer_reputation_penalty_applied,
        post_seats,
        settlement_digest,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// betrayal or failed extraction never reduces starter decks, banked stash,
    /// or permanently learned GemCAD/Intaglio designs.
    #[kani::proof]
    fn proof_betrayal_or_failed_extraction_never_reduces_protected_assets() {
        let before = SeatEscrowLedger {
            seat_index: kani::any(),
            ante_opt_in: kani::any(),
            starter_cards_count: kani::any(),
            banked_stash_units: kani::any(),
            learned_designs_count: kani::any(),
            pending_satchel_units: kani::any(),
            reputation_score: kani::any(),
        };
        let outcome_selector: u8 = kani::any();
        let outcome = match outcome_selector % 5 {
            0 => SeatExtractionOutcome::ExtractedCleanly,
            1 => SeatExtractionOutcome::FailedExtraction,
            2 => SeatExtractionOutcome::Betrayed,
            3 => SeatExtractionOutcome::BetrayerExtracted,
            _ => SeatExtractionOutcome::BetrayerEliminated,
        };
        let after = settle_seat_escrow_pure(before, outcome);
        assert!(after.starter_cards_count >= before.starter_cards_count);
        assert!(after.banked_stash_units >= before.banked_stash_units);
        assert!(after.learned_designs_count >= before.learned_designs_count);
        assert!(after.pending_satchel_units == 0);
    }

    /// Unconditional proof (zero assumption escapes):
    /// a betrayer can never loot starter-protected, banked-stash, or learned-design slots.
    #[kani::proof]
    fn proof_betrayer_cannot_loot_protected_slots() {
        let available: u32 = kani::any();
        let requested: u32 = kani::any();
        let slot_selector: u8 = kani::any();
        let slot = match slot_selector % 4 {
            0 => EscrowSlotClass::RaidSatchelPending,
            1 => EscrowSlotClass::StarterDeckProtected,
            2 => EscrowSlotClass::BankedStashProtected,
            _ => EscrowSlotClass::LearnedDesignProtected,
        };
        let res = resolve_loot_attempt_pure(slot, available, requested);
        if slot.is_protected() {
            assert!(res.units_looted == 0);
            assert!(res.blocked_by_protection);
        } else {
            assert!(res.units_looted <= available);
            assert!(res.units_looted <= requested);
            assert!(!res.blocked_by_protection);
        }
    }
}
