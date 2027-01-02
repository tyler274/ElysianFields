//! Enforceable 4-player Commander political deal ledger supporting
//! `DirectPlayer`, `NpcEnforced`, and `EnvironmentEnforced` escrow modes,
//! unanimous Ante consent locking, unloseable starter-deck / permanent
//! learned gem-design protection, and deal-breach reputation tracking.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and strictly ASCII.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ante_extraction::MAX_POD_SEATS;
use crate::wagers::WagerEnforcementKind;

/// Starting reputation score in basis points (`10_000` = untarnished trust).
pub const MAX_REPUTATION_BPS: u16 = 10_000;

/// Minimum reputation score floor (`0` = maximum distrust).
pub const MIN_REPUTATION_BPS: u16 = 0;

/// Default reputation penalty assessed per deal breach in basis points.
pub const DEFAULT_BREACH_PENALTY_BPS: u16 = 1_500;

/// Escrow enforcement authority for a 4-player Commander political deal.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DealEscrowMode {
    /// Player-to-player handshake deal with honor-system reputation tracking.
    #[default]
    DirectPlayer,
    /// Third-party NPC broker holding escrowed stakes and assessing breach fines.
    NpcEnforced,
    /// Battlefield/world law automatically seizing or releasing escrowed stakes.
    EnvironmentEnforced,
}

impl DealEscrowMode {
    /// Maps onto the crate's existing [`WagerEnforcementKind`].
    #[must_use]
    pub const fn to_wager_kind(self) -> WagerEnforcementKind {
        match self {
            Self::DirectPlayer => WagerEnforcementKind::PlayerNegotiated,
            Self::NpcEnforced => WagerEnforcementKind::NpcEnforced,
            Self::EnvironmentEnforced => WagerEnforcementKind::EnvironmentalEnforced,
        }
    }

    /// Escrow broker fee in basis points applied to non-protected stakes.
    #[must_use]
    pub const fn broker_fee_bps(self) -> u16 {
        match self {
            Self::DirectPlayer => 0,
            Self::NpcEnforced => 500,
            Self::EnvironmentEnforced => 250,
        }
    }
}

/// Classification of an asset proposed for political deal escrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StakeAssetClass {
    /// Consumable mined gem materials or shards eligible for escrow.
    ConsumableGemMaterial,
    /// Optional non-starter wager card explicitly opted into Ante.
    OptionalWagerCard,
    /// Protected Starter Vault deck (MUST NEVER enter escrow).
    StarterDeckProtected,
    /// Permanent learned gem/intaglio schematic (MUST NEVER enter escrow).
    LearnedGemDesignPermanent,
}

impl StakeAssetClass {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(raw: u8) -> Self {
        match raw % 4 {
            0 => Self::ConsumableGemMaterial,
            1 => Self::OptionalWagerCard,
            2 => Self::StarterDeckProtected,
            _ => Self::LearnedGemDesignPermanent,
        }
    }
}

/// Authoritative eligibility predicate: starter decks and permanent learned
/// gem designs may NEVER enter escrow under any circumstance.
#[must_use]
pub const fn can_enter_escrow(asset_class: StakeAssetClass) -> bool {
    matches!(
        asset_class,
        StakeAssetClass::ConsumableGemMaterial | StakeAssetClass::OptionalWagerCard
    )
}

/// Checks whether every seat marked in `party_mask` (4-bit pod mask `0..=15`)
/// has explicitly recorded consent in `consented_mask`.
#[must_use]
pub const fn has_unanimous_consent(party_mask: u8, consented_mask: u8) -> bool {
    let pod_parties = party_mask & 0x0F;
    pod_parties != 0 && (consented_mask & pod_parties) == pod_parties
}

/// Authoritative Ante-lock predicate combining unanimous consent and asset safety.
#[must_use]
pub const fn can_lock_ante_wager(
    party_mask: u8,
    consented_mask: u8,
    asset_class: StakeAssetClass,
) -> bool {
    can_enter_escrow(asset_class) && has_unanimous_consent(party_mask, consented_mask)
}

/// Lifecycle state of an escrow deal inside [`NpcEscrowConsentLedger`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscrowDealState {
    Proposed,
    Locked,
    Settled,
    Breached,
    Cancelled,
}

/// Errors emitted by [`NpcEscrowConsentLedger`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConsentLedgerError {
    /// Seat ID exceeded the 4-player pod range (`0..4`).
    #[error("seat index {seat} out of bounds for 4-player pod")]
    SeatOutOfRange { seat: u8 },

    /// Deal ID does not exist in the ledger.
    #[error("escrow deal #{deal_id} not found")]
    DealNotFound { deal_id: u64 },

    /// Attempted to escrow a protected starter deck or permanent learned gem design.
    #[error("asset class {asset_class:?} is protected and may never enter escrow")]
    ProtectedAssetRejected { asset_class: StakeAssetClass },

    /// Attempted to create a deal with zero parties.
    #[error("escrow deal must include at least one valid seat in 0..4")]
    EmptyPartySet,

    /// Seat is not a member of the deal's party set.
    #[error("seat {seat} is not a party to deal #{deal_id}")]
    SeatNotInParty { deal_id: u64, seat: u8 },

    /// Attempted to lock an Ante wager before all parties explicitly consented.
    #[error("cannot lock deal #{deal_id}: unanimous party consent required")]
    MissingUnanimousConsent { deal_id: u64 },

    /// Deal lifecycle transition is invalid for its current state.
    #[error("deal #{deal_id} cannot transition from {state:?}")]
    InvalidDealState {
        deal_id: u64,
        state: EscrowDealState,
    },
}

/// Single deal record persisted inside [`NpcEscrowConsentLedger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowDealRecord {
    pub deal_id: u64,
    pub escrow_mode: DealEscrowMode,
    pub asset_class: StakeAssetClass,
    pub stake_units: u32,
    pub party_mask: u8,
    pub consented_mask: u8,
    pub state: EscrowDealState,
    pub summary: String,
    pub breached_by_seat: Option<u8>,
}

/// Per-seat political reputation and deal-breach penalty record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatReputationRecord {
    pub seat: u8,
    pub reputation_bps: u16,
    pub deals_honored: u32,
    pub deals_breached: u32,
    pub cumulative_penalty_bps: u32,
}

impl SeatReputationRecord {
    /// Default untarnished reputation for a seat.
    #[must_use]
    pub const fn new(seat: u8) -> Self {
        Self {
            seat,
            reputation_bps: MAX_REPUTATION_BPS,
            deals_honored: 0,
            deals_breached: 0,
            cumulative_penalty_bps: 0,
        }
    }

    /// Escrow surcharge in basis points derived from distrust (`0..=2_000` bps).
    #[must_use]
    pub const fn escrow_surcharge_bps(self) -> u16 {
        let deficit = MAX_REPUTATION_BPS.saturating_sub(self.reputation_bps);
        deficit / 5
    }
}

/// Deterministic 4-player Commander escrow and unanimous Ante consent ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NpcEscrowConsentLedger {
    next_deal_id: u64,
    deals: BTreeMap<u64, EscrowDealRecord>,
    reputations: [SeatReputationRecord; MAX_POD_SEATS],
    total_broker_fees_units: u64,
}

impl Default for NpcEscrowConsentLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl NpcEscrowConsentLedger {
    /// Creates an empty ledger with untarnished reputations for all 4 seats.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_deal_id: 1,
            deals: BTreeMap::new(),
            reputations: [
                SeatReputationRecord::new(0),
                SeatReputationRecord::new(1),
                SeatReputationRecord::new(2),
                SeatReputationRecord::new(3),
            ],
            total_broker_fees_units: 0,
        }
    }

    /// Proposes a new political escrow deal. Rejects protected starter decks
    /// and permanent learned gem designs immediately.
    pub fn propose_deal(
        &mut self,
        escrow_mode: DealEscrowMode,
        asset_class: StakeAssetClass,
        stake_units: u32,
        party_mask: u8,
        summary: impl Into<String>,
    ) -> Result<u64, ConsentLedgerError> {
        if !can_enter_escrow(asset_class) {
            return Err(ConsentLedgerError::ProtectedAssetRejected { asset_class });
        }
        let extra_bits = party_mask & !0x0F;
        if extra_bits != 0 {
            return Err(ConsentLedgerError::SeatOutOfRange {
                seat: extra_bits.trailing_zeros() as u8,
            });
        }
        let clean_mask = party_mask & 0x0F;
        if clean_mask == 0 {
            return Err(ConsentLedgerError::EmptyPartySet);
        }

        let deal_id = self.next_deal_id;
        self.next_deal_id = self.next_deal_id.saturating_add(1);
        self.deals.insert(
            deal_id,
            EscrowDealRecord {
                deal_id,
                escrow_mode,
                asset_class,
                stake_units,
                party_mask: clean_mask,
                consented_mask: 0,
                state: EscrowDealState::Proposed,
                summary: summary.into(),
                breached_by_seat: None,
            },
        );
        Ok(deal_id)
    }

    /// Records explicit consent from `seat` for `deal_id`.
    pub fn record_consent(&mut self, deal_id: u64, seat: u8) -> Result<bool, ConsentLedgerError> {
        if usize::from(seat) >= MAX_POD_SEATS {
            return Err(ConsentLedgerError::SeatOutOfRange { seat });
        }
        let deal = self
            .deals
            .get_mut(&deal_id)
            .ok_or(ConsentLedgerError::DealNotFound { deal_id })?;
        if deal.state != EscrowDealState::Proposed {
            return Err(ConsentLedgerError::InvalidDealState {
                deal_id,
                state: deal.state,
            });
        }
        let bit = 1u8 << seat;
        if (deal.party_mask & bit) == 0 {
            return Err(ConsentLedgerError::SeatNotInParty { deal_id, seat });
        }
        deal.consented_mask |= bit;
        Ok(has_unanimous_consent(deal.party_mask, deal.consented_mask))
    }

    /// Locks an Ante escrow deal ONLY when asset class is permitted AND every
    /// party has explicitly consented.
    pub fn lock_deal(&mut self, deal_id: u64) -> Result<(), ConsentLedgerError> {
        let deal = self
            .deals
            .get_mut(&deal_id)
            .ok_or(ConsentLedgerError::DealNotFound { deal_id })?;
        if deal.state != EscrowDealState::Proposed {
            return Err(ConsentLedgerError::InvalidDealState {
                deal_id,
                state: deal.state,
            });
        }
        if !can_enter_escrow(deal.asset_class) {
            return Err(ConsentLedgerError::ProtectedAssetRejected {
                asset_class: deal.asset_class,
            });
        }
        if !has_unanimous_consent(deal.party_mask, deal.consented_mask) {
            return Err(ConsentLedgerError::MissingUnanimousConsent { deal_id });
        }
        deal.state = EscrowDealState::Locked;
        let fee = (u64::from(deal.stake_units) * u64::from(deal.escrow_mode.broker_fee_bps()))
            / u64::from(MAX_REPUTATION_BPS);
        self.total_broker_fees_units = self.total_broker_fees_units.saturating_add(fee);
        Ok(())
    }

    /// Settles a locked deal as honored, crediting every participating seat's
    /// reputation counter.
    pub fn settle_honored(&mut self, deal_id: u64) -> Result<(), ConsentLedgerError> {
        let party_mask = {
            let deal = self
                .deals
                .get_mut(&deal_id)
                .ok_or(ConsentLedgerError::DealNotFound { deal_id })?;
            if deal.state != EscrowDealState::Locked {
                return Err(ConsentLedgerError::InvalidDealState {
                    deal_id,
                    state: deal.state,
                });
            }
            deal.state = EscrowDealState::Settled;
            deal.party_mask
        };

        for seat in 0..MAX_POD_SEATS {
            if (party_mask & (1u8 << seat)) != 0 {
                let rep = &mut self.reputations[seat];
                rep.deals_honored = rep.deals_honored.saturating_add(1);
                rep.reputation_bps = rep
                    .reputation_bps
                    .saturating_add(100)
                    .min(MAX_REPUTATION_BPS);
            }
        }
        Ok(())
    }

    /// Records a breach of a locked deal by `offending_seat`, applying a
    /// deterministic reputation penalty clamped to `[MIN_REPUTATION_BPS, MAX_REPUTATION_BPS]`.
    pub fn record_breach(
        &mut self,
        deal_id: u64,
        offending_seat: u8,
        penalty_bps: u16,
    ) -> Result<SeatReputationRecord, ConsentLedgerError> {
        if usize::from(offending_seat) >= MAX_POD_SEATS {
            return Err(ConsentLedgerError::SeatOutOfRange {
                seat: offending_seat,
            });
        }
        let mode = {
            let deal = self
                .deals
                .get_mut(&deal_id)
                .ok_or(ConsentLedgerError::DealNotFound { deal_id })?;
            if deal.state != EscrowDealState::Locked {
                return Err(ConsentLedgerError::InvalidDealState {
                    deal_id,
                    state: deal.state,
                });
            }
            if (deal.party_mask & (1u8 << offending_seat)) == 0 {
                return Err(ConsentLedgerError::SeatNotInParty {
                    deal_id,
                    seat: offending_seat,
                });
            }
            deal.state = EscrowDealState::Breached;
            deal.breached_by_seat = Some(offending_seat);
            deal.escrow_mode
        };

        let mode_bonus = match mode {
            DealEscrowMode::DirectPlayer => 0,
            DealEscrowMode::NpcEnforced => 250,
            DealEscrowMode::EnvironmentEnforced => 500,
        };
        let total_penalty = penalty_bps.saturating_add(mode_bonus);
        let rep = &mut self.reputations[usize::from(offending_seat)];
        rep.deals_breached = rep.deals_breached.saturating_add(1);
        rep.reputation_bps = rep.reputation_bps.saturating_sub(total_penalty);
        rep.cumulative_penalty_bps = rep
            .cumulative_penalty_bps
            .saturating_add(u32::from(total_penalty));
        Ok(*rep)
    }

    /// Cancels an unlocked deal without penalty.
    pub fn cancel_deal(&mut self, deal_id: u64) -> Result<(), ConsentLedgerError> {
        let deal = self
            .deals
            .get_mut(&deal_id)
            .ok_or(ConsentLedgerError::DealNotFound { deal_id })?;
        if deal.state != EscrowDealState::Proposed {
            return Err(ConsentLedgerError::InvalidDealState {
                deal_id,
                state: deal.state,
            });
        }
        deal.state = EscrowDealState::Cancelled;
        Ok(())
    }

    /// Looks up a deal record.
    #[must_use]
    pub fn deal(&self, deal_id: u64) -> Option<&EscrowDealRecord> {
        self.deals.get(&deal_id)
    }

    /// Returns a seat's current reputation snapshot.
    #[must_use]
    pub fn reputation(&self, seat: u8) -> Option<SeatReputationRecord> {
        self.reputations.get(usize::from(seat)).copied()
    }

    /// Total accumulated escrow broker fees across all locked deals.
    #[must_use]
    pub const fn total_broker_fees_units(&self) -> u64 {
        self.total_broker_fees_units
    }

    /// Computes a deterministic 64-bit ledger integrity digest over canonical JSON.
    #[must_use]
    pub fn ledger_digest_64(&self) -> u64 {
        serde_json::to_vec(self)
            .map(|bytes| compute_ledger_digest_64(&bytes))
            .unwrap_or(0)
    }
}

/// Deterministic 64-bit FNV-1a stream digest for ledger state sealing.
#[must_use]
pub const fn compute_ledger_digest_64(bytes: &[u8]) -> u64 {
    ef_core::digest::fnv1a_64(bytes)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): no Ante wager may lock unless `party_mask` is
    /// non-empty (in `0..=15`) and EVERY party has consented.
    #[kani::proof]
    fn kani_no_ante_lock_without_unanimous_consent() {
        let party_mask: u8 = kani::any();
        let consented_mask: u8 = kani::any();
        let asset = StakeAssetClass::from_u8_mod(kani::any());

        let locked = can_lock_ante_wager(party_mask, consented_mask, asset);
        let pod_parties = party_mask & 0x0F;
        if pod_parties == 0 || (consented_mask & pod_parties) != pod_parties {
            assert!(!locked);
        }
    }

    /// Harness 2 (zero-escape): protected starter decks and permanent learned
    /// gem designs NEVER enter escrow or lock under any consent mask.
    #[kani::proof]
    fn kani_starter_decks_never_enter_escrow() {
        let party_mask: u8 = kani::any();
        let consented_mask: u8 = kani::any();

        assert!(!can_enter_escrow(StakeAssetClass::StarterDeckProtected));
        assert!(!can_enter_escrow(
            StakeAssetClass::LearnedGemDesignPermanent
        ));
        assert!(!can_lock_ante_wager(
            party_mask,
            consented_mask,
            StakeAssetClass::StarterDeckProtected
        ));
        assert!(!can_lock_ante_wager(
            party_mask,
            consented_mask,
            StakeAssetClass::LearnedGemDesignPermanent
        ));
    }
}
