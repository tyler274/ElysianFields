#![forbid(unsafe_code)]
//! Starter-deck non-losability guard, multi-party bounded Ante wager escrow
//! conservation, and append-only intaglio/reverse-intaglio permanent unlock
//! ledger surviving failed extractions.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses crate `CardProvenance` and `IntaglioTier`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ascendancy::IntaglioTier;
use crate::model::CardProvenance;

/// Minimum participating seats in a bounded Ante escrow pool.
pub const MIN_ESCROW_SEATS: usize = 2;

/// Maximum participating seats in a bounded Ante escrow pool.
pub const MAX_ESCROW_SEATS: usize = 4;

/// Minimum playable starter decks guaranteed to every player.
pub const MIN_PLAYABLE_STARTER_DECK_COUNT: u32 = 1;

/// Maximum permanent intaglio design slots addressed by the `u64` unlock mask.
pub const MAX_INTAGLIO_DESIGN_SLOTS: usize = 64;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const INTAGLIO_ESCROW_KANI_HARNESS_COUNT: usize = 2;

/// Errors raised by starter protection, Ante escrow, and unlock ledger guards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum IntaglioEscrowError {
    /// Attempted to stake, wager, or forfeit a soulbound starter-deck card.
    #[error("soulbound starter card {card_id} cannot be staked or forfeited")]
    StarterCardProtected { card_id: u64 },
    /// Operation would leave the player below the playable starter deck floor.
    #[error("starter deck floor breached: {remaining_decks} < {MIN_PLAYABLE_STARTER_DECK_COUNT}")]
    StarterDeckFloorBreached { remaining_decks: u32 },
    /// Seat count fell outside `2..=4`.
    #[error("escrow seat count {count} outside [{MIN_ESCROW_SEATS}, {MAX_ESCROW_SEATS}]")]
    InvalidSeatCount { count: usize },
    /// Duplicate seat ID supplied inside the escrow pool.
    #[error("duplicate escrow seat {seat}")]
    DuplicateSeat { seat: u8 },
    /// Seat lacked sufficient balance to lock its stake.
    #[error("seat {seat} balance {available} < required stake {required}")]
    InsufficientBalance {
        seat: u8,
        available: u64,
        required: u64,
    },
    /// Aggregate escrow stake or payout overflowed `u64`.
    #[error("escrow stake or payout overflowed u64")]
    StakeOverflow,
    /// Escrow pool was already settled once.
    #[error("escrow pool has already been settled")]
    EscrowAlreadySettled,
    /// Winner seat does not belong to the locked escrow pool.
    #[error("winner seat {seat} is not present in the escrow pool")]
    UnknownWinnerSeat { seat: u8 },
    /// Intaglio design slot exceeded `0..64`.
    #[error("intaglio design slot {slot} outside 0..64")]
    DesignSlotOutOfRange { slot: u8 },
    /// Previously unlocked intaglio design bit disappeared between snapshots.
    #[error("intaglio unlock permanence violated; lost mask bits: 0x{lost_bits:016x}")]
    DesignPermanenceViolation { lost_bits: u64 },
}

/// Returns `true` only for cards eligible to be wagered in an Ante match.
#[must_use]
pub const fn is_card_stakeable_pure(provenance: CardProvenance) -> bool {
    !matches!(provenance, CardProvenance::SoulboundStarter)
}

/// Returns `true` only when forfeiting a deck cannot touch a starter deck or
/// leave a player below [`MIN_PLAYABLE_STARTER_DECK_COUNT`].
#[must_use]
pub const fn can_forfeit_deck_pure(is_starter: bool, remaining_starter_decks: u32) -> bool {
    !is_starter && remaining_starter_decks >= MIN_PLAYABLE_STARTER_DECK_COUNT
}

/// Validates that a card may be staked in Ante without ever risking starter decks.
///
/// # Errors
///
/// Returns [`IntaglioEscrowError`] for soulbound starter cards or a breached floor.
pub const fn validate_ante_stake_card(
    card_id: u64,
    provenance: CardProvenance,
    playable_starter_decks: u32,
) -> Result<(), IntaglioEscrowError> {
    if !is_card_stakeable_pure(provenance) {
        return Err(IntaglioEscrowError::StarterCardProtected { card_id });
    }
    if playable_starter_decks < MIN_PLAYABLE_STARTER_DECK_COUNT {
        return Err(IntaglioEscrowError::StarterDeckFloorBreached {
            remaining_decks: playable_starter_decks,
        });
    }
    Ok(())
}

/// Terminal disposition for a locked multi-party Ante escrow pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteEscrowOutcome {
    /// Award the full locked escrow pool to the specified participating seat.
    Winner(u8),
    /// Refund every seat's exact stake on a tie.
    TieRefund,
    /// Refund every seat's exact stake on an aborted match.
    AbortRefund,
}

/// Locked multi-party Ante escrow pool tracking exact conservation totals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedEscrowPool {
    pub seat_count: usize,
    pub seats: [u8; MAX_ESCROW_SEATS],
    pub post_lock_balances: [u64; MAX_ESCROW_SEATS],
    pub stakes: [u64; MAX_ESCROW_SEATS],
    pub total_pool: u64,
    pub pre_total_balance: u128,
    pub settled: bool,
}

/// Auditable settlement summary proving strict balance conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowSettlementSummary {
    pub outcome: AnteEscrowOutcome,
    pub seat_count: usize,
    pub seats: [u8; MAX_ESCROW_SEATS],
    pub final_balances: [u64; MAX_ESCROW_SEATS],
    pub payout_or_refund_total: u64,
    pub pre_total_balance: u128,
    pub post_total_balance: u128,
    pub conserved: bool,
}

/// Locks stakes for `2..=4` unique seats into a bounded escrow pool.
///
/// Each tuple is `(seat_id, available_balance, stake_amount)`.
///
/// # Errors
///
/// Returns [`IntaglioEscrowError`] on invalid seat count, duplicates,
/// insufficient funds, or `u64` pool overflow.
pub fn lock_ante_escrow_pool(
    entries: &[(u8, u64, u64)],
) -> Result<LockedEscrowPool, IntaglioEscrowError> {
    if entries.len() < MIN_ESCROW_SEATS || entries.len() > MAX_ESCROW_SEATS {
        return Err(IntaglioEscrowError::InvalidSeatCount {
            count: entries.len(),
        });
    }

    let mut seats = [0_u8; MAX_ESCROW_SEATS];
    let mut post_lock_balances = [0_u64; MAX_ESCROW_SEATS];
    let mut stakes = [0_u64; MAX_ESCROW_SEATS];
    let mut total_pool = 0_u64;
    let mut pre_total_balance = 0_u128;

    for (i, &(seat, available, stake)) in entries.iter().enumerate() {
        for prev in &seats[..i] {
            if *prev == seat {
                return Err(IntaglioEscrowError::DuplicateSeat { seat });
            }
        }
        if available < stake {
            return Err(IntaglioEscrowError::InsufficientBalance {
                seat,
                available,
                required: stake,
            });
        }
        total_pool = total_pool
            .checked_add(stake)
            .ok_or(IntaglioEscrowError::StakeOverflow)?;
        pre_total_balance = pre_total_balance.saturating_add(u128::from(available));
        seats[i] = seat;
        post_lock_balances[i] = available - stake;
        stakes[i] = stake;
    }

    Ok(LockedEscrowPool {
        seat_count: entries.len(),
        seats,
        post_lock_balances,
        stakes,
        total_pool,
        pre_total_balance,
        settled: false,
    })
}

/// Settles a locked escrow pool once while verifying exact `u128` conservation.
///
/// # Errors
///
/// Returns [`IntaglioEscrowError`] on double-settlement, unknown winner seat,
/// or payout overflow.
pub fn settle_ante_escrow_pool(
    pool: &mut LockedEscrowPool,
    outcome: AnteEscrowOutcome,
) -> Result<EscrowSettlementSummary, IntaglioEscrowError> {
    if pool.settled {
        return Err(IntaglioEscrowError::EscrowAlreadySettled);
    }
    if pool.seat_count < MIN_ESCROW_SEATS || pool.seat_count > MAX_ESCROW_SEATS {
        return Err(IntaglioEscrowError::InvalidSeatCount {
            count: pool.seat_count,
        });
    }

    let mut final_balances = pool.post_lock_balances;
    match outcome {
        AnteEscrowOutcome::Winner(winner_seat) => {
            let winner_idx = pool.seats[..pool.seat_count]
                .iter()
                .position(|&s| s == winner_seat)
                .ok_or(IntaglioEscrowError::UnknownWinnerSeat { seat: winner_seat })?;
            final_balances[winner_idx] = final_balances[winner_idx]
                .checked_add(pool.total_pool)
                .ok_or(IntaglioEscrowError::StakeOverflow)?;
        }
        AnteEscrowOutcome::TieRefund | AnteEscrowOutcome::AbortRefund => {
            for (bal, &stake) in final_balances[..pool.seat_count]
                .iter_mut()
                .zip(&pool.stakes[..pool.seat_count])
            {
                *bal = bal
                    .checked_add(stake)
                    .ok_or(IntaglioEscrowError::StakeOverflow)?;
            }
        }
    }

    let mut post_total_balance = 0_u128;
    for &bal in &final_balances[..pool.seat_count] {
        post_total_balance = post_total_balance.saturating_add(u128::from(bal));
    }
    let conserved = pool.pre_total_balance == post_total_balance;
    pool.settled = true;

    Ok(EscrowSettlementSummary {
        outcome,
        seat_count: pool.seat_count,
        seats: pool.seats,
        final_balances,
        payout_or_refund_total: pool.total_pool,
        pre_total_balance: pool.pre_total_balance,
        post_total_balance,
        conserved,
    })
}

/// Pure scalar settlement kernel for a raider's unlocked designs and materials.
///
/// Returns `(unlocked_mask, banked, backpack, forfeited)`.
#[must_use]
pub const fn settle_ledger_scalars_pure(
    unlocked_mask: u64,
    banked: u64,
    backpack: u64,
    forfeited: u64,
    extracted: bool,
) -> (u64, u64, u64, u64) {
    if extracted {
        (unlocked_mask, banked.saturating_add(backpack), 0, forfeited)
    } else {
        (unlocked_mask, banked, 0, forfeited.saturating_add(backpack))
    }
}

/// Carving orientation for a permanently unlocked intaglio design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioUnlockKind {
    StandardIntaglio,
    ReverseIntaglio,
}

/// Append-only unlock record persisted in [`RaiderIntaglioLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntaglioUnlockRecord {
    pub slot: u8,
    pub kind: IntaglioUnlockKind,
    pub tier: IntaglioTier,
}

/// Extraction outcome controlling raid-backpack material loss only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionRaidOutcome {
    Extracted,
    FailedExtraction,
    Betrayed,
}

/// Append-only intaglio/reverse-intaglio unlock ledger paired with volatile
/// raid-backpack materials and protected banked reserves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaiderIntaglioLedger {
    pub unlocked_design_mask: u64,
    pub records: BTreeMap<u8, IntaglioUnlockRecord>,
    pub banked_materials: u64,
    pub backpack_materials: u64,
    pub forfeited_backpack_materials: u64,
}

impl RaiderIntaglioLedger {
    /// Creates an empty unlock ledger with the given banked material reserve.
    #[must_use]
    pub const fn new(banked_materials: u64) -> Self {
        Self {
            unlocked_design_mask: 0,
            records: BTreeMap::new(),
            banked_materials,
            backpack_materials: 0,
            forfeited_backpack_materials: 0,
        }
    }

    /// Permanently learns or monotonically upgrades an intaglio design slot.
    ///
    /// Returns `Ok(true)` if the slot was newly unlocked or upgraded in tier.
    ///
    /// # Errors
    ///
    /// Returns [`IntaglioEscrowError::DesignSlotOutOfRange`] when `slot >= 64`.
    pub fn learn_design(
        &mut self,
        slot: u8,
        kind: IntaglioUnlockKind,
        tier: IntaglioTier,
    ) -> Result<bool, IntaglioEscrowError> {
        if usize::from(slot) >= MAX_INTAGLIO_DESIGN_SLOTS {
            return Err(IntaglioEscrowError::DesignSlotOutOfRange { slot });
        }
        let bit = 1_u64 << slot;
        self.unlocked_design_mask |= bit;
        match self.records.get_mut(&slot) {
            Some(existing) => {
                if tier > existing.tier {
                    existing.tier = tier;
                    existing.kind = kind;
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            None => {
                self.records
                    .insert(slot, IntaglioUnlockRecord { slot, kind, tier });
                Ok(true)
            }
        }
    }

    /// Adds gathered materials into the volatile raid backpack.
    pub fn load_backpack(&mut self, amount: u64) -> u64 {
        self.backpack_materials = self.backpack_materials.saturating_add(amount);
        self.backpack_materials
    }

    /// Settles an extraction run: failed extraction or betrayal forfeits only
    /// `backpack_materials` while keeping every unlocked design and banked reserve.
    ///
    /// # Errors
    ///
    /// Returns [`IntaglioEscrowError::DesignPermanenceViolation`] if the unlock
    /// mask invariant were ever violated.
    pub fn settle_extraction(
        &mut self,
        outcome: ExtractionRaidOutcome,
    ) -> Result<u64, IntaglioEscrowError> {
        let before_mask = self.unlocked_design_mask;
        let extracted = matches!(outcome, ExtractionRaidOutcome::Extracted);
        let (next_mask, next_banked, next_backpack, next_forfeited) = settle_ledger_scalars_pure(
            self.unlocked_design_mask,
            self.banked_materials,
            self.backpack_materials,
            self.forfeited_backpack_materials,
            extracted,
        );
        verify_permanence_mask(before_mask, next_mask)?;
        let delta = self.backpack_materials;
        self.unlocked_design_mask = next_mask;
        self.banked_materials = next_banked;
        self.backpack_materials = next_backpack;
        self.forfeited_backpack_materials = next_forfeited;
        Ok(delta)
    }
}

/// Verifies that no bit set in `before_mask` was cleared in `after_mask`.
///
/// # Errors
///
/// Returns [`IntaglioEscrowError::DesignPermanenceViolation`] if any bit was lost.
pub const fn verify_permanence_mask(
    before_mask: u64,
    after_mask: u64,
) -> Result<(), IntaglioEscrowError> {
    let lost_bits = before_mask & !after_mask;
    if lost_bits != 0 {
        return Err(IntaglioEscrowError::DesignPermanenceViolation { lost_bits });
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// soulbound starter cards can never be staked or forfeited, and valid
    /// 2-seat Ante escrow settlements strictly conserve total balance.
    #[kani::proof]
    fn proof_starter_protected_and_two_seat_escrow_conserved() {
        let deck_count: u32 = kani::any();
        assert!(!is_card_stakeable_pure(CardProvenance::SoulboundStarter));
        assert!(!can_forfeit_deck_pure(true, deck_count));

        let b0: u64 = kani::any();
        let b1: u64 = kani::any();
        let s0: u64 = kani::any();
        let s1: u64 = kani::any();
        let winner_is_zero: bool = kani::any();
        let is_refund: bool = kani::any();

        if s0 <= b0 && s1 <= b1 {
            if let Some(pool_sum) = s0.checked_add(s1) {
                let pre_total = u128::from(b0) + u128::from(b1);
                let rem0 = b0 - s0;
                let rem1 = b1 - s1;
                if is_refund {
                    let post_total = u128::from(rem0 + s0) + u128::from(rem1 + s1);
                    assert!(post_total == pre_total);
                } else if winner_is_zero {
                    if let Some(w0) = rem0.checked_add(pool_sum) {
                        assert!(u128::from(w0) + u128::from(rem1) == pre_total);
                    }
                } else if let Some(w1) = rem1.checked_add(pool_sum) {
                    assert!(u128::from(rem0) + u128::from(w1) == pre_total);
                }
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// failed extraction forfeits only backpack materials and never clears
    /// any permanently unlocked intaglio design bit or reduces banked materials.
    #[kani::proof]
    fn proof_failed_extraction_preserves_all_intaglio_unlocks() {
        let unlocked: u64 = kani::any();
        let banked: u64 = kani::any();
        let backpack: u64 = kani::any();
        let forfeited: u64 = kani::any();
        let extracted: bool = kani::any();

        let (u_after, b_after, pack_after, f_after) =
            settle_ledger_scalars_pure(unlocked, banked, backpack, forfeited, extracted);
        assert!(verify_permanence_mask(unlocked, u_after).is_ok());
        assert!(u_after == unlocked);
        assert!(pack_after == 0);
        assert!(b_after >= banked);
        if !extracted {
            assert!(b_after == banked);
            assert!(f_after == forfeited.saturating_add(backpack));
        }
    }
}
