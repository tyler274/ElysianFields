//! Opt-in unanimous Ante Wager Modal state bridge defaulting disabled, rendering
//! consent checkboxes per seat across all 3 enforcement modes, blocking
//! `SoulboundStarter` cards with explicit error banners, and executing atomic
//! accept/decline and escrow settlement transitions.

use std::collections::BTreeMap;

use bevy::ecs::resource::Resource;
use ef_lapidary_extraction::{
    AnteError, AnteEscrow, AntePolicy, AnteProposal, EscrowState, OwnedCard, RoughMineralLot,
    SeatId, SettlementLedger, TransferAction, WagerEnforcement, WagerEnforcementKind, WagerStake,
};
use serde::{Deserialize, Serialize};

/// Per-seat consent checkbox row inside the Ante Wager modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatConsentRow {
    /// Seat identifier (`0..N`).
    pub seat: SeatId,
    /// Display name for the seat row.
    pub label: String,
    /// Explicit opt-in consent checkbox state.
    pub opted_in: bool,
    /// Verified legal starter deck count (`>= 1` required to wager).
    pub starter_deck_count: usize,
    /// Non-soulbound card instances proposed by this seat.
    pub staked_cards: Vec<OwnedCard>,
    /// Secured mineral lots proposed by this seat.
    pub staked_minerals: Vec<RoughMineralLot>,
}

impl SeatConsentRow {
    /// Constructs an unconsented seat row with starter deck floor count.
    #[must_use]
    pub fn new(seat: SeatId, label: impl Into<String>, starter_deck_count: usize) -> Self {
        Self {
            seat,
            label: label.into(),
            opted_in: false,
            starter_deck_count,
            staked_cards: Vec::new(),
            staked_minerals: Vec::new(),
        }
    }
}

/// Explicit UI error banner shown inside the Ante Wager modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteModalErrorBanner {
    /// Stable short error code.
    pub code: String,
    /// Plain-ASCII diagnostic message.
    pub message: String,
    /// `true` when this banner specifically blocked a `SoulboundStarter` card.
    pub blocks_soulbound: bool,
}

/// Lifecycle state of the Ante Wager modal interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum AnteModalDecision {
    /// No active decision submitted yet.
    #[default]
    Idle,
    /// Modal accepted unanimously and escrow locked atomically.
    AcceptedLocked,
    /// Modal declined and closed cleanly without locking escrow.
    DeclinedClosed,
    /// Escrow settled atomically to winner or environmental toll.
    Settled,
    /// Escrow refunded atomically with zero transfers.
    Refunded,
}

/// Headless-safe ECS resource backing the opt-in unanimous Ante Wager modal.
#[derive(Resource, Debug, Clone)]
pub struct AnteWagerModalState {
    /// Modal visibility (`false` by default).
    pub open: bool,
    /// Policy gate (strictly defaults to `AntePolicy::disabled()`).
    pub policy: AntePolicy,
    /// Active proposal identifier.
    pub proposal_id: u64,
    /// Active enforcement mode across all 3 supported kinds.
    pub enforcement: WagerEnforcement,
    /// Minimum participating seats configured for the proposal.
    pub min_wagering_seats: usize,
    /// Per-seat consent checkboxes and proposed stakes.
    pub seats: BTreeMap<SeatId, SeatConsentRow>,
    /// Explicit error banner displayed when validation fails closed.
    pub error_banner: Option<AnteModalErrorBanner>,
    /// Validated locked escrow, populated only after atomic unanimous accept.
    pub escrow: Option<AnteEscrow>,
    /// Settlement or refund ledger produced by terminal escrow transition.
    pub last_ledger: Option<SettlementLedger>,
    /// Last modal interaction outcome.
    pub decision: AnteModalDecision,
    /// Derived indicator: `true` only when every seat consents and policy permits locking.
    pub unanimous_ready: bool,
    /// Number of blocked attempts to wager a `SoulboundStarter` card.
    pub soulbound_blocked_count: usize,
}

impl Default for AnteWagerModalState {
    fn default() -> Self {
        let mut seats = BTreeMap::new();
        let _ = seats.insert(0, SeatConsentRow::new(0, "Seat 1 (Host)", 1));
        let _ = seats.insert(1, SeatConsentRow::new(1, "Seat 2 (Guest)", 1));
        Self {
            open: false,
            policy: AntePolicy::disabled(),
            proposal_id: 1,
            enforcement: WagerEnforcement::PlayerNegotiated,
            min_wagering_seats: 2,
            seats,
            error_banner: None,
            escrow: None,
            last_ledger: None,
            decision: AnteModalDecision::Idle,
            unanimous_ready: false,
            soulbound_blocked_count: 0,
        }
    }
}

impl AnteWagerModalState {
    /// Lists all 3 enforcement mode kinds supported by the modal UI.
    pub const ALL_ENFORCEMENT_KINDS: [WagerEnforcementKind; 3] = [
        WagerEnforcementKind::PlayerNegotiated,
        WagerEnforcementKind::NpcEnforced,
        WagerEnforcementKind::EnvironmentalEnforced,
    ];

    /// Plain-ASCII label for an enforcement kind.
    #[must_use]
    pub const fn enforcement_label(kind: WagerEnforcementKind) -> &'static str {
        match kind {
            WagerEnforcementKind::PlayerNegotiated => "Player Negotiated",
            WagerEnforcementKind::NpcEnforced => "NPC Enforced Broker",
            WagerEnforcementKind::EnvironmentalEnforced => "Environmental Anomaly Toll",
        }
    }

    /// Opens the modal for review. Does NOT enable ante policy implicitly.
    pub fn open_modal(&mut self) {
        self.open = true;
        self.recompute_unanimous_ready();
    }

    /// Closes the modal via explicit decline/cancel without mutating any escrow.
    pub fn decline_and_close(&mut self) {
        self.open = false;
        self.error_banner = None;
        self.decision = AnteModalDecision::DeclinedClosed;
        self.recompute_unanimous_ready();
    }

    /// Enables or disables the match-level ante policy across all 3 enforcement modes.
    pub fn set_policy_enabled(&mut self, enabled: bool) {
        if enabled {
            self.policy = AntePolicy::enabled_with(Self::ALL_ENFORCEMENT_KINDS.to_vec(), 2);
        } else {
            self.policy = AntePolicy::disabled();
        }
        self.error_banner = None;
        self.recompute_unanimous_ready();
    }

    /// Switches the proposal's enforcement mode (`PlayerNegotiated`, `NpcEnforced`, or `EnvironmentalEnforced`).
    pub fn select_enforcement(&mut self, enforcement: WagerEnforcement) {
        self.min_wagering_seats = match enforcement {
            WagerEnforcement::EnvironmentalEnforced { .. } => 1,
            WagerEnforcement::PlayerNegotiated | WagerEnforcement::NpcEnforced { .. } => 2,
        };
        self.enforcement = enforcement;
        self.error_banner = None;
        self.recompute_unanimous_ready();
    }

    /// Sets a seat's explicit opt-in consent checkbox state.
    pub fn set_seat_consent(&mut self, seat: SeatId, opted_in: bool) {
        if let Some(row) = self.seats.get_mut(&seat) {
            row.opted_in = opted_in;
            self.error_banner = None;
        }
        self.recompute_unanimous_ready();
    }

    /// Attempts to stage a card stake for `seat`.
    ///
    /// Immediately blocks `CardProvenance::SoulboundStarter` cards with an
    /// explicit error banner and never adds them to `staked_cards`.
    pub fn add_card_stake(&mut self, seat: SeatId, card: OwnedCard) -> Result<(), AnteError> {
        if !card.provenance.allows_action(TransferAction::AnteWager) {
            self.soulbound_blocked_count = self.soulbound_blocked_count.saturating_add(1);
            let err = AnteError::SoulboundCardRejected {
                seat,
                card_instance_id: card.instance_id,
            };
            self.error_banner = Some(AnteModalErrorBanner {
                code: "SOULBOUND_STARTER_BLOCKED".to_owned(),
                message: crate::sanitize_ascii_bounded(&format!(
                    "Blocked SoulboundStarter card {} (instance {}) on seat {}: starter floor cards can never be wagered.",
                    card.base_card_id, card.instance_id, seat
                )),
                blocks_soulbound: true,
            });
            self.recompute_unanimous_ready();
            return Err(err);
        }

        let row = self.seats.entry(seat).or_insert_with(|| {
            SeatConsentRow::new(seat, format!("Seat {}", u16::from(seat) + 1), 1)
        });
        if !row
            .staked_cards
            .iter()
            .any(|existing| existing.instance_id == card.instance_id)
        {
            row.staked_cards.push(card);
        }
        self.error_banner = None;
        self.recompute_unanimous_ready();
        Ok(())
    }

    /// Removes a staged card stake from `seat`, if present.
    pub fn remove_card_stake(&mut self, seat: SeatId, card_instance_id: u64) {
        if let Some(row) = self.seats.get_mut(&seat) {
            row.staked_cards
                .retain(|c| c.instance_id != card_instance_id);
        }
        self.recompute_unanimous_ready();
    }

    /// Stages a secured mineral lot for `seat`.
    pub fn add_mineral_stake(&mut self, seat: SeatId, lot: RoughMineralLot) {
        let row = self.seats.entry(seat).or_insert_with(|| {
            SeatConsentRow::new(seat, format!("Seat {}", u16::from(seat) + 1), 1)
        });
        if !row.staked_minerals.iter().any(|l| l.id == lot.id) {
            row.staked_minerals.push(lot);
        }
        self.error_banner = None;
        self.recompute_unanimous_ready();
    }

    /// Builds an [`AnteProposal`] and starter-deck floor map from the current modal state.
    #[must_use]
    pub fn build_proposal(&self) -> (AnteProposal, BTreeMap<SeatId, usize>) {
        let mut stakes = BTreeMap::new();
        let mut floors = BTreeMap::new();
        for (&seat, row) in &self.seats {
            let _ = stakes.insert(
                seat,
                WagerStake::new(
                    seat,
                    row.staked_cards.clone(),
                    row.staked_minerals.clone(),
                    row.opted_in,
                ),
            );
            let _ = floors.insert(seat, row.starter_deck_count);
        }
        let proposal = AnteProposal {
            proposal_id: self.proposal_id,
            enforcement: self.enforcement.clone(),
            policy: self.policy.clone(),
            stakes,
            min_wagering_seats: self.min_wagering_seats,
        };
        (proposal, floors)
    }

    /// Atomically validates unanimous consent, policy, enforcement mode,
    /// soulbound immunity, and collection floor, locking escrow on success.
    pub fn accept_and_lock(&mut self) -> Result<EscrowState, AnteError> {
        let (proposal, floors) = self.build_proposal();
        match AnteEscrow::lock(proposal, &floors) {
            Ok(escrow) => {
                let state = escrow.state();
                self.escrow = Some(escrow);
                self.error_banner = None;
                self.decision = AnteModalDecision::AcceptedLocked;
                self.open = false;
                self.recompute_unanimous_ready();
                Ok(state)
            }
            Err(err) => {
                let blocks_soulbound = matches!(err, AnteError::SoulboundCardRejected { .. });
                let code = match &err {
                    AnteError::AnteDisabled => "ANTE_DISABLED",
                    AnteError::EnforcementNotAllowed { .. } => "ENFORCEMENT_NOT_ALLOWED",
                    AnteError::InsufficientSeats { .. } => "INSUFFICIENT_SEATS",
                    AnteError::NonUnanimousConsent { .. } => "NON_UNANIMOUS_CONSENT",
                    AnteError::SoulboundCardRejected { .. } => "SOULBOUND_STARTER_BLOCKED",
                    AnteError::CollectionFloorViolation { .. } => "COLLECTION_FLOOR_VIOLATION",
                    AnteError::TooManyWageredCards { .. } => "TOO_MANY_CARDS",
                    AnteError::EmptyProposalStake => "EMPTY_STAKE",
                    AnteError::DuplicateCardInstance { .. } => "DUPLICATE_CARD",
                    AnteError::DuplicateMineralLot { .. } => "DUPLICATE_LOT",
                    AnteError::UnknownWinnerSeat { .. } => "UNKNOWN_WINNER",
                    AnteError::AlreadySettled { .. } => "ALREADY_SETTLED",
                    AnteError::WrongSettlementMode => "WRONG_SETTLEMENT_MODE",
                    AnteError::MissingSeatFloor { .. } => "MISSING_SEAT_FLOOR",
                };
                self.error_banner = Some(AnteModalErrorBanner {
                    code: code.to_owned(),
                    message: crate::sanitize_ascii_bounded(&err.to_string()),
                    blocks_soulbound,
                });
                self.recompute_unanimous_ready();
                Err(err)
            }
        }
    }

    /// Atomically settles the locked escrow to `winner`.
    pub fn settle_winner(&mut self, winner: SeatId) -> Result<SettlementLedger, AnteError> {
        let Some(escrow) = self.escrow.as_mut() else {
            return Err(AnteError::EmptyProposalStake);
        };
        let ledger = escrow.settle_to_winner(winner)?;
        self.last_ledger = Some(ledger.clone());
        self.decision = AnteModalDecision::Settled;
        Ok(ledger)
    }

    /// Atomically forfeits staked non-soulbound items to the environmental hazard toll.
    pub fn settle_environmental_toll(&mut self) -> Result<SettlementLedger, AnteError> {
        let Some(escrow) = self.escrow.as_mut() else {
            return Err(AnteError::EmptyProposalStake);
        };
        let ledger = escrow.settle_environmental_toll()?;
        self.last_ledger = Some(ledger.clone());
        self.decision = AnteModalDecision::Settled;
        Ok(ledger)
    }

    /// Atomically cancels and refunds a locked escrow.
    pub fn refund_escrow(&mut self) -> Result<SettlementLedger, AnteError> {
        let Some(escrow) = self.escrow.as_mut() else {
            return Err(AnteError::EmptyProposalStake);
        };
        let ledger = escrow.refund_all()?;
        self.last_ledger = Some(ledger.clone());
        self.decision = AnteModalDecision::Refunded;
        Ok(ledger)
    }

    /// Recomputes whether the current draft satisfies unanimous consent and staking gates.
    pub fn recompute_unanimous_ready(&mut self) {
        let (proposal, floors) = self.build_proposal();
        let has_items = self
            .seats
            .values()
            .any(|row| !row.staked_cards.is_empty() || !row.staked_minerals.is_empty());
        let has_soulbound = self.seats.values().any(|row| {
            row.staked_cards
                .iter()
                .any(|card| !card.provenance.allows_action(TransferAction::AnteWager))
        });
        let floors_ok = self
            .seats
            .keys()
            .all(|seat| floors.get(seat).copied().unwrap_or(0) >= 1);
        self.unanimous_ready = self.policy.allows(self.enforcement.kind())
            && proposal.all_seats_opted_in()
            && has_items
            && !has_soulbound
            && floors_ok;
    }
}
