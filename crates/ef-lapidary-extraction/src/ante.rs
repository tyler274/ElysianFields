//! Opt-in unanimous ante wagering and escrow settlement engine.
//!
//! Safety invariants:
//! - Ante is disabled by default (`AntePolicy::default().enabled == false`).
//! - Unanimous opt-in consent from every wagering seat is unconditionally
//!   enforced before locking escrow and cannot be bypassed via configuration.
//! - Cards with `CardProvenance::SoulboundStarter` are always rejected.
//! - No seat may wager into a collection-floor violation
//!   (`legal_starter_deck_count < 1`).
//! - Escrow settlement is atomic and single-shot: double settlement fails
//!   closed with `AnteError::AlreadySettled`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ascendancy::clamp_bps;
use crate::model::{OwnedCard, RoughMineralLot, TransferAction};

/// Canonical seat identifier within an ante proposal or match pod.
pub type SeatId = u8;

/// Enforcement category for an opt-in ante wager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WagerEnforcementKind {
    /// Players directly negotiate and opt into a treaty or wagered match.
    PlayerNegotiated,
    /// A faction or merchant broker NPC escrows and enforces the wager.
    NpcEnforced,
    /// An environmental anomaly or hazard enforces an agreed toll wager.
    EnvironmentalEnforced,
}

/// Concrete enforcement mode with broker or hazard metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WagerEnforcement {
    PlayerNegotiated,
    NpcEnforced {
        broker_id: String,
        fee_bps: u16,
    },
    EnvironmentalEnforced {
        hazard_id: String,
        toll_label: String,
    },
}

impl WagerEnforcement {
    /// Returns the enforcement category for policy matching.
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
}

/// Match- or lobby-level policy controlling whether opt-in ante is allowed.
///
/// Unanimous consent is always enforced unconditionally by [`AnteEscrow::lock`]
/// and is intentionally not a disableable field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AntePolicy {
    pub enabled: bool,
    pub allowed_enforcements: Vec<WagerEnforcementKind>,
    pub max_wager_cards_per_seat: u8,
}

impl Default for AntePolicy {
    fn default() -> Self {
        Self::disabled()
    }
}

impl AntePolicy {
    /// Safe default: ante disabled with no permitted enforcement modes.
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            allowed_enforcements: Vec::new(),
            max_wager_cards_per_seat: 1,
        }
    }

    /// Opt-in policy allowing specified enforcement modes and per-seat card cap.
    #[must_use]
    pub fn enabled_with(
        allowed_enforcements: Vec<WagerEnforcementKind>,
        max_wager_cards_per_seat: u8,
    ) -> Self {
        Self {
            enabled: true,
            allowed_enforcements,
            max_wager_cards_per_seat,
        }
    }

    /// Returns `true` if `kind` is allowed under this policy.
    #[must_use]
    pub fn allows(&self, kind: WagerEnforcementKind) -> bool {
        self.enabled && self.allowed_enforcements.contains(&kind)
    }
}

/// A single wagering seat's proposed stake and explicit opt-in consent flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WagerStake {
    pub seat: SeatId,
    pub cards: Vec<OwnedCard>,
    pub mineral_lots: Vec<RoughMineralLot>,
    pub opted_in: bool,
}

impl WagerStake {
    /// Creates a new stake entry for a seat.
    #[must_use]
    pub fn new(
        seat: SeatId,
        cards: Vec<OwnedCard>,
        mineral_lots: Vec<RoughMineralLot>,
        opted_in: bool,
    ) -> Self {
        Self {
            seat,
            cards,
            mineral_lots,
            opted_in,
        }
    }

    /// Returns `true` if this seat has no cards and no mineral lots staked.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty() && self.mineral_lots.is_empty()
    }
}

/// Proposal awaiting unanimous consent and escrow validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteProposal {
    pub proposal_id: u64,
    pub enforcement: WagerEnforcement,
    pub policy: AntePolicy,
    pub stakes: BTreeMap<SeatId, WagerStake>,
    pub min_wagering_seats: usize,
}

impl AnteProposal {
    /// Returns the effective minimum number of participating seats required for
    /// this proposal's enforcement mode.
    #[must_use]
    pub const fn required_seat_count(&self) -> usize {
        let mode_floor = match self.enforcement {
            WagerEnforcement::EnvironmentalEnforced { .. } => 1,
            WagerEnforcement::PlayerNegotiated | WagerEnforcement::NpcEnforced { .. } => 2,
        };
        if self.min_wagering_seats > mode_floor {
            self.min_wagering_seats
        } else {
            mode_floor
        }
    }

    /// Returns `true` only when sufficient seats are present and every single
    /// seat has explicitly opted in.
    #[must_use]
    pub fn all_seats_opted_in(&self) -> bool {
        if self.stakes.len() < self.required_seat_count() {
            return false;
        }
        self.stakes.values().all(|stake| stake.opted_in)
    }
}

/// Lifecycle state of an [`AnteEscrow`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscrowState {
    Locked,
    Settled,
    Refunded,
}

/// Errors emitted when validating, locking, or settling ante escrow.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AnteError {
    #[error("ante wagering is disabled by policy")]
    AnteDisabled,
    #[error("enforcement mode {kind:?} is not permitted by policy")]
    EnforcementNotAllowed { kind: WagerEnforcementKind },
    #[error("proposal requires at least {required} wagering seats, got {actual}")]
    InsufficientSeats { actual: usize, required: usize },
    #[error("unanimous consent violated: seat {seat} has not opted in")]
    NonUnanimousConsent { seat: SeatId },
    #[error("soulbound starter card {card_instance_id} belonging to seat {seat} cannot be wagered")]
    SoulboundCardRejected { seat: SeatId, card_instance_id: u64 },
    #[error("collection floor violated: seat {seat} would have zero legal starter decks")]
    CollectionFloorViolation { seat: SeatId },
    #[error("seat {seat} staked {count} cards, exceeding policy limit {max_allowed}")]
    TooManyWageredCards {
        seat: SeatId,
        count: usize,
        max_allowed: u8,
    },
    #[error("ante proposal has no staked cards or minerals")]
    EmptyProposalStake,
    #[error("duplicate card instance {card_instance_id} appears across stakes")]
    DuplicateCardInstance { card_instance_id: u64 },
    #[error("duplicate mineral lot {lot_id} appears across stakes")]
    DuplicateMineralLot { lot_id: u64 },
    #[error("winner seat {seat} is not a participant in this escrow")]
    UnknownWinnerSeat { seat: SeatId },
    #[error("proposal {proposal_id} has already been settled or refunded")]
    AlreadySettled { proposal_id: u64 },
    #[error("environmental settlement requires EnvironmentalEnforced enforcement mode")]
    WrongSettlementMode,
    #[error("seat {seat} starter deck floor data is missing")]
    MissingSeatFloor { seat: SeatId },
}

/// Atomic transfer line item inside a [`SettlementLedger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferEntry {
    pub from_seat: SeatId,
    pub to_seat: Option<SeatId>,
    pub card_instance_ids: Vec<u64>,
    pub mineral_lot_ids: Vec<u64>,
}

/// Reason an escrow reached terminal state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementReason {
    WinnerClaimed { winner: SeatId },
    EnvironmentalTollCollected { hazard_id: String },
    VoidedRefunded,
}

/// Deterministic ledger emitted by atomic escrow settlement or refund.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementLedger {
    pub proposal_id: u64,
    pub enforcement: WagerEnforcement,
    pub reason: SettlementReason,
    pub transfers: Vec<TransferEntry>,
    pub broker_fee_bps: u16,
    pub total_cards_transferred: usize,
    pub total_minerals_transferred: usize,
}

/// Validated, single-shot escrow holding unanimously consented non-soulbound
/// stakes until atomic winner settlement, environmental toll, or refund.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteEscrow {
    proposal_id: u64,
    enforcement: WagerEnforcement,
    stakes: BTreeMap<SeatId, WagerStake>,
    state: EscrowState,
}

impl AnteEscrow {
    /// Validates every policy, consent, soulbound, duplicate, and
    /// collection-floor invariant and locks the stakes into escrow.
    pub fn lock(
        proposal: AnteProposal,
        seat_starter_deck_counts: &BTreeMap<SeatId, usize>,
    ) -> Result<Self, AnteError> {
        if !proposal.policy.enabled {
            return Err(AnteError::AnteDisabled);
        }
        let kind = proposal.enforcement.kind();
        if !proposal.policy.allows(kind) {
            return Err(AnteError::EnforcementNotAllowed { kind });
        }

        let required = proposal.required_seat_count();
        if proposal.stakes.len() < required {
            return Err(AnteError::InsufficientSeats {
                actual: proposal.stakes.len(),
                required,
            });
        }

        let mut seen_cards = BTreeSet::new();
        let mut seen_lots = BTreeSet::new();
        let mut total_staked_items = 0usize;

        for (&seat_key, stake) in &proposal.stakes {
            if stake.seat != seat_key || !stake.opted_in {
                return Err(AnteError::NonUnanimousConsent { seat: seat_key });
            }

            let starter_decks = seat_starter_deck_counts
                .get(&seat_key)
                .copied()
                .ok_or(AnteError::MissingSeatFloor { seat: seat_key })?;
            if starter_decks < 1 {
                return Err(AnteError::CollectionFloorViolation { seat: seat_key });
            }

            if stake.cards.len() > usize::from(proposal.policy.max_wager_cards_per_seat) {
                return Err(AnteError::TooManyWageredCards {
                    seat: seat_key,
                    count: stake.cards.len(),
                    max_allowed: proposal.policy.max_wager_cards_per_seat,
                });
            }

            for card in &stake.cards {
                if !card.provenance.allows_action(TransferAction::AnteWager) {
                    return Err(AnteError::SoulboundCardRejected {
                        seat: seat_key,
                        card_instance_id: card.instance_id,
                    });
                }
                if !seen_cards.insert(card.instance_id) {
                    return Err(AnteError::DuplicateCardInstance {
                        card_instance_id: card.instance_id,
                    });
                }
                total_staked_items = total_staked_items.saturating_add(1);
            }

            for lot in &stake.mineral_lots {
                if !seen_lots.insert(lot.id) {
                    return Err(AnteError::DuplicateMineralLot { lot_id: lot.id });
                }
                total_staked_items = total_staked_items.saturating_add(1);
            }
        }

        if total_staked_items == 0 {
            return Err(AnteError::EmptyProposalStake);
        }

        Ok(Self {
            proposal_id: proposal.proposal_id,
            enforcement: proposal.enforcement,
            stakes: proposal.stakes,
            state: EscrowState::Locked,
        })
    }

    /// Returns the proposal identifier bound to this escrow.
    #[must_use]
    pub const fn proposal_id(&self) -> u64 {
        self.proposal_id
    }

    /// Returns the current lifecycle state of this escrow.
    #[must_use]
    pub const fn state(&self) -> EscrowState {
        self.state
    }

    /// Read-only view of the escrowed stakes.
    #[must_use]
    pub const fn stakes(&self) -> &BTreeMap<SeatId, WagerStake> {
        &self.stakes
    }

    /// Returns the enforcement configuration bound to this escrow.
    #[must_use]
    pub const fn enforcement(&self) -> &WagerEnforcement {
        &self.enforcement
    }

    /// Atomically settles all losing seats' escrowed stakes to `winner`.
    ///
    /// Re-verifies unanimous opt-in and soulbound immunity defensively before
    /// producing the deterministic transfer ledger.
    pub fn settle_to_winner(&mut self, winner: SeatId) -> Result<SettlementLedger, AnteError> {
        if self.state != EscrowState::Locked {
            return Err(AnteError::AlreadySettled {
                proposal_id: self.proposal_id,
            });
        }
        if !self.stakes.contains_key(&winner) {
            return Err(AnteError::UnknownWinnerSeat { seat: winner });
        }

        for (&seat_key, stake) in &self.stakes {
            if !stake.opted_in {
                return Err(AnteError::NonUnanimousConsent { seat: seat_key });
            }
            for card in &stake.cards {
                if !card.provenance.allows_action(TransferAction::AnteWager) {
                    return Err(AnteError::SoulboundCardRejected {
                        seat: seat_key,
                        card_instance_id: card.instance_id,
                    });
                }
            }
        }

        let mut transfers = Vec::new();
        let mut total_cards = 0usize;
        let mut total_minerals = 0usize;

        for (&seat_key, stake) in &self.stakes {
            if seat_key == winner || stake.is_empty() {
                continue;
            }
            let card_ids: Vec<u64> = stake.cards.iter().map(|c| c.instance_id).collect();
            let lot_ids: Vec<u64> = stake.mineral_lots.iter().map(|l| l.id).collect();
            total_cards = total_cards.saturating_add(card_ids.len());
            total_minerals = total_minerals.saturating_add(lot_ids.len());
            transfers.push(TransferEntry {
                from_seat: seat_key,
                to_seat: Some(winner),
                card_instance_ids: card_ids,
                mineral_lot_ids: lot_ids,
            });
        }

        self.state = EscrowState::Settled;
        Ok(SettlementLedger {
            proposal_id: self.proposal_id,
            broker_fee_bps: self.enforcement.broker_fee_bps(),
            enforcement: self.enforcement.clone(),
            reason: SettlementReason::WinnerClaimed { winner },
            transfers,
            total_cards_transferred: total_cards,
            total_minerals_transferred: total_minerals,
        })
    }

    /// Atomically forfeits staked non-soulbound items to an environmental
    /// anomaly/hazard toll (`to_seat: None`).
    pub fn settle_environmental_toll(&mut self) -> Result<SettlementLedger, AnteError> {
        if self.state != EscrowState::Locked {
            return Err(AnteError::AlreadySettled {
                proposal_id: self.proposal_id,
            });
        }
        let hazard_id = match &self.enforcement {
            WagerEnforcement::EnvironmentalEnforced { hazard_id, .. } => hazard_id.clone(),
            WagerEnforcement::PlayerNegotiated | WagerEnforcement::NpcEnforced { .. } => {
                return Err(AnteError::WrongSettlementMode);
            }
        };

        for (&seat_key, stake) in &self.stakes {
            if !stake.opted_in {
                return Err(AnteError::NonUnanimousConsent { seat: seat_key });
            }
            for card in &stake.cards {
                if !card.provenance.allows_action(TransferAction::AnteWager) {
                    return Err(AnteError::SoulboundCardRejected {
                        seat: seat_key,
                        card_instance_id: card.instance_id,
                    });
                }
            }
        }

        let mut transfers = Vec::new();
        let mut total_cards = 0usize;
        let mut total_minerals = 0usize;

        for (&seat_key, stake) in &self.stakes {
            if stake.is_empty() {
                continue;
            }
            let card_ids: Vec<u64> = stake.cards.iter().map(|c| c.instance_id).collect();
            let lot_ids: Vec<u64> = stake.mineral_lots.iter().map(|l| l.id).collect();
            total_cards = total_cards.saturating_add(card_ids.len());
            total_minerals = total_minerals.saturating_add(lot_ids.len());
            transfers.push(TransferEntry {
                from_seat: seat_key,
                to_seat: None,
                card_instance_ids: card_ids,
                mineral_lot_ids: lot_ids,
            });
        }

        self.state = EscrowState::Settled;
        Ok(SettlementLedger {
            proposal_id: self.proposal_id,
            broker_fee_bps: 0,
            enforcement: self.enforcement.clone(),
            reason: SettlementReason::EnvironmentalTollCollected { hazard_id },
            transfers,
            total_cards_transferred: total_cards,
            total_minerals_transferred: total_minerals,
        })
    }

    /// Cancels a locked escrow and refunds all stakes (zero transfers).
    pub fn refund_all(&mut self) -> Result<SettlementLedger, AnteError> {
        if self.state != EscrowState::Locked {
            return Err(AnteError::AlreadySettled {
                proposal_id: self.proposal_id,
            });
        }
        self.state = EscrowState::Refunded;
        Ok(SettlementLedger {
            proposal_id: self.proposal_id,
            broker_fee_bps: 0,
            enforcement: self.enforcement.clone(),
            reason: SettlementReason::VoidedRefunded,
            transfers: Vec::new(),
            total_cards_transferred: 0,
            total_minerals_transferred: 0,
        })
    }
}
