//! Multiplayer Commander wager enforcement, starter-deck and learned-design
//! immunity, unanimous 4-player consent quorum, and bounded conserving escrow.
//!
//! Pure integer, zero floats, zero `unsafe`, zero `HashMap`/`std::time`/`rand`,
//! and `wasm32-unknown-unknown`-clean. Reuses `ef_core::digest::fnv1a_64`,
//! `crate::npc_escrow_and_consent_ledger::has_unanimous_consent`, and
//! `crate::wagers::WagerEnforcementKind`.

use std::collections::BTreeMap;

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::npc_escrow_and_consent_ledger::has_unanimous_consent;
use crate::wagers::WagerEnforcementKind;

/// Hard maximum number of concurrent wager escrow deals retained in the ledger.
pub const MAX_WAGER_ESCROW_SLOTS: usize = 32;

/// Maximum fee deducted by NPC or environmental enforcement (`10.00%`).
pub const MAX_ENFORCEMENT_FEE_BPS: u16 = 1_000;

/// Basis-point denominator (`100.00%`).
pub const WAGER_BPS_DENOM: u16 = 10_000;

/// Bitmask covering all four valid seats (`0..4`).
pub const FOUR_SEAT_MASK: u8 = 0b1111;

/// Pure scalar guard: starter cards and permanent learned designs can NEVER be
/// wagered or forfeited.
#[must_use]
pub const fn is_item_wagerable_pure(is_starter_card: bool, is_learned_design: bool) -> bool {
    !is_starter_card && !is_learned_design
}

/// Pure scalar guard checking that at least 2 of the 4 seats participate and
/// every participating seat has explicitly consented.
#[must_use]
pub const fn can_lock_escrow_quorum_pure(participants_mask: u8, consent_mask: u8) -> bool {
    let valid_seats = participants_mask & FOUR_SEAT_MASK;
    if valid_seats != participants_mask {
        return false;
    }
    if valid_seats.count_ones() < 2 {
        return false;
    }
    (valid_seats & consent_mask) == valid_seats
}

/// Pure scalar settlement split strictly conserving `fee_units + payout_units == deposited_total`.
///
/// `PlayerNegotiated` wagers carry zero broker fee. `NpcEnforced` and
/// `EnvironmentalEnforced` wagers cap fee at [`MAX_ENFORCEMENT_FEE_BPS`].
#[must_use]
pub const fn compute_enforcement_settlement_pure(
    deposited_total: u64,
    fee_bps: u16,
    is_npc_or_env: bool,
) -> (u64, u64) {
    if !is_npc_or_env {
        return (0, deposited_total);
    }
    let clamped_bps = if fee_bps > MAX_ENFORCEMENT_FEE_BPS {
        MAX_ENFORCEMENT_FEE_BPS
    } else {
        fee_bps
    };
    let fee_u128 = ((deposited_total as u128) * (clamped_bps as u128)) / (WAGER_BPS_DENOM as u128);
    let fee_units = fee_u128 as u64;
    let payout_units = deposited_total.saturating_sub(fee_units);
    (fee_units, payout_units)
}

/// Individual stake item proposed for escrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WagerStakeItem {
    /// Stable asset identifier.
    pub item_id: u64,
    /// Owning seat (`0..4`).
    pub owner_seat: u8,
    /// `true` when the item belongs to a soulbound unloseable starter deck.
    pub is_starter_card: bool,
    /// `true` when the item represents a permanent learned GemCAD/Intaglio design.
    pub is_learned_design: bool,
    /// Positive staked quantity.
    pub quantity: u32,
}

/// Lifecycle state of an escrow slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WagerEscrowState {
    Locked,
    Settled,
    Refunded,
}

/// Tracked multiplayer wager escrow deal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WagerEscrowSlot {
    /// Unique escrow identifier.
    pub escrow_id: u64,
    /// Reused enforcement mode (`PlayerNegotiated`, `NpcEnforced`, `EnvironmentalEnforced`).
    pub enforcement_kind: WagerEnforcementKind,
    /// Bitmask of participating seats (`0..4`, at least 2 bits set).
    pub participants_mask: u8,
    /// Bitmask of consenting seats (superset of `participants_mask`).
    pub consent_mask: u8,
    /// Current lifecycle state.
    pub state: WagerEscrowState,
    /// Validated escrowed items (guaranteed zero starter/design items).
    pub items: Vec<WagerStakeItem>,
    /// Exact checked sum of item quantities deposited.
    pub deposited_total: u64,
    /// Fee units deducted on settlement (`0` for player-negotiated deals).
    pub fee_units: u64,
    /// Net payout units awarded on settlement.
    pub payout_units: u64,
    /// Winning seat index once settled.
    pub winner_seat: Option<u8>,
}

/// Errors emitted by [`MultiplayerWagerLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum MultiplayerWagerError {
    #[error("starter-deck card {item_id} is immune and cannot be wagered or forfeited")]
    StarterCardImmune { item_id: u64 },
    #[error("permanent learned design {item_id} is immune and cannot be wagered or forfeited")]
    LearnedDesignImmune { item_id: u64 },
    #[error("wager item {item_id} owner seat {owner_seat} is not a participant")]
    UnauthorizedOwner { item_id: u64, owner_seat: u8 },
    #[error("wager escrow capacity exceeded (max {MAX_WAGER_ESCROW_SLOTS})")]
    EscrowCapacityExceeded,
    #[error("duplicate escrow id {escrow_id}")]
    DuplicateEscrowId { escrow_id: u64 },
    #[error("unknown escrow id {escrow_id}")]
    UnknownEscrowId { escrow_id: u64 },
    #[error("invalid participating seat mask 0x{mask:02x} (requires >= 2 seats in 0..4)")]
    InvalidParticipants { mask: u8 },
    #[error("missing unanimous consent across participating seats")]
    MissingUnanimousConsent,
    #[error("escrow {escrow_id} is already settled or refunded")]
    AlreadySettled { escrow_id: u64 },
    #[error("winner seat {seat} is not a participant in escrow {escrow_id}")]
    InvalidWinnerSeat { escrow_id: u64, seat: u8 },
    #[error("quantity sum overflowed u64")]
    QuantityOverflow,
    #[error("settlement conservation violated: deposited={deposited} != distributed={distributed}")]
    ConservationViolation { deposited: u128, distributed: u128 },
}

/// Bounded deterministic ledger enforcing multiplayer Ante wagers.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MultiplayerWagerLedger {
    slots: BTreeMap<u64, WagerEscrowSlot>,
}

impl MultiplayerWagerLedger {
    /// Creates an empty wager enforcement ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: BTreeMap::new(),
        }
    }

    /// Number of tracked escrow slots.
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Returns `true` when no escrow deals are tracked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// Fetches a slot by ID.
    #[must_use]
    pub fn get(&self, escrow_id: u64) -> Option<&WagerEscrowSlot> {
        self.slots.get(&escrow_id)
    }

    /// Validates immunity, unanimous quorum, capacity, and locks an escrow deal.
    ///
    /// # Errors
    ///
    /// Fails closed on starter/design items, missing consent, invalid seat masks,
    /// duplicate escrow IDs, quantity overflow, or ledger capacity overflow.
    pub fn lock_escrow(
        &mut self,
        escrow_id: u64,
        enforcement_kind: WagerEnforcementKind,
        participants_mask: u8,
        consent_mask: u8,
        items: &[WagerStakeItem],
    ) -> Result<(), MultiplayerWagerError> {
        if self.slots.contains_key(&escrow_id) {
            return Err(MultiplayerWagerError::DuplicateEscrowId { escrow_id });
        }
        if self.slots.len() >= MAX_WAGER_ESCROW_SLOTS {
            return Err(MultiplayerWagerError::EscrowCapacityExceeded);
        }
        if (participants_mask & FOUR_SEAT_MASK) != participants_mask
            || participants_mask.count_ones() < 2
        {
            return Err(MultiplayerWagerError::InvalidParticipants {
                mask: participants_mask,
            });
        }

        // Reuse existing crate consensus bitmask helper directly.
        if !has_unanimous_consent(participants_mask, consent_mask)
            || !can_lock_escrow_quorum_pure(participants_mask, consent_mask)
        {
            return Err(MultiplayerWagerError::MissingUnanimousConsent);
        }

        let mut deposited_total: u64 = 0;
        for item in items {
            if item.is_starter_card {
                return Err(MultiplayerWagerError::StarterCardImmune {
                    item_id: item.item_id,
                });
            }
            if item.is_learned_design {
                return Err(MultiplayerWagerError::LearnedDesignImmune {
                    item_id: item.item_id,
                });
            }
            if item.owner_seat >= 4 || (participants_mask & (1_u8 << item.owner_seat)) == 0 {
                return Err(MultiplayerWagerError::UnauthorizedOwner {
                    item_id: item.item_id,
                    owner_seat: item.owner_seat,
                });
            }
            deposited_total = deposited_total
                .checked_add(u64::from(item.quantity))
                .ok_or(MultiplayerWagerError::QuantityOverflow)?;
        }

        let _ = self.slots.insert(
            escrow_id,
            WagerEscrowSlot {
                escrow_id,
                enforcement_kind,
                participants_mask,
                consent_mask,
                state: WagerEscrowState::Locked,
                items: items.to_vec(),
                deposited_total,
                fee_units: 0,
                payout_units: 0,
                winner_seat: None,
            },
        );
        Ok(())
    }

    /// Settles a locked escrow slot with exact item conservation.
    ///
    /// # Errors
    ///
    /// Rejects unknown/already-settled slots or non-participating winners.
    pub fn settle_escrow(
        &mut self,
        escrow_id: u64,
        winner_seat: u8,
        enforcement_fee_bps: u16,
    ) -> Result<(u64, u64), MultiplayerWagerError> {
        let Some(slot) = self.slots.get_mut(&escrow_id) else {
            return Err(MultiplayerWagerError::UnknownEscrowId { escrow_id });
        };
        if !matches!(slot.state, WagerEscrowState::Locked) {
            return Err(MultiplayerWagerError::AlreadySettled { escrow_id });
        }
        if winner_seat >= 4 || (slot.participants_mask & (1_u8 << winner_seat)) == 0 {
            return Err(MultiplayerWagerError::InvalidWinnerSeat {
                escrow_id,
                seat: winner_seat,
            });
        }

        let is_npc_or_env = matches!(
            slot.enforcement_kind,
            WagerEnforcementKind::NpcEnforced | WagerEnforcementKind::EnvironmentalEnforced
        );
        let (fee_units, payout_units) = compute_enforcement_settlement_pure(
            slot.deposited_total,
            enforcement_fee_bps,
            is_npc_or_env,
        );
        let distributed = u128::from(fee_units) + u128::from(payout_units);
        let deposited = u128::from(slot.deposited_total);
        if distributed != deposited {
            return Err(MultiplayerWagerError::ConservationViolation {
                deposited,
                distributed,
            });
        }

        slot.state = WagerEscrowState::Settled;
        slot.fee_units = fee_units;
        slot.payout_units = payout_units;
        slot.winner_seat = Some(winner_seat);
        Ok((fee_units, payout_units))
    }

    /// Refunds a locked escrow slot without fee deduction.
    ///
    /// # Errors
    ///
    /// Rejects unknown or already-settled/refunded slots.
    pub fn refund_escrow(&mut self, escrow_id: u64) -> Result<u64, MultiplayerWagerError> {
        let Some(slot) = self.slots.get_mut(&escrow_id) else {
            return Err(MultiplayerWagerError::UnknownEscrowId { escrow_id });
        };
        if !matches!(slot.state, WagerEscrowState::Locked) {
            return Err(MultiplayerWagerError::AlreadySettled { escrow_id });
        }
        slot.state = WagerEscrowState::Refunded;
        slot.fee_units = 0;
        slot.payout_units = slot.deposited_total;
        Ok(slot.deposited_total)
    }

    /// Computes a deterministic canonical FNV-1a 64-bit digest reusing
    /// `ef_core::digest::fnv1a_64`.
    #[must_use]
    pub fn ledger_digest_64(&self) -> u64 {
        let mut buf = Vec::new();
        buf.extend_from_slice(&(self.slots.len() as u64).to_le_bytes());
        for slot in self.slots.values() {
            buf.extend_from_slice(&slot.escrow_id.to_le_bytes());
            buf.push(slot.enforcement_kind as u8);
            buf.push(slot.participants_mask);
            buf.push(slot.consent_mask);
            buf.push(slot.state as u8);
            buf.extend_from_slice(&slot.deposited_total.to_le_bytes());
            buf.extend_from_slice(&slot.fee_units.to_le_bytes());
            buf.extend_from_slice(&slot.payout_units.to_le_bytes());
            buf.push(slot.winner_seat.unwrap_or(0xff));
        }
        fnv1a_64(&buf)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_starter_and_design_always_immune_and_quorum_unanimous() {
        let is_starter: bool = kani::any();
        let is_design: bool = kani::any();
        if is_starter || is_design {
            assert!(!is_item_wagerable_pure(is_starter, is_design));
        } else {
            assert!(is_item_wagerable_pure(is_starter, is_design));
        }

        let participants_mask: u8 = kani::any();
        let consent_mask: u8 = kani::any();
        let ok = can_lock_escrow_quorum_pure(participants_mask, consent_mask);
        if ok {
            assert_eq!(participants_mask & FOUR_SEAT_MASK, participants_mask);
            assert!(participants_mask.count_ones() >= 2);
            assert_eq!(participants_mask & consent_mask, participants_mask);
        }
    }

    #[kani::proof]
    fn kani_settlement_strictly_conserves_deposited_total() {
        let deposited: u64 = kani::any();
        let fee_bps: u16 = kani::any();
        let is_npc_or_env: bool = kani::any();

        let (fee, payout) = compute_enforcement_settlement_pure(deposited, fee_bps, is_npc_or_env);
        assert_eq!(u128::from(fee) + u128::from(payout), u128::from(deposited));
        if !is_npc_or_env {
            assert_eq!(fee, 0);
            assert_eq!(payout, deposited);
        }
    }
}
