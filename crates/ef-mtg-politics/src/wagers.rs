//! Escrow-backed political treaty wagers and enforcement modes.
//!
//! Mirrors the canonical ante enforcement vocabulary cleanly without adding
//! circular crate dependencies.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::deals::{DealError, DealId, DealStatus, PoliticsBoard};

/// Fixed-point basis-point scale (`10_000` BPS = `100.00%`).
pub const BPS_SCALE: u16 = 10_000;

/// Clamps any `u16` basis-point value into `0..=10_000`.
#[must_use]
pub const fn clamp_bps(val: u16) -> u16 {
    if val > BPS_SCALE { BPS_SCALE } else { val }
}

/// Enforcement category for a binding political treaty wager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WagerEnforcementKind {
    /// Players directly negotiate and opt into a treaty wager.
    PlayerNegotiated,
    /// A faction or merchant broker NPC escrows and enforces the wager.
    NpcEnforced,
    /// An environmental anomaly or hazard enforces an agreed toll wager.
    EnvironmentalEnforced,
}

/// Concrete enforcement mode with broker or environmental hazard metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WagerEnforcementMode {
    /// Direct peer-to-peer negotiated treaty wager.
    PlayerNegotiated,
    /// NPC-brokered escrow wager with a clamped fee in BPS.
    NpcEnforced {
        /// Identifier of the enforcing broker NPC.
        broker_id: String,
        /// Broker fee in basis points (clamped to `0..=10_000`).
        fee_bps: u16,
    },
    /// Environmental anomaly/hazard toll wager.
    EnvironmentalEnforced {
        /// Identifier of the enforcing environmental hazard.
        hazard_id: String,
        /// Display label for the agreed hazard toll.
        toll_label: String,
    },
}

impl WagerEnforcementMode {
    /// Returns the coarse enforcement category for policy matching.
    #[must_use]
    pub const fn kind(&self) -> WagerEnforcementKind {
        match self {
            Self::PlayerNegotiated => WagerEnforcementKind::PlayerNegotiated,
            Self::NpcEnforced { .. } => WagerEnforcementKind::NpcEnforced,
            Self::EnvironmentalEnforced { .. } => WagerEnforcementKind::EnvironmentalEnforced,
        }
    }

    /// Returns the clamped broker fee in BPS (`0` for non-NPC modes).
    #[must_use]
    pub const fn broker_fee_bps(&self) -> u16 {
        match self {
            Self::NpcEnforced { fee_bps, .. } => clamp_bps(*fee_bps),
            Self::PlayerNegotiated | Self::EnvironmentalEnforced { .. } => 0,
        }
    }

    /// Returns the minimum number of opted-in wagering seats required.
    #[must_use]
    pub const fn required_seat_count(&self) -> usize {
        match self {
            Self::EnvironmentalEnforced { .. } => 1,
            Self::PlayerNegotiated | Self::NpcEnforced { .. } => 2,
        }
    }
}

/// Reference to an escrow-backed ante stake pledged by one party to a treaty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EscrowStakeRef {
    /// Authoritative escrow identifier holding these staked items.
    pub escrow_id: u64,
    /// Player pledging this stake.
    pub seat: PlayerId,
    /// Non-soulbound card instance IDs escrowed under this stake.
    pub card_instance_ids: Vec<u64>,
    /// Rough mineral lot IDs escrowed under this stake.
    pub mineral_lot_ids: Vec<u64>,
    /// Explicit per-seat opt-in consent flag.
    pub opted_in: bool,
}

impl EscrowStakeRef {
    /// Constructs a new escrow stake reference.
    #[must_use]
    pub fn new(
        escrow_id: u64,
        seat: PlayerId,
        card_instance_ids: Vec<u64>,
        mineral_lot_ids: Vec<u64>,
        opted_in: bool,
    ) -> Self {
        Self {
            escrow_id,
            seat,
            card_instance_ids,
            mineral_lot_ids,
            opted_in,
        }
    }

    /// Returns `true` if no cards and no mineral lots are pledged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.card_instance_ids.is_empty() && self.mineral_lot_ids.is_empty()
    }
}

/// Lifecycle state of a [`BindingTreatyWager`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TreatyWagerStatus {
    /// Awaiting escrow lock.
    Proposed,
    /// All required parties consented and escrow stakes are locked.
    EscrowLocked,
    /// Treaty fulfilled cleanly; escrow released with zero penalty.
    Fulfilled,
    /// Treaty breached; penalty record emitted once.
    Breached,
    /// Treaty voided and stakes refunded with zero penalty.
    Refunded,
}

/// Immutable penalty audit entry produced when a binding treaty wager is breached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViolationPenaltyRecord {
    /// Treaty wager identifier.
    pub wager_id: u64,
    /// Linked [`DealId`] on the [`PoliticsBoard`].
    pub deal_id: DealId,
    /// Player who breached the binding deal.
    pub offender: PlayerId,
    /// Counterparty receiving forfeited stakes, or `None` for environmental hazards.
    pub beneficiary: Option<PlayerId>,
    /// Active enforcement mode when the breach occurred.
    pub enforcement: WagerEnforcementMode,
    /// Human-readable description of the violation.
    pub reason: String,
    /// Card instance IDs forfeited by the offender.
    pub forfeited_card_ids: Vec<u64>,
    /// Mineral lot IDs forfeited by the offender.
    pub forfeited_mineral_lot_ids: Vec<u64>,
    /// Clamped broker fee in BPS (`0` unless `NpcEnforced`).
    pub broker_fee_bps: u16,
    /// Game turn number when the violation was recorded.
    pub turn_number: u32,
}

/// Errors emitted while validating, locking, fulfilling, or enforcing a [`BindingTreatyWager`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TreatyWagerError {
    /// Linked deal does not exist on the [`PoliticsBoard`].
    #[error("linked deal {deal_id} was not found on the politics board")]
    DealNotFound { deal_id: DealId },
    /// Linked deal is not in [`DealStatus::Active`].
    #[error("linked deal {deal_id} must be Active, got {status:?}")]
    DealNotActive { deal_id: DealId, status: DealStatus },
    /// Fewer than required seats have pledged stakes.
    #[error("wager requires at least {required} stake(s), got {actual}")]
    InsufficientStakes { required: usize, actual: usize },
    /// At least one wagering seat did not explicitly opt in.
    #[error("unanimous consent violated: player {seat} has not opted in")]
    NonUnanimousConsent { seat: PlayerId },
    /// No cards or mineral lots were staked across all participants.
    #[error("binding treaty wager must escrow at least one card or mineral lot")]
    EmptyStake,
    /// Duplicate card instance ID appears across stakes.
    #[error("duplicate card instance {card_instance_id} in treaty wager")]
    DuplicateCardInstance { card_instance_id: u64 },
    /// Duplicate mineral lot ID appears across stakes.
    #[error("duplicate mineral lot {lot_id} in treaty wager")]
    DuplicateMineralLot { lot_id: u64 },
    /// Player is not a participant in the linked deal or wager.
    #[error("player {player} is not a party to deal {deal_id}")]
    NotParty { deal_id: DealId, player: PlayerId },
    /// Wager has already been locked.
    #[error("treaty wager {wager_id} is already locked or settled")]
    AlreadyLocked { wager_id: u64 },
    /// Wager must be locked before fulfillment, breach enforcement, or refund.
    #[error("treaty wager {wager_id} is not in EscrowLocked state")]
    NotLocked { wager_id: u64 },
    /// Wager has already reached a terminal settled state.
    #[error("treaty wager {wager_id} has already been settled")]
    AlreadySettled { wager_id: u64 },
    /// Underlying politics board rejected a state transition.
    #[error("politics board error: {0}")]
    Deal(#[from] DealError),
}

/// Links a political [`DealId`] to escrow-backed ante stakes and breach penalties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BindingTreatyWager {
    /// Unique identifier for this treaty wager.
    pub wager_id: u64,
    /// Linked deal on [`PoliticsBoard`].
    pub deal_id: DealId,
    /// Enforcement mechanism (`PlayerNegotiated`, `NpcEnforced`, or `EnvironmentalEnforced`).
    pub enforcement: WagerEnforcementMode,
    /// Per-seat escrow stake references.
    pub stakes: BTreeMap<PlayerId, EscrowStakeRef>,
    /// Current wager lifecycle status.
    pub status: TreatyWagerStatus,
    /// Recorded breach penalties (at most one per single-shot breach enforcement).
    pub penalties: Vec<ViolationPenaltyRecord>,
}

impl BindingTreatyWager {
    /// Constructs a new [`TreatyWagerStatus::Proposed`] binding treaty wager.
    #[must_use]
    pub fn new(
        wager_id: u64,
        deal_id: DealId,
        enforcement: WagerEnforcementMode,
        stakes: impl IntoIterator<Item = EscrowStakeRef>,
    ) -> Self {
        let stake_map = stakes.into_iter().map(|s| (s.seat, s)).collect();
        Self {
            wager_id,
            deal_id,
            enforcement,
            stakes: stake_map,
            status: TreatyWagerStatus::Proposed,
            penalties: Vec::new(),
        }
    }

    /// Returns `true` when enough seats are present and every seat has opted in.
    #[must_use]
    pub fn all_seats_opted_in(&self) -> bool {
        if self.stakes.len() < self.enforcement.required_seat_count() {
            return false;
        }
        self.stakes.values().all(|s| s.opted_in)
    }

    /// Validates deal status, party membership, unanimous consent, and unique
    /// non-empty stakes, then locks the wager into [`TreatyWagerStatus::EscrowLocked`].
    pub fn lock_escrow(&mut self, board: &PoliticsBoard) -> Result<(), TreatyWagerError> {
        if self.status != TreatyWagerStatus::Proposed {
            return Err(TreatyWagerError::AlreadyLocked {
                wager_id: self.wager_id,
            });
        }
        let deal = board
            .get(self.deal_id)
            .ok_or(TreatyWagerError::DealNotFound {
                deal_id: self.deal_id,
            })?;
        if deal.status != DealStatus::Active {
            return Err(TreatyWagerError::DealNotActive {
                deal_id: self.deal_id,
                status: deal.status,
            });
        }
        let required = self.enforcement.required_seat_count();
        if self.stakes.len() < required {
            return Err(TreatyWagerError::InsufficientStakes {
                required,
                actual: self.stakes.len(),
            });
        }

        let mut seen_cards = BTreeSet::new();
        let mut seen_lots = BTreeSet::new();
        let mut total_items = 0usize;

        for (&seat, stake) in &self.stakes {
            if seat != deal.proposer && seat != deal.counterparty {
                return Err(TreatyWagerError::NotParty {
                    deal_id: self.deal_id,
                    player: seat,
                });
            }
            if !stake.opted_in {
                return Err(TreatyWagerError::NonUnanimousConsent { seat });
            }
            for &card_id in &stake.card_instance_ids {
                if !seen_cards.insert(card_id) {
                    return Err(TreatyWagerError::DuplicateCardInstance {
                        card_instance_id: card_id,
                    });
                }
                total_items = total_items.saturating_add(1);
            }
            for &lot_id in &stake.mineral_lot_ids {
                if !seen_lots.insert(lot_id) {
                    return Err(TreatyWagerError::DuplicateMineralLot { lot_id });
                }
                total_items = total_items.saturating_add(1);
            }
        }

        if total_items == 0 {
            return Err(TreatyWagerError::EmptyStake);
        }

        self.status = TreatyWagerStatus::EscrowLocked;
        Ok(())
    }

    /// Marks the locked treaty wager and linked deal as fulfilled (single-shot).
    pub fn fulfill(&mut self, board: &mut PoliticsBoard) -> Result<(), TreatyWagerError> {
        self.ensure_locked_for_settlement()?;
        board.fulfill_deal(self.deal_id)?;
        self.status = TreatyWagerStatus::Fulfilled;
        Ok(())
    }

    /// Enforces a treaty breach against `offender`, records the breach on `board`,
    /// and emits a single-shot [`ViolationPenaltyRecord`].
    pub fn enforce_breach(
        &mut self,
        board: &mut PoliticsBoard,
        offender: PlayerId,
        reason: impl Into<String>,
        turn_number: u32,
    ) -> Result<ViolationPenaltyRecord, TreatyWagerError> {
        self.ensure_locked_for_settlement()?;
        let deal = board
            .get(self.deal_id)
            .ok_or(TreatyWagerError::DealNotFound {
                deal_id: self.deal_id,
            })?;
        if offender != deal.proposer && offender != deal.counterparty {
            return Err(TreatyWagerError::NotParty {
                deal_id: self.deal_id,
                player: offender,
            });
        }
        let reason_str = reason.into();
        let counterparty = if offender == deal.proposer {
            deal.counterparty
        } else {
            deal.proposer
        };

        for (&seat, stake) in &self.stakes {
            if !stake.opted_in {
                return Err(TreatyWagerError::NonUnanimousConsent { seat });
            }
        }

        board.report_breach(self.deal_id, offender, Some(reason_str.clone()))?;

        let (forfeited_card_ids, forfeited_mineral_lot_ids) = self
            .stakes
            .get(&offender)
            .map(|s| (s.card_instance_ids.clone(), s.mineral_lot_ids.clone()))
            .unwrap_or_default();

        let beneficiary = match self.enforcement {
            WagerEnforcementMode::EnvironmentalEnforced { .. } => None,
            WagerEnforcementMode::PlayerNegotiated | WagerEnforcementMode::NpcEnforced { .. } => {
                Some(counterparty)
            }
        };

        let penalty = ViolationPenaltyRecord {
            wager_id: self.wager_id,
            deal_id: self.deal_id,
            offender,
            beneficiary,
            enforcement: self.enforcement.clone(),
            reason: reason_str,
            forfeited_card_ids,
            forfeited_mineral_lot_ids,
            broker_fee_bps: self.enforcement.broker_fee_bps(),
            turn_number,
        };
        self.penalties.push(penalty.clone());
        self.status = TreatyWagerStatus::Breached;
        Ok(penalty)
    }

    /// Refunds a locked wager without penalizing either party (single-shot).
    pub fn refund(&mut self) -> Result<(), TreatyWagerError> {
        self.ensure_locked_for_settlement()?;
        self.status = TreatyWagerStatus::Refunded;
        Ok(())
    }

    fn ensure_locked_for_settlement(&self) -> Result<(), TreatyWagerError> {
        match self.status {
            TreatyWagerStatus::EscrowLocked => Ok(()),
            TreatyWagerStatus::Proposed => Err(TreatyWagerError::NotLocked {
                wager_id: self.wager_id,
            }),
            TreatyWagerStatus::Fulfilled
            | TreatyWagerStatus::Breached
            | TreatyWagerStatus::Refunded => Err(TreatyWagerError::AlreadySettled {
                wager_id: self.wager_id,
            }),
        }
    }
}
