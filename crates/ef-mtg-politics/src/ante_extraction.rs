//! Commander Ante extraction escrow, starter-deck protection, and learned design vault.
//!
//! Integrates with [`crate::wagers`], [`crate::deals`], [`crate::monarch`],
//! [`crate::goad`], and [`crate::redaction`] to provide:
//! - [`StarterDeckProtection`]: sticky protection guaranteeing starter-protected
//!   cards and starter decks can never be wagered, traded, or lost.
//! - [`LearnedDesignVault`]: append-only vault of acquired gem/intaglio faceting
//!   designs that is strictly monotonic and never loses designs on defeat or failed
//!   extraction.
//! - [`AnteEscrowSession`]: 4-player Commander pod escrow supporting
//!   [`WagerEnforcementMode::PlayerNegotiated`],
//!   [`WagerEnforcementMode::NpcEnforced`], and
//!   [`WagerEnforcementMode::EnvironmentalEnforced`], atomic single-shot settlement,
//!   betrayal penalty accounting, and per-seat hidden-deal redaction.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_mtg_rules::{GameState, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::deals::{DealError, DealId, DealStatus, DealTerms, PoliticsBoard};
use crate::goad::GoadTracker;
use crate::monarch::{InitiativeState, MonarchState};
use crate::redaction::{RedactedGameView, redact_for_seat};
use crate::wagers::{
    BPS_SCALE, BindingTreatyWager, EscrowStakeRef, TreatyWagerError, WagerEnforcementKind,
    WagerEnforcementMode, clamp_bps,
};

/// Maximum seat count for a standard multiplayer Commander Ante pod.
pub const MAX_POD_SEATS: usize = 4;

/// Stable identifier for a gem or intaglio faceting design.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FacetingDesignId(pub u64);

impl fmt::Display for FacetingDesignId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "design#{}", self.0)
    }
}

/// Transfer or loss vector evaluated against [`StarterDeckProtection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetTransferKind {
    /// Opt-in Ante wager pledge or forfeiture.
    AnteWager,
    /// Player-to-player trade.
    Trade,
    /// Failed PvPvE extraction loss.
    ExtractionLoss,
    /// Penalty forfeiture from a breached deal or betrayal.
    BetrayalForfeit,
    /// Environmental hazard toll forfeiture.
    EnvironmentalToll,
}

/// Card instance tracked inside a pod seat's inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardAsset {
    /// Unique card instance identifier.
    pub instance_id: u64,
    /// Logical card definition identifier.
    pub card_def_id: String,
    /// When `true`, this card is permanently immune to wagering, trading, or loss.
    pub starter_protected: bool,
    /// Optional deck identifier owning this card (for starter-deck locking).
    pub deck_id: Option<String>,
}

impl CardAsset {
    /// Constructs a new card asset record.
    #[must_use]
    pub fn new(
        instance_id: u64,
        card_def_id: impl Into<String>,
        starter_protected: bool,
        deck_id: Option<String>,
    ) -> Self {
        Self {
            instance_id,
            card_def_id: card_def_id.into(),
            starter_protected,
            deck_id,
        }
    }

    /// Returns `true` if the card itself carries the sticky `starter_protected` flag.
    #[must_use]
    pub const fn is_starter_protected(&self) -> bool {
        self.starter_protected
    }

    /// Returns `true` if the card's own flag allows transfer.
    #[must_use]
    pub const fn can_transfer(&self) -> bool {
        !self.starter_protected
    }
}

/// Fungible raw gem/mineral lot tracked inside an extraction run or escrow session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawGemLot {
    /// Unique mineral lot identifier.
    pub lot_id: u64,
    /// Mineral species identifier.
    pub mineral_id: String,
    /// Conserved integer quantity of raw material units.
    pub units: u64,
    /// `false` while unextracted (at risk during PvPvE extraction); `true` once secured.
    pub extracted: bool,
}

impl RawGemLot {
    /// Creates an unextracted raw gem lot that is riskable during extraction runs.
    #[must_use]
    pub fn new_unextracted(lot_id: u64, mineral_id: impl Into<String>, units: u64) -> Self {
        Self {
            lot_id,
            mineral_id: mineral_id.into(),
            units,
            extracted: false,
        }
    }

    /// Creates a safely extracted raw gem lot secured in a seat's stash.
    #[must_use]
    pub fn new_extracted(lot_id: u64, mineral_id: impl Into<String>, units: u64) -> Self {
        Self {
            lot_id,
            mineral_id: mineral_id.into(),
            units,
            extracted: true,
        }
    }
}

/// Metadata record for a permanently learned gem or intaglio faceting design.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetingDesignRecord {
    /// Unique design identifier.
    pub id: FacetingDesignId,
    /// Human-readable pattern name.
    pub label: String,
    /// `true` for reverse/front intaglio carving schematics.
    pub is_intaglio: bool,
    /// Turn or run index when the design was acquired.
    pub learned_on_turn: u32,
}

impl FacetingDesignRecord {
    /// Constructs a new learned design record.
    #[must_use]
    pub fn new(
        id: FacetingDesignId,
        label: impl Into<String>,
        is_intaglio: bool,
        learned_on_turn: u32,
    ) -> Self {
        Self {
            id,
            label: label.into(),
            is_intaglio,
            learned_on_turn,
        }
    }
}

/// Errors emitted by [`StarterDeckProtection`] and [`AnteEscrowSession`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AnteExtractionError {
    /// Starter-protected card or deck cannot be wagered, traded, or lost.
    #[error("starter-protected card {card_id} cannot undergo {action:?}")]
    StarterProtectedCard {
        /// Protected card instance identifier.
        card_id: u64,
        /// Rejected transfer or loss vector.
        action: AssetTransferKind,
    },
    /// Attempted to register a starter deck with an empty ID or no cards.
    #[error("starter deck '{deck_id}' must have a non-empty id and at least one card")]
    InvalidStarterDeck {
        /// Supplied deck identifier.
        deck_id: String,
    },
    /// Pod exceeded [`MAX_POD_SEATS`].
    #[error("pod exceeds maximum size of {max} seats")]
    PodFull {
        /// Maximum supported seats.
        max: usize,
    },
    /// Seat is not registered in this escrow session.
    #[error("player {seat} is not registered in escrow session {session_id}")]
    UnknownSeat {
        /// Escrow session identifier.
        session_id: u64,
        /// Missing seat identifier.
        seat: PlayerId,
    },
    /// Card instance was not found in the expected seat's inventory.
    #[error("card {card_id} is not owned by player {seat}")]
    CardNotOwned {
        /// Card instance identifier.
        card_id: u64,
        /// Seat expected to own the card.
        seat: PlayerId,
    },
    /// Raw gem lot was not found in the expected seat's inventory.
    #[error("gem lot {lot_id} is not owned by player {seat}")]
    GemLotNotOwned {
        /// Gem lot identifier.
        lot_id: u64,
        /// Seat expected to own the lot.
        seat: PlayerId,
    },
    /// Duplicate card instance ID encountered across inventories or pledges.
    #[error("duplicate card instance {card_id} in escrow session")]
    DuplicateCardInstance {
        /// Duplicate card instance identifier.
        card_id: u64,
    },
    /// Duplicate raw gem lot ID encountered across inventories or pledges.
    #[error("duplicate gem lot {lot_id} in escrow session")]
    DuplicateGemLot {
        /// Duplicate gem lot identifier.
        lot_id: u64,
    },
    /// Fewer than required seats participated in the escrow lock.
    #[error("escrow requires at least {required} seat(s), got {actual}")]
    InsufficientSeats {
        /// Required seat count.
        required: usize,
        /// Actual seat count.
        actual: usize,
    },
    /// At least one seat has not opted into the Ante escrow.
    #[error("unanimous consent violated: player {seat} has not opted in")]
    NonUnanimousConsent {
        /// Dissenting or unconsented seat.
        seat: PlayerId,
    },
    /// Attempted to lock an escrow session with zero pledged cards and zero pledged gem lots.
    #[error("escrow session {session_id} requires at least one pledged card or gem lot")]
    EmptyPledge {
        /// Escrow session identifier.
        session_id: u64,
    },
    /// Escrow session is not in the required lifecycle state.
    #[error("escrow session {session_id} expected {expected:?}, got {actual:?}")]
    InvalidStatus {
        /// Escrow session identifier.
        session_id: u64,
        /// Required lifecycle state.
        expected: EscrowSessionStatus,
        /// Current lifecycle state.
        actual: EscrowSessionStatus,
    },
    /// Escrow session has already been settled or refunded (single-shot guard).
    #[error("escrow session {session_id} has already been finalized ({status:?})")]
    AlreadySettled {
        /// Escrow session identifier.
        session_id: u64,
        /// Final lifecycle state.
        status: EscrowSessionStatus,
    },
    /// Referenced winner, offender, or beneficiary is invalid for this operation.
    #[error("invalid settlement participant {player}: {reason}")]
    InvalidParticipant {
        /// Invalid participant seat.
        player: PlayerId,
        /// Diagnostic reason.
        reason: String,
    },
    /// Linked deal error from [`PoliticsBoard`].
    #[error("deal error: {0}")]
    Deal(#[from] DealError),
    /// Linked wager error from [`BindingTreatyWager`].
    #[error("wager error: {0}")]
    Wager(#[from] TreatyWagerError),
}

/// Sticky protection ledger ensuring starter-protected cards and decks can never
/// be wagered, traded, or lost under any Ante or PvPvE extraction outcome.
///
/// Intentionally exposes zero remove, unprotect, or clear methods.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StarterDeckProtection {
    protected_card_ids: BTreeSet<u64>,
    protected_deck_ids: BTreeSet<String>,
    deck_cards: BTreeMap<String, BTreeSet<u64>>,
    owner_starter_decks: BTreeMap<PlayerId, BTreeSet<String>>,
}

impl StarterDeckProtection {
    /// Creates an empty starter-deck protection ledger.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            protected_card_ids: BTreeSet::new(),
            protected_deck_ids: BTreeSet::new(),
            deck_cards: BTreeMap::new(),
            owner_starter_decks: BTreeMap::new(),
        }
    }

    /// Registers a starter deck and permanently protects its deck ID and every card ID.
    pub fn register_starter_deck(
        &mut self,
        owner: PlayerId,
        deck_id: impl Into<String>,
        card_ids: impl IntoIterator<Item = u64>,
    ) -> Result<(), AnteExtractionError> {
        let deck_id = deck_id.into();
        let collected: BTreeSet<u64> = card_ids.into_iter().collect();
        if deck_id.is_empty() || collected.is_empty() {
            return Err(AnteExtractionError::InvalidStarterDeck { deck_id });
        }

        for &card_id in &collected {
            let _ = self.protected_card_ids.insert(card_id);
        }
        let _ = self.protected_deck_ids.insert(deck_id.clone());
        let entry = self.deck_cards.entry(deck_id.clone()).or_default();
        entry.extend(collected);
        let _ = self
            .owner_starter_decks
            .entry(owner)
            .or_default()
            .insert(deck_id);
        Ok(())
    }

    /// Permanently marks an individual card instance as starter-protected.
    pub fn protect_card(&mut self, card_id: u64) {
        let _ = self.protected_card_ids.insert(card_id);
    }

    /// Permanently marks an entire deck identifier as starter-protected.
    pub fn protect_deck(&mut self, deck_id: impl Into<String>) {
        let deck_id = deck_id.into();
        if !deck_id.is_empty() {
            let _ = self.protected_deck_ids.insert(deck_id);
        }
    }

    /// Returns `true` if `card_id` is permanently protected.
    #[must_use]
    pub fn is_card_protected(&self, card_id: u64) -> bool {
        self.protected_card_ids.contains(&card_id)
    }

    /// Returns `true` if `deck_id` is permanently protected.
    #[must_use]
    pub fn is_deck_protected(&self, deck_id: &str) -> bool {
        self.protected_deck_ids.contains(deck_id)
    }

    /// Returns `true` if `card` is protected by its flag, card ID, or deck ID.
    #[must_use]
    pub fn is_asset_protected(&self, card: &CardAsset) -> bool {
        card.starter_protected
            || self.is_card_protected(card.instance_id)
            || card
                .deck_id
                .as_deref()
                .is_some_and(|deck| self.is_deck_protected(deck))
    }

    /// Fails closed if `card` is starter-protected under any transfer or loss vector.
    pub fn validate_transfer(
        &self,
        card: &CardAsset,
        action: AssetTransferKind,
    ) -> Result<(), AnteExtractionError> {
        if self.is_asset_protected(card) {
            return Err(AnteExtractionError::StarterProtectedCard {
                card_id: card.instance_id,
                action,
            });
        }
        Ok(())
    }

    /// Fails closed if `card_id` is registered as starter-protected.
    pub fn validate_card_id_transfer(
        &self,
        card_id: u64,
        action: AssetTransferKind,
    ) -> Result<(), AnteExtractionError> {
        if self.is_card_protected(card_id) {
            return Err(AnteExtractionError::StarterProtectedCard { card_id, action });
        }
        Ok(())
    }

    /// Returns `true` if `owner` has at least one registered starter deck.
    #[must_use]
    pub fn has_legal_starter_deck(&self, owner: PlayerId) -> bool {
        self.owner_starter_decks
            .get(&owner)
            .is_some_and(|decks| !decks.is_empty())
    }

    /// Returns the number of permanently protected card instances.
    #[must_use]
    pub fn protected_card_count(&self) -> usize {
        self.protected_card_ids.len()
    }

    /// Returns the number of permanently protected deck IDs.
    #[must_use]
    pub fn protected_deck_count(&self) -> usize {
        self.protected_deck_ids.len()
    }

    /// Returns all permanently protected card instance IDs.
    #[must_use]
    pub const fn protected_card_ids(&self) -> &BTreeSet<u64> {
        &self.protected_card_ids
    }

    /// Returns all permanently protected deck identifiers.
    #[must_use]
    pub const fn protected_deck_ids(&self) -> &BTreeSet<String> {
        &self.protected_deck_ids
    }
}

/// Append-only vault of acquired gem and intaglio faceting designs per player seat.
///
/// Learned designs are strictly monotonic: this type exposes zero remove, clear,
/// drain, or overwrite APIs. Defeats and failed extractions never remove designs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LearnedDesignVault {
    designs: BTreeMap<PlayerId, BTreeMap<FacetingDesignId, FacetingDesignRecord>>,
}

impl LearnedDesignVault {
    /// Creates an empty learned design vault.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            designs: BTreeMap::new(),
        }
    }

    /// Permanently learns `record` for `seat`.
    ///
    /// Returns `true` if the design was newly acquired, or `false` if already known
    /// (preserving the original record intact).
    pub fn learn(&mut self, seat: PlayerId, record: FacetingDesignRecord) -> bool {
        let seat_map = self.designs.entry(seat).or_default();
        if seat_map.contains_key(&record.id) {
            return false;
        }
        let _ = seat_map.insert(record.id, record);
        true
    }

    /// Returns `true` if `seat` has permanently learned design `id`.
    #[must_use]
    pub fn has_design(&self, seat: PlayerId, id: FacetingDesignId) -> bool {
        self.designs
            .get(&seat)
            .is_some_and(|seat_map| seat_map.contains_key(&id))
    }

    /// Returns the number of designs permanently learned by `seat`.
    #[must_use]
    pub fn design_count(&self, seat: PlayerId) -> usize {
        self.designs.get(&seat).map_or(0, BTreeMap::len)
    }

    /// Returns the total number of `(seat, design)` records held in the vault.
    #[must_use]
    pub fn total_design_count(&self) -> usize {
        self.designs.values().map(BTreeMap::len).sum()
    }

    /// Returns all design IDs learned by `seat` in deterministic sorted order.
    #[must_use]
    pub fn design_ids_for(&self, seat: PlayerId) -> BTreeSet<FacetingDesignId> {
        self.designs
            .get(&seat)
            .map(|seat_map| seat_map.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Returns all design records learned by `seat` in deterministic ID order.
    #[must_use]
    pub fn designs_for(&self, seat: PlayerId) -> Vec<&FacetingDesignRecord> {
        self.designs
            .get(&seat)
            .map(|seat_map| seat_map.values().collect())
            .unwrap_or_default()
    }

    /// Explicit no-op hook executed on defeat or failed extraction, proving learned
    /// design count never decreases. Returns the retained count for `seat`.
    #[must_use]
    pub fn retain_on_defeat(&self, seat: PlayerId) -> usize {
        self.design_count(seat)
    }

    /// Returns `true` if every design in `other` is also present in `self`.
    #[must_use]
    pub fn is_superset_of(&self, other: &Self) -> bool {
        other.designs.iter().all(|(seat, other_map)| {
            self.designs
                .get(seat)
                .is_some_and(|self_map| other_map.keys().all(|id| self_map.contains_key(id)))
        })
    }
}

/// Asset inventory held by a single seat inside an [`AnteEscrowSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatInventory {
    /// Seat owning this inventory.
    pub seat: PlayerId,
    /// Card instances currently owned by `seat`.
    pub cards: BTreeMap<u64, CardAsset>,
    /// Raw gem/mineral lots currently owned by `seat`.
    pub gem_lots: BTreeMap<u64, RawGemLot>,
}

impl SeatInventory {
    /// Creates an empty inventory for `seat`.
    #[must_use]
    pub const fn new(seat: PlayerId) -> Self {
        Self {
            seat,
            cards: BTreeMap::new(),
            gem_lots: BTreeMap::new(),
        }
    }

    /// Adds a card instance to this seat's inventory, rejecting duplicate IDs.
    pub fn add_card(&mut self, card: CardAsset) -> Result<(), AnteExtractionError> {
        if self.cards.contains_key(&card.instance_id) {
            return Err(AnteExtractionError::DuplicateCardInstance {
                card_id: card.instance_id,
            });
        }
        let _ = self.cards.insert(card.instance_id, card);
        Ok(())
    }

    /// Adds a raw gem lot to this seat's inventory, rejecting duplicate lot IDs.
    pub fn add_gem_lot(&mut self, lot: RawGemLot) -> Result<(), AnteExtractionError> {
        if self.gem_lots.contains_key(&lot.lot_id) {
            return Err(AnteExtractionError::DuplicateGemLot { lot_id: lot.lot_id });
        }
        let _ = self.gem_lots.insert(lot.lot_id, lot);
        Ok(())
    }

    /// Returns the total raw gem units currently held by this seat.
    #[must_use]
    pub fn total_gem_units(&self) -> u64 {
        self.gem_lots
            .values()
            .fold(0u64, |acc, lot| acc.saturating_add(lot.units))
    }

    /// Returns the IDs of all unextracted (at-risk) raw gem lots held by this seat.
    #[must_use]
    pub fn unextracted_gem_lot_ids(&self) -> Vec<u64> {
        self.gem_lots
            .values()
            .filter(|lot| !lot.extracted)
            .map(|lot| lot.lot_id)
            .collect()
    }

    /// Returns the number of card instances currently owned by this seat.
    #[must_use]
    pub fn card_count(&self) -> usize {
        self.cards.len()
    }
}

/// Lifecycle state of an [`AnteEscrowSession`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscrowSessionStatus {
    /// Accepting seat registrations, stakes, hidden deals, and consent updates.
    Open,
    /// Unanimous consent verified and pledged stakes locked for match resolution.
    Locked,
    /// Outcome settled atomically (single-shot terminal state).
    Settled,
    /// Stakes refunded without transfer (single-shot terminal state).
    Refunded,
}

/// Per-seat outcome inside a PvPvE extraction run settlement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractionOutcome {
    /// Seat extracted safely, securing all unextracted gem lots.
    Extracted {
        /// Extracting seat.
        seat: PlayerId,
    },
    /// Seat failed extraction and forfeits only unextracted raw gem lots and pledged
    /// non-starter Ante cards.
    FailedExtraction {
        /// Failing seat.
        seat: PlayerId,
        /// Human-readable loss cause.
        reason: String,
    },
    /// Seat betrayed allies during the run, incurring a penalty record and forfeiting
    /// pledged non-starter stakes and unextracted gem lots.
    Betrayal {
        /// Betraying seat.
        offender: PlayerId,
        /// Victim seat receiving salvaged stakes (if any).
        salvage_to: Option<PlayerId>,
        /// Human-readable betrayal summary.
        reason: String,
    },
}

/// Terminal settlement command for a locked [`AnteEscrowSession`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PodSettlementOutcome {
    /// Winner claims all pledged non-starter cards and pledged raw gem lots (minus
    /// broker fee units for `NpcEnforced` mode).
    WinnerTakesPot {
        /// Winning seat receiving the escrow pot.
        winner: PlayerId,
    },
    /// Per-seat PvPvE extraction resolution.
    ExtractionRun {
        /// Per-seat outcomes.
        outcomes: Vec<ExtractionOutcome>,
        /// Optional survivor receiving dropped unextracted gem lots and cards.
        salvage_recipient: Option<PlayerId>,
        /// Game turn number when extraction settled.
        turn_number: u32,
    },
    /// Breach of a binding treaty deal, forfeiting the offender's pledged stakes.
    TreatyBreach {
        /// Optional linked [`DealId`] on [`PoliticsBoard`].
        deal_id: Option<DealId>,
        /// Breaching seat.
        offender: PlayerId,
        /// Counterparty receiving forfeitures, or `None` for environmental sink.
        beneficiary: Option<PlayerId>,
        /// Breach description.
        reason: String,
        /// Turn number when the breach occurred.
        turn_number: u32,
    },
    /// Void the session and return every locked card and gem lot intact.
    RefundAll,
}

/// Immutable betrayal or breach penalty entry emitted during settlement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BetrayalPenaltyEntry {
    /// Escrow session where the betrayal occurred.
    pub session_id: u64,
    /// Seat penalized for betrayal or treaty breach.
    pub offender: PlayerId,
    /// Beneficiary receiving forfeited items, or `None` for environmental sink.
    pub beneficiary: Option<PlayerId>,
    /// Linked deal ID, if applicable.
    pub deal_id: Option<DealId>,
    /// Active enforcement mode category.
    pub enforcement_kind: WagerEnforcementKind,
    /// Penalty points assessed against the offender's reputation.
    pub penalty_points: u32,
    /// Non-starter card IDs forfeited.
    pub forfeited_card_ids: Vec<u64>,
    /// Raw gem lot IDs forfeited.
    pub forfeited_gem_lot_ids: Vec<u64>,
    /// Broker fee units collected in `NpcEnforced` mode.
    pub broker_fee_units: u64,
    /// Human-readable reason.
    pub reason: String,
    /// Turn number recorded for the penalty.
    pub turn_number: u32,
}

/// Audit summary produced by [`AnteEscrowSession::settle_atomic`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementSummary {
    /// Session settled.
    pub session_id: u64,
    /// Terminal lifecycle state.
    pub status: EscrowSessionStatus,
    /// Non-starter card transfers as `(card_id, from_seat, to_seat)`.
    pub transferred_cards: Vec<(u64, PlayerId, PlayerId)>,
    /// Non-starter cards routed to the environmental hazard sink.
    pub environmental_forfeited_cards: Vec<u64>,
    /// Raw gem lot transfers as `(lot_id, from_seat, to_seat, transferred_units)`.
    pub transferred_gem_lots: Vec<(u64, PlayerId, PlayerId, u64)>,
    /// Raw gem lots routed to the environmental hazard sink.
    pub environmental_forfeited_gem_lots: Vec<u64>,
    /// Raw gem lots transitioned from unextracted to extracted/secured.
    pub secured_gem_lots: Vec<(u64, PlayerId)>,
    /// Total broker fee units deducted into the broker treasury during this settlement.
    pub broker_fee_units: u64,
    /// Betrayal and breach penalties emitted during this settlement.
    pub betrayal_entries: Vec<BetrayalPenaltyEntry>,
    /// Total conserved non-destroyed cards before settlement.
    pub cards_before: usize,
    /// Total conserved non-destroyed cards after settlement (seats + environmental sink).
    pub cards_after: usize,
    /// Total conserved raw gem units before settlement.
    pub gem_units_before: u64,
    /// Total conserved raw gem units after settlement (seats + sink + broker treasury).
    pub gem_units_after: u64,
}

/// Private side-deal registered inside a 4-player Commander Ante pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenDealTerms {
    /// Linked [`DealId`] on [`PoliticsBoard`].
    pub deal_id: DealId,
    /// Seats privy to this hidden deal's terms.
    pub participants: BTreeSet<PlayerId>,
    /// Enforcement mechanism backing the deal.
    pub enforcement: WagerEnforcementMode,
    /// Human-readable deal summary (hidden from non-participants).
    pub summary: String,
    /// Card IDs referenced by this side deal (hidden from non-participants).
    pub promised_card_ids: Vec<u64>,
    /// Raw gem lot IDs referenced by this side deal (hidden from non-participants).
    pub promised_gem_lot_ids: Vec<u64>,
    /// Once `true`, terms become visible to the entire pod (for example, on breach).
    pub revealed: bool,
}

/// Seat-safe projection of a [`HiddenDealTerms`] entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactedHiddenDealView {
    /// Viewer is a participant or the deal has been revealed.
    Visible {
        /// Linked deal identifier.
        deal_id: DealId,
        /// Participating seats.
        participants: Vec<PlayerId>,
        /// Active enforcement mode.
        enforcement: WagerEnforcementMode,
        /// Full deal summary.
        summary: String,
        /// Referenced card IDs.
        promised_card_ids: Vec<u64>,
        /// Referenced raw gem lot IDs.
        promised_gem_lot_ids: Vec<u64>,
    },
    /// Deal terms remain secret to `viewer`; leaks zero participants or asset IDs.
    Hidden {
        /// Opaque deal identifier.
        deal_id: DealId,
        /// Enforcement category only.
        enforcement_kind: WagerEnforcementKind,
        /// Aggregate count of referenced items only.
        referenced_item_count: usize,
    },
}

/// Optional politics snapshot attached when projecting a redacted pod view.
#[derive(Debug, Clone, Default)]
pub struct PodPoliticsContext<'a> {
    /// Optional CR 724 Monarch state.
    pub monarch: Option<&'a MonarchState>,
    /// Optional CR 725 Initiative state.
    pub initiative: Option<&'a InitiativeState>,
    /// Optional CR 701.15 Goad tracker.
    pub goad: Option<&'a GoadTracker>,
    /// Optional authoritative game state for zone redaction via [`redact_for_seat`].
    pub game_state: Option<&'a GameState>,
}

/// Seat-safe snapshot of an [`AnteEscrowSession`] suitable for network transmission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedEscrowPodView {
    /// Session identifier.
    pub session_id: u64,
    /// Seat receiving this redacted view.
    pub viewer: PlayerId,
    /// Current session lifecycle status.
    pub status: EscrowSessionStatus,
    /// Active enforcement mode.
    pub enforcement: WagerEnforcementMode,
    /// Number of seats in the pod.
    pub seat_count: usize,
    /// Viewer's own owned card IDs.
    pub viewer_cards: Vec<u64>,
    /// Viewer's own raw gem lot IDs.
    pub viewer_gem_lots: Vec<u64>,
    /// Viewer's permanently learned faceting design IDs.
    pub viewer_learned_designs: Vec<FacetingDesignId>,
    /// Per-opponent `(card_count, gem_lot_count)` without revealing private IDs.
    pub opponent_asset_counts: BTreeMap<PlayerId, (usize, usize)>,
    /// Per-opponent pledged `(card_count, gem_lot_count)` without revealing IDs.
    pub opponent_pledge_counts: BTreeMap<PlayerId, (usize, usize)>,
    /// Viewer's own pledged card IDs.
    pub viewer_pledged_cards: Vec<u64>,
    /// Viewer's own pledged gem lot IDs.
    pub viewer_pledged_gem_lots: Vec<u64>,
    /// Hidden deals projected safely for `viewer`.
    pub hidden_deals: Vec<RedactedHiddenDealView>,
    /// Public cumulative betrayal penalty points per seat.
    pub betrayal_scores: BTreeMap<PlayerId, u32>,
    /// Optional CR 724 Monarch holder.
    pub monarch_holder: Option<PlayerId>,
    /// Optional CR 725 Initiative holder.
    pub initiative_holder: Option<PlayerId>,
    /// Count of active goad entries from [`GoadTracker`], when supplied.
    pub active_goad_count: usize,
    /// Optional zone-redacted game state from [`redact_for_seat`].
    pub game_view: Option<RedactedGameView>,
}

/// 4-player Commander Ante extraction escrow session combining starter-deck
/// protection, monotonic learned designs, binding political wagers, betrayal
/// penalty accounting, and per-seat hidden-deal redaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteEscrowSession {
    /// Unique session identifier.
    pub session_id: u64,
    /// Enforcement mechanism for this escrow pod.
    pub enforcement: WagerEnforcementMode,
    /// Current session lifecycle status.
    pub status: EscrowSessionStatus,
    /// Participating pod seats and their current inventories.
    pub seats: BTreeMap<PlayerId, SeatInventory>,
    /// Sticky starter-deck protection ledger.
    pub protection: StarterDeckProtection,
    /// Strictly monotonic learned faceting design vault.
    pub learned_designs: LearnedDesignVault,
    /// Seats that have explicitly opted in to the current pledge snapshot.
    pub opted_in_seats: BTreeSet<PlayerId>,
    /// Per-seat pledged non-starter card instance IDs.
    pub pledged_cards: BTreeMap<PlayerId, BTreeSet<u64>>,
    /// Per-seat pledged raw gem lot IDs.
    pub pledged_gem_lots: BTreeMap<PlayerId, BTreeSet<u64>>,
    /// Private side deals registered inside this pod.
    pub hidden_deals: BTreeMap<DealId, HiddenDealTerms>,
    /// Non-starter cards forfeited to an environmental hazard sink.
    pub environmental_card_sink: BTreeMap<u64, CardAsset>,
    /// Raw gem lots forfeited to an environmental hazard sink.
    pub environmental_gem_sink: BTreeMap<u64, RawGemLot>,
    /// Conserved raw gem units collected as `NpcEnforced` broker fees.
    pub broker_treasury_units: u64,
    /// Immutable betrayal and breach penalty audit entries.
    pub betrayal_ledger: Vec<BetrayalPenaltyEntry>,
    /// Cumulative betrayal penalty points per seat.
    pub betrayal_scores: BTreeMap<PlayerId, u32>,
    /// Recorded terminal settlement summary (if settled or refunded).
    pub settlement: Option<SettlementSummary>,
}

impl AnteEscrowSession {
    /// Creates a new open escrow session with the requested enforcement mode.
    #[must_use]
    pub const fn new(session_id: u64, enforcement: WagerEnforcementMode) -> Self {
        Self {
            session_id,
            enforcement,
            status: EscrowSessionStatus::Open,
            seats: BTreeMap::new(),
            protection: StarterDeckProtection::new(),
            learned_designs: LearnedDesignVault::new(),
            opted_in_seats: BTreeSet::new(),
            pledged_cards: BTreeMap::new(),
            pledged_gem_lots: BTreeMap::new(),
            hidden_deals: BTreeMap::new(),
            environmental_card_sink: BTreeMap::new(),
            environmental_gem_sink: BTreeMap::new(),
            broker_treasury_units: 0,
            betrayal_ledger: Vec::new(),
            betrayal_scores: BTreeMap::new(),
            settlement: None,
        }
    }

    /// Registers a player seat (up to [`MAX_POD_SEATS`]) with its inventory.
    pub fn add_seat(&mut self, inventory: SeatInventory) -> Result<(), AnteExtractionError> {
        self.ensure_status(EscrowSessionStatus::Open)?;
        if !self.seats.contains_key(&inventory.seat) && self.seats.len() >= MAX_POD_SEATS {
            return Err(AnteExtractionError::PodFull { max: MAX_POD_SEATS });
        }

        // Enforce global card and gem lot uniqueness across seats.
        for (&existing_seat, existing_inv) in &self.seats {
            if existing_seat == inventory.seat {
                continue;
            }
            for &card_id in inventory.cards.keys() {
                if existing_inv.cards.contains_key(&card_id) {
                    return Err(AnteExtractionError::DuplicateCardInstance { card_id });
                }
            }
            for &lot_id in inventory.gem_lots.keys() {
                if existing_inv.gem_lots.contains_key(&lot_id) {
                    return Err(AnteExtractionError::DuplicateGemLot { lot_id });
                }
            }
        }

        // Any card already carrying `starter_protected` is immediately locked in the ledger.
        for card in inventory.cards.values() {
            if card.starter_protected {
                self.protection.protect_card(card.instance_id);
                if let Some(deck_id) = &card.deck_id {
                    self.protection.protect_deck(deck_id.clone());
                }
            }
        }

        let seat = inventory.seat;
        let replaced_existing = self.seats.insert(seat, inventory).is_some();
        if replaced_existing {
            // Prevent inventory bait-and-switch after other seats opted in.
            self.opted_in_seats.clear();
        }
        Ok(())
    }

    /// Registers a starter deck for `seat`, permanently protecting its deck and card IDs.
    pub fn register_starter_deck(
        &mut self,
        seat: PlayerId,
        deck_id: impl Into<String>,
        card_ids: impl IntoIterator<Item = u64>,
    ) -> Result<(), AnteExtractionError> {
        if !self.seats.contains_key(&seat) {
            return Err(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat,
            });
        }
        let ids: Vec<u64> = card_ids.into_iter().collect();
        self.protection.register_starter_deck(seat, deck_id, ids)
    }

    /// Permanently learns a faceting design for `seat` in the monotonic vault.
    pub fn learn_design(&mut self, seat: PlayerId, record: FacetingDesignRecord) -> bool {
        self.learned_designs.learn(seat, record)
    }

    /// Sets a seat's pledged non-starter cards and raw gem lots while enforcing
    /// starter-deck protection and anti-bait-and-switch consent reset.
    pub fn pledge_stake(
        &mut self,
        seat: PlayerId,
        card_ids: impl IntoIterator<Item = u64>,
        gem_lot_ids: impl IntoIterator<Item = u64>,
        opted_in: bool,
    ) -> Result<(), AnteExtractionError> {
        self.ensure_status(EscrowSessionStatus::Open)?;
        let inv = self
            .seats
            .get(&seat)
            .ok_or(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat,
            })?;

        let new_cards: BTreeSet<u64> = card_ids.into_iter().collect();
        let new_lots: BTreeSet<u64> = gem_lot_ids.into_iter().collect();

        for &card_id in &new_cards {
            let card = inv
                .cards
                .get(&card_id)
                .ok_or(AnteExtractionError::CardNotOwned { card_id, seat })?;
            self.protection
                .validate_transfer(card, AssetTransferKind::AnteWager)?;
        }
        for &lot_id in &new_lots {
            if !inv.gem_lots.contains_key(&lot_id) {
                return Err(AnteExtractionError::GemLotNotOwned { lot_id, seat });
            }
        }

        // Prevent duplicate pledges across different seats.
        for (&other_seat, other_cards) in &self.pledged_cards {
            if other_seat == seat {
                continue;
            }
            for &card_id in &new_cards {
                if other_cards.contains(&card_id) {
                    return Err(AnteExtractionError::DuplicateCardInstance { card_id });
                }
            }
        }
        for (&other_seat, other_lots) in &self.pledged_gem_lots {
            if other_seat == seat {
                continue;
            }
            for &lot_id in &new_lots {
                if other_lots.contains(&lot_id) {
                    return Err(AnteExtractionError::DuplicateGemLot { lot_id });
                }
            }
        }

        let _ = self.pledged_cards.insert(seat, new_cards);
        let _ = self.pledged_gem_lots.insert(seat, new_lots);

        // Changing any seat's stake invalidates other seats' opt-in consent.
        self.opted_in_seats.clear();
        if opted_in {
            let _ = self.opted_in_seats.insert(seat);
        }
        Ok(())
    }

    /// Updates a seat's explicit opt-in consent flag while the session is open.
    pub fn set_seat_consent(
        &mut self,
        seat: PlayerId,
        opted_in: bool,
    ) -> Result<(), AnteExtractionError> {
        self.ensure_status(EscrowSessionStatus::Open)?;
        if !self.seats.contains_key(&seat) {
            return Err(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat,
            });
        }
        if opted_in {
            let _ = self.opted_in_seats.insert(seat);
        } else {
            let _ = self.opted_in_seats.remove(&seat);
        }
        Ok(())
    }

    /// Registers a private political deal linked to [`PoliticsBoard`] whose terms
    /// are visible only to its participants until revealed.
    #[allow(clippy::too_many_arguments)]
    pub fn propose_hidden_deal(
        &mut self,
        board: &mut PoliticsBoard,
        proposer: PlayerId,
        counterparty: PlayerId,
        terms: DealTerms,
        summary: impl Into<String>,
        promised_card_ids: Vec<u64>,
        promised_gem_lot_ids: Vec<u64>,
        turn_number: u32,
    ) -> Result<DealId, AnteExtractionError> {
        if !self.seats.contains_key(&proposer) {
            return Err(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat: proposer,
            });
        }
        if !self.seats.contains_key(&counterparty) {
            return Err(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat: counterparty,
            });
        }
        for &card_id in &promised_card_ids {
            if let Some(card) = self.seats.values().find_map(|inv| inv.cards.get(&card_id)) {
                self.protection
                    .validate_transfer(card, AssetTransferKind::AnteWager)?;
            } else {
                self.protection
                    .validate_card_id_transfer(card_id, AssetTransferKind::AnteWager)?;
            }
        }

        let deal_id = board.propose_deal(proposer, counterparty, terms, turn_number)?;
        let mut participants = BTreeSet::new();
        let _ = participants.insert(proposer);
        let _ = participants.insert(counterparty);
        let _ = self.hidden_deals.insert(
            deal_id,
            HiddenDealTerms {
                deal_id,
                participants,
                enforcement: self.enforcement.clone(),
                summary: summary.into(),
                promised_card_ids,
                promised_gem_lot_ids,
                revealed: false,
            },
        );
        Ok(deal_id)
    }

    /// Builds a [`BindingTreatyWager`] bridging this session's current pledges for
    /// `deal_id`'s two parties into [`crate::wagers`].
    pub fn build_binding_treaty_wager(
        &self,
        board: &PoliticsBoard,
        wager_id: u64,
        deal_id: DealId,
        escrow_id: u64,
    ) -> Result<BindingTreatyWager, AnteExtractionError> {
        let deal = board
            .get(deal_id)
            .ok_or(TreatyWagerError::DealNotFound { deal_id })?;
        let mut stakes = Vec::new();
        let party_list = match self.enforcement {
            WagerEnforcementMode::EnvironmentalEnforced { .. } => vec![deal.proposer],
            WagerEnforcementMode::PlayerNegotiated | WagerEnforcementMode::NpcEnforced { .. } => {
                vec![deal.proposer, deal.counterparty]
            }
        };
        for seat in party_list {
            let cards = self
                .pledged_cards
                .get(&seat)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default();
            let lots = self
                .pledged_gem_lots
                .get(&seat)
                .map(|s| s.iter().copied().collect())
                .unwrap_or_default();
            let opted_in = self.opted_in_seats.contains(&seat);
            stakes.push(EscrowStakeRef::new(escrow_id, seat, cards, lots, opted_in));
        }
        Ok(BindingTreatyWager::new(
            wager_id,
            deal_id,
            self.enforcement.clone(),
            stakes,
        ))
    }

    /// Computes valid attack targets for `creature` combining CR 701.15 [`GoadTracker`]
    /// rules with active [`DealTerms::NoAttackUntilTurn`] truces on `board`.
    ///
    /// Returns goad-legal targets excluding active truce partners whenever at least
    /// one non-truce goad-legal target exists; otherwise falls back to goad-legal
    /// targets so combat remains strictly legal.
    #[must_use]
    pub fn valid_targets_respecting_goad_and_truces(
        &self,
        goad: &GoadTracker,
        board: &PoliticsBoard,
        creature: ObjectId,
        controller: PlayerId,
        active_opponents: &[PlayerId],
        current_turn: u32,
    ) -> Vec<PlayerId> {
        let goad_legal = goad.valid_attack_targets(creature, controller, active_opponents);
        let truce_partners: BTreeSet<PlayerId> = board
            .active_deals()
            .into_iter()
            .filter_map(|deal| match deal.terms {
                DealTerms::NoAttackUntilTurn { until_turn } if current_turn <= until_turn => {
                    if deal.proposer == controller {
                        Some(deal.counterparty)
                    } else if deal.counterparty == controller {
                        Some(deal.proposer)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .collect();

        let peaceful: Vec<PlayerId> = goad_legal
            .iter()
            .copied()
            .filter(|opp| !truce_partners.contains(opp))
            .collect();

        if peaceful.is_empty() {
            goad_legal
        } else {
            peaceful
        }
    }

    /// Validates unanimous consent, seat count, starter-deck protection, and unique
    /// non-empty stakes, then atomically locks the escrow session.
    pub fn lock(&mut self) -> Result<(), AnteExtractionError> {
        self.ensure_status(EscrowSessionStatus::Open)?;
        let required = self.enforcement.required_seat_count();
        if self.seats.len() < required {
            return Err(AnteExtractionError::InsufficientSeats {
                required,
                actual: self.seats.len(),
            });
        }
        if self.seats.len() > MAX_POD_SEATS {
            return Err(AnteExtractionError::PodFull { max: MAX_POD_SEATS });
        }

        for &seat in self.seats.keys() {
            if !self.opted_in_seats.contains(&seat) {
                return Err(AnteExtractionError::NonUnanimousConsent { seat });
            }
        }

        let mut seen_cards = BTreeSet::new();
        let mut seen_lots = BTreeSet::new();
        let mut total_items = 0usize;

        for (&seat, inv) in &self.seats {
            if let Some(cards) = self.pledged_cards.get(&seat) {
                for &card_id in cards {
                    let card = inv
                        .cards
                        .get(&card_id)
                        .ok_or(AnteExtractionError::CardNotOwned { card_id, seat })?;
                    self.protection
                        .validate_transfer(card, AssetTransferKind::AnteWager)?;
                    if !seen_cards.insert(card_id) {
                        return Err(AnteExtractionError::DuplicateCardInstance { card_id });
                    }
                    total_items = total_items.saturating_add(1);
                }
            }
            if let Some(lots) = self.pledged_gem_lots.get(&seat) {
                for &lot_id in lots {
                    if !inv.gem_lots.contains_key(&lot_id) {
                        return Err(AnteExtractionError::GemLotNotOwned { lot_id, seat });
                    }
                    if !seen_lots.insert(lot_id) {
                        return Err(AnteExtractionError::DuplicateGemLot { lot_id });
                    }
                    total_items = total_items.saturating_add(1);
                }
            }
        }

        if total_items == 0 {
            return Err(AnteExtractionError::EmptyPledge {
                session_id: self.session_id,
            });
        }

        self.status = EscrowSessionStatus::Locked;
        Ok(())
    }

    /// Returns total conserved non-destroyed cards across all seats and the
    /// environmental card sink.
    #[must_use]
    pub fn total_card_count(&self) -> usize {
        self.seats
            .values()
            .map(SeatInventory::card_count)
            .sum::<usize>()
            .saturating_add(self.environmental_card_sink.len())
    }

    /// Returns total conserved raw gem units across all seats, the environmental gem
    /// sink, and the broker fee treasury.
    #[must_use]
    pub fn total_gem_units(&self) -> u64 {
        let seat_units = self
            .seats
            .values()
            .fold(0u64, |acc, inv| acc.saturating_add(inv.total_gem_units()));
        let sink_units = self
            .environmental_gem_sink
            .values()
            .fold(0u64, |acc, lot| acc.saturating_add(lot.units));
        seat_units
            .saturating_add(sink_units)
            .saturating_add(self.broker_treasury_units)
    }

    /// Returns cumulative betrayal penalty points attributed to `seat`.
    #[must_use]
    pub fn betrayal_score(&self, seat: PlayerId) -> u32 {
        self.betrayal_scores.get(&seat).copied().unwrap_or(0)
    }

    /// Settles a locked escrow session atomically (single-shot).
    ///
    /// Guarantees:
    /// - Starter-protected cards never leave their owner.
    /// - Learned design counts for every seat never decrease.
    /// - Total non-destroyed cards and raw gem units are strictly conserved.
    pub fn settle_atomic(
        &mut self,
        board: &mut PoliticsBoard,
        outcome: PodSettlementOutcome,
    ) -> Result<SettlementSummary, AnteExtractionError> {
        match self.status {
            EscrowSessionStatus::Locked => {}
            EscrowSessionStatus::Settled | EscrowSessionStatus::Refunded => {
                return Err(AnteExtractionError::AlreadySettled {
                    session_id: self.session_id,
                    status: self.status,
                });
            }
            EscrowSessionStatus::Open => {
                return Err(AnteExtractionError::InvalidStatus {
                    session_id: self.session_id,
                    expected: EscrowSessionStatus::Locked,
                    actual: self.status,
                });
            }
        }

        // Pre-validate all referenced seats and deals before mutating state so
        // any error leaves the session cleanly in `Locked`.
        self.validate_outcome(board, &outcome)?;

        let cards_before = self.total_card_count();
        let gem_units_before = self.total_gem_units();
        let fee_bps = self.enforcement.broker_fee_bps();

        let mut summary = SettlementSummary {
            session_id: self.session_id,
            status: EscrowSessionStatus::Settled,
            transferred_cards: Vec::new(),
            environmental_forfeited_cards: Vec::new(),
            transferred_gem_lots: Vec::new(),
            environmental_forfeited_gem_lots: Vec::new(),
            secured_gem_lots: Vec::new(),
            broker_fee_units: 0,
            betrayal_entries: Vec::new(),
            cards_before,
            cards_after: 0,
            gem_units_before,
            gem_units_after: 0,
        };

        match outcome {
            PodSettlementOutcome::RefundAll => {
                summary.status = EscrowSessionStatus::Refunded;
                self.status = EscrowSessionStatus::Refunded;
            }
            PodSettlementOutcome::WinnerTakesPot { winner } => {
                let losers: Vec<PlayerId> = self
                    .seats
                    .keys()
                    .copied()
                    .filter(|&seat| seat != winner)
                    .collect();
                for loser in losers {
                    let cards: Vec<u64> = self
                        .pledged_cards
                        .get(&loser)
                        .map(|s| s.iter().copied().collect())
                        .unwrap_or_default();
                    let lots: Vec<u64> = self
                        .pledged_gem_lots
                        .get(&loser)
                        .map(|s| s.iter().copied().collect())
                        .unwrap_or_default();
                    self.transfer_cards(
                        loser,
                        Some(winner),
                        &cards,
                        AssetTransferKind::AnteWager,
                        &mut summary,
                    )?;
                    self.transfer_gem_lots(loser, Some(winner), &lots, fee_bps, &mut summary);
                }
                self.status = EscrowSessionStatus::Settled;
            }
            PodSettlementOutcome::ExtractionRun {
                outcomes,
                salvage_recipient,
                turn_number,
            } => {
                for entry in outcomes {
                    match entry {
                        ExtractionOutcome::Extracted { seat } => {
                            if let Some(inv) = self.seats.get_mut(&seat) {
                                for lot in inv.gem_lots.values_mut() {
                                    if !lot.extracted {
                                        lot.extracted = true;
                                        summary.secured_gem_lots.push((lot.lot_id, seat));
                                    }
                                }
                            }
                        }
                        ExtractionOutcome::FailedExtraction { seat, reason: _ } => {
                            let target = salvage_recipient.filter(|&r| r != seat);
                            let pledged_cards: Vec<u64> = self
                                .pledged_cards
                                .get(&seat)
                                .map(|s| s.iter().copied().collect())
                                .unwrap_or_default();
                            let unextracted_lots: Vec<u64> = self
                                .seats
                                .get(&seat)
                                .map(SeatInventory::unextracted_gem_lot_ids)
                                .unwrap_or_default();
                            self.transfer_cards(
                                seat,
                                target,
                                &pledged_cards,
                                AssetTransferKind::ExtractionLoss,
                                &mut summary,
                            )?;
                            self.transfer_gem_lots(
                                seat,
                                target,
                                &unextracted_lots,
                                fee_bps,
                                &mut summary,
                            );
                            // Learned designs are never touched on failed extraction.
                            let _ = self.learned_designs.retain_on_defeat(seat);
                        }
                        ExtractionOutcome::Betrayal {
                            offender,
                            salvage_to,
                            reason,
                        } => {
                            let target =
                                salvage_to.or(salvage_recipient).filter(|&r| r != offender);
                            let pledged_cards: Vec<u64> = self
                                .pledged_cards
                                .get(&offender)
                                .map(|s| s.iter().copied().collect())
                                .unwrap_or_default();
                            let mut risk_lots: BTreeSet<u64> = self
                                .pledged_gem_lots
                                .get(&offender)
                                .cloned()
                                .unwrap_or_default();
                            if let Some(inv) = self.seats.get(&offender) {
                                risk_lots.extend(inv.unextracted_gem_lot_ids());
                            }
                            let risk_lot_vec: Vec<u64> = risk_lots.into_iter().collect();
                            let fee_before = summary.broker_fee_units;
                            self.transfer_cards(
                                offender,
                                target,
                                &pledged_cards,
                                AssetTransferKind::BetrayalForfeit,
                                &mut summary,
                            )?;
                            self.transfer_gem_lots(
                                offender,
                                target,
                                &risk_lot_vec,
                                fee_bps,
                                &mut summary,
                            );
                            let penalty = BetrayalPenaltyEntry {
                                session_id: self.session_id,
                                offender,
                                beneficiary: target,
                                deal_id: None,
                                enforcement_kind: self.enforcement.kind(),
                                penalty_points: 1,
                                forfeited_card_ids: pledged_cards,
                                forfeited_gem_lot_ids: risk_lot_vec,
                                broker_fee_units: summary
                                    .broker_fee_units
                                    .saturating_sub(fee_before),
                                reason,
                                turn_number,
                            };
                            self.record_betrayal(penalty, &mut summary);
                        }
                    }
                }
                self.status = EscrowSessionStatus::Settled;
            }
            PodSettlementOutcome::TreatyBreach {
                deal_id,
                offender,
                beneficiary,
                reason,
                turn_number,
            } => {
                if let Some(id) = deal_id {
                    board.report_breach(id, offender, Some(reason.clone()))?;
                    if let Some(hidden) = self.hidden_deals.get_mut(&id) {
                        hidden.revealed = true;
                    }
                }
                let effective_beneficiary = match self.enforcement {
                    WagerEnforcementMode::EnvironmentalEnforced { .. } => None,
                    WagerEnforcementMode::PlayerNegotiated
                    | WagerEnforcementMode::NpcEnforced { .. } => {
                        beneficiary.filter(|&b| b != offender)
                    }
                };
                let action = if effective_beneficiary.is_none() {
                    AssetTransferKind::EnvironmentalToll
                } else {
                    AssetTransferKind::BetrayalForfeit
                };
                let pledged_cards: Vec<u64> = self
                    .pledged_cards
                    .get(&offender)
                    .map(|s| s.iter().copied().collect())
                    .unwrap_or_default();
                let pledged_lots: Vec<u64> = self
                    .pledged_gem_lots
                    .get(&offender)
                    .map(|s| s.iter().copied().collect())
                    .unwrap_or_default();
                let fee_before = summary.broker_fee_units;
                self.transfer_cards(
                    offender,
                    effective_beneficiary,
                    &pledged_cards,
                    action,
                    &mut summary,
                )?;
                self.transfer_gem_lots(
                    offender,
                    effective_beneficiary,
                    &pledged_lots,
                    fee_bps,
                    &mut summary,
                );
                let penalty = BetrayalPenaltyEntry {
                    session_id: self.session_id,
                    offender,
                    beneficiary: effective_beneficiary,
                    deal_id,
                    enforcement_kind: self.enforcement.kind(),
                    penalty_points: 1,
                    forfeited_card_ids: pledged_cards,
                    forfeited_gem_lot_ids: pledged_lots,
                    broker_fee_units: summary.broker_fee_units.saturating_sub(fee_before),
                    reason,
                    turn_number,
                };
                self.record_betrayal(penalty, &mut summary);
                self.status = EscrowSessionStatus::Settled;
            }
        }

        summary.cards_after = self.total_card_count();
        summary.gem_units_after = self.total_gem_units();
        debug_assert_eq!(summary.cards_before, summary.cards_after);
        debug_assert_eq!(summary.gem_units_before, summary.gem_units_after);

        self.settlement = Some(summary.clone());
        Ok(summary)
    }

    /// Projects this escrow session into a seat-safe [`RedactedEscrowPodView`].
    ///
    /// - Opponent unpledged and pledged asset IDs are reduced to counts only.
    /// - Hidden deals where `viewer` is not a participant (and `revealed == false`)
    ///   expose only `deal_id`, `enforcement_kind`, and `referenced_item_count`.
    #[must_use]
    pub fn redact_for_seat(
        &self,
        viewer: PlayerId,
        context: PodPoliticsContext<'_>,
    ) -> RedactedEscrowPodView {
        let viewer_inv = self.seats.get(&viewer);
        let viewer_cards = viewer_inv
            .map(|inv| inv.cards.keys().copied().collect())
            .unwrap_or_default();
        let viewer_gem_lots = viewer_inv
            .map(|inv| inv.gem_lots.keys().copied().collect())
            .unwrap_or_default();
        let viewer_learned_designs = self
            .learned_designs
            .design_ids_for(viewer)
            .into_iter()
            .collect();
        let viewer_pledged_cards = self
            .pledged_cards
            .get(&viewer)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();
        let viewer_pledged_gem_lots = self
            .pledged_gem_lots
            .get(&viewer)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();

        let mut opponent_asset_counts = BTreeMap::new();
        let mut opponent_pledge_counts = BTreeMap::new();
        for (&seat, inv) in &self.seats {
            if seat == viewer {
                continue;
            }
            let _ = opponent_asset_counts.insert(seat, (inv.cards.len(), inv.gem_lots.len()));
            let p_cards = self.pledged_cards.get(&seat).map_or(0, BTreeSet::len);
            let p_lots = self.pledged_gem_lots.get(&seat).map_or(0, BTreeSet::len);
            let _ = opponent_pledge_counts.insert(seat, (p_cards, p_lots));
        }

        let hidden_deals = self
            .hidden_deals
            .values()
            .map(|deal| {
                if deal.revealed || deal.participants.contains(&viewer) {
                    RedactedHiddenDealView::Visible {
                        deal_id: deal.deal_id,
                        participants: deal.participants.iter().copied().collect(),
                        enforcement: deal.enforcement.clone(),
                        summary: deal.summary.clone(),
                        promised_card_ids: deal.promised_card_ids.clone(),
                        promised_gem_lot_ids: deal.promised_gem_lot_ids.clone(),
                    }
                } else {
                    RedactedHiddenDealView::Hidden {
                        deal_id: deal.deal_id,
                        enforcement_kind: deal.enforcement.kind(),
                        referenced_item_count: deal
                            .promised_card_ids
                            .len()
                            .saturating_add(deal.promised_gem_lot_ids.len()),
                    }
                }
            })
            .collect();

        RedactedEscrowPodView {
            session_id: self.session_id,
            viewer,
            status: self.status,
            enforcement: self.enforcement.clone(),
            seat_count: self.seats.len(),
            viewer_cards,
            viewer_gem_lots,
            viewer_learned_designs,
            opponent_asset_counts,
            opponent_pledge_counts,
            viewer_pledged_cards,
            viewer_pledged_gem_lots,
            hidden_deals,
            betrayal_scores: self.betrayal_scores.clone(),
            monarch_holder: context.monarch.and_then(|m| m.holder),
            initiative_holder: context.initiative.and_then(|i| i.holder),
            active_goad_count: context.goad.map_or(0, |g| g.entries().len()),
            game_view: context.game_state.map(|gs| redact_for_seat(gs, viewer)),
        }
    }

    fn ensure_status(&self, expected: EscrowSessionStatus) -> Result<(), AnteExtractionError> {
        if self.status != expected {
            return Err(AnteExtractionError::InvalidStatus {
                session_id: self.session_id,
                expected,
                actual: self.status,
            });
        }
        Ok(())
    }

    fn ensure_known_seat(&self, seat: PlayerId) -> Result<(), AnteExtractionError> {
        if !self.seats.contains_key(&seat) {
            return Err(AnteExtractionError::UnknownSeat {
                session_id: self.session_id,
                seat,
            });
        }
        Ok(())
    }

    fn validate_outcome(
        &self,
        board: &PoliticsBoard,
        outcome: &PodSettlementOutcome,
    ) -> Result<(), AnteExtractionError> {
        match outcome {
            PodSettlementOutcome::RefundAll => Ok(()),
            PodSettlementOutcome::WinnerTakesPot { winner } => self.ensure_known_seat(*winner),
            PodSettlementOutcome::ExtractionRun {
                outcomes,
                salvage_recipient,
                ..
            } => {
                if let Some(recipient) = salvage_recipient {
                    self.ensure_known_seat(*recipient)?;
                }
                let mut seen_outcome_seats = BTreeSet::new();
                for entry in outcomes {
                    let primary_seat = match entry {
                        ExtractionOutcome::Extracted { seat }
                        | ExtractionOutcome::FailedExtraction { seat, .. } => {
                            self.ensure_known_seat(*seat)?;
                            *seat
                        }
                        ExtractionOutcome::Betrayal {
                            offender,
                            salvage_to,
                            ..
                        } => {
                            self.ensure_known_seat(*offender)?;
                            if let Some(target) = salvage_to {
                                self.ensure_known_seat(*target)?;
                            }
                            *offender
                        }
                    };
                    if !seen_outcome_seats.insert(primary_seat) {
                        return Err(AnteExtractionError::InvalidParticipant {
                            player: primary_seat,
                            reason: "duplicate extraction outcome for seat".to_owned(),
                        });
                    }
                }
                Ok(())
            }
            PodSettlementOutcome::TreatyBreach {
                deal_id,
                offender,
                beneficiary,
                ..
            } => {
                self.ensure_known_seat(*offender)?;
                if let Some(b) = beneficiary {
                    self.ensure_known_seat(*b)?;
                }
                if let Some(id) = deal_id {
                    let deal = board.get(*id).ok_or(DealError::NotFound { id: *id })?;
                    if deal.status != DealStatus::Active {
                        return Err(AnteExtractionError::Deal(DealError::InvalidTransition {
                            id: *id,
                            status: deal.status,
                            action: "break",
                        }));
                    }
                    if *offender != deal.proposer && *offender != deal.counterparty {
                        return Err(AnteExtractionError::InvalidParticipant {
                            player: *offender,
                            reason: format!("not a party to {id}"),
                        });
                    }
                }
                Ok(())
            }
        }
    }

    fn transfer_cards(
        &mut self,
        from: PlayerId,
        to: Option<PlayerId>,
        card_ids: &[u64],
        action: AssetTransferKind,
        summary: &mut SettlementSummary,
    ) -> Result<(), AnteExtractionError> {
        for &card_id in card_ids {
            let Some(card) = self
                .seats
                .get(&from)
                .and_then(|inv| inv.cards.get(&card_id))
            else {
                continue;
            };
            self.protection.validate_transfer(card, action)?;

            if let Some(removed) = self
                .seats
                .get_mut(&from)
                .and_then(|inv| inv.cards.remove(&card_id))
            {
                if let Some(dest) = to {
                    if let Some(dest_inv) = self.seats.get_mut(&dest) {
                        let _ = dest_inv.cards.insert(card_id, removed);
                        summary.transferred_cards.push((card_id, from, dest));
                    }
                } else {
                    let _ = self.environmental_card_sink.insert(card_id, removed);
                    summary.environmental_forfeited_cards.push(card_id);
                }
            }
        }
        Ok(())
    }

    fn transfer_gem_lots(
        &mut self,
        from: PlayerId,
        to: Option<PlayerId>,
        lot_ids: &[u64],
        fee_bps: u16,
        summary: &mut SettlementSummary,
    ) {
        let clamped_fee_bps = clamp_bps(fee_bps);
        for &lot_id in lot_ids {
            let Some(mut lot) = self
                .seats
                .get_mut(&from)
                .and_then(|inv| inv.gem_lots.remove(&lot_id))
            else {
                continue;
            };

            let fee_units = compute_broker_fee_units(lot.units, clamped_fee_bps);
            let net_units = lot.units.saturating_sub(fee_units);

            if fee_units > 0 {
                self.broker_treasury_units = self.broker_treasury_units.saturating_add(fee_units);
                summary.broker_fee_units = summary.broker_fee_units.saturating_add(fee_units);
            }

            if net_units == 0 {
                // Entire lot consumed into broker treasury; units remain conserved.
                continue;
            }
            lot.units = net_units;

            if let Some(dest) = to {
                if let Some(dest_inv) = self.seats.get_mut(&dest) {
                    let _ = dest_inv.gem_lots.insert(lot_id, lot);
                    summary
                        .transferred_gem_lots
                        .push((lot_id, from, dest, net_units));
                }
            } else {
                let _ = self.environmental_gem_sink.insert(lot_id, lot);
                summary.environmental_forfeited_gem_lots.push(lot_id);
            }
        }
    }

    fn record_betrayal(&mut self, penalty: BetrayalPenaltyEntry, summary: &mut SettlementSummary) {
        let score = self.betrayal_scores.entry(penalty.offender).or_insert(0);
        *score = score.saturating_add(penalty.penalty_points);
        summary.betrayal_entries.push(penalty.clone());
        self.betrayal_ledger.push(penalty);
    }
}

/// Computes integer basis-point broker fee units with widened arithmetic so
/// `fee_units + (units - fee_units) == units` holds for every `u64` input.
#[must_use]
pub const fn compute_broker_fee_units(units: u64, fee_bps: u16) -> u64 {
    let clamped = clamp_bps(fee_bps) as u128;
    let fee = (units as u128).saturating_mul(clamped) / (BPS_SCALE as u128);
    fee as u64
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification models and Kani proofs
// ---------------------------------------------------------------------------

/// Pure bitmask model of starter-protected card ownership across wager and
/// settlement transitions for a single owner and counterparty.
///
/// Returns `(owner_cards_after, counterparty_or_sink_cards_after)`.
#[must_use]
pub const fn model_starter_protected_settlement(
    owner_initial_mask: u8,
    protected_selector_mask: u8,
    requested_wager_mask: u8,
    forfeit_all_wagered: bool,
) -> (u8, u8) {
    let protected = owner_initial_mask & protected_selector_mask;
    // Starter protection always strips protected bits from any wager request.
    let legal_wager = requested_wager_mask & owner_initial_mask & !protected;
    if forfeit_all_wagered {
        let owner_after = owner_initial_mask & !legal_wager;
        (owner_after, legal_wager)
    } else {
        (owner_initial_mask, 0)
    }
}

/// Pure bitmask model of the strictly monotonic learned design vault across
/// acquisition and defeat/failed-extraction events.
#[must_use]
pub const fn model_learned_design_transition(
    initial_mask: u16,
    newly_acquired_mask: u16,
    _defeat_or_extraction_tag: u8,
) -> u16 {
    initial_mask | newly_acquired_mask
}

/// Pure integer model of conserved non-destroyed cards and raw gem units across
/// a 4-player Commander escrow settlement with optional broker fee splitting.
///
/// Returns `(cards_after_total, gem_units_after_total)`.
#[must_use]
pub const fn model_pod_escrow_conservation(
    cards: [u8; MAX_POD_SEATS],
    gems: [u16; MAX_POD_SEATS],
    pledge_cards: [u8; MAX_POD_SEATS],
    pledge_gems: [u16; MAX_POD_SEATS],
    fee_bps: u16,
    outcome_tag: u8,
) -> (u32, u64) {
    let mut seat_cards: [u32; MAX_POD_SEATS] = [
        cards[0] as u32,
        cards[1] as u32,
        cards[2] as u32,
        cards[3] as u32,
    ];
    let mut seat_gems: [u64; MAX_POD_SEATS] = [
        gems[0] as u64,
        gems[1] as u64,
        gems[2] as u64,
        gems[3] as u64,
    ];
    let mut env_cards: u32 = 0;
    let mut env_gems: u64 = 0;
    let mut broker_gems: u64 = 0;

    let mode = outcome_tag % 4;
    // mode 0: RefundAll, mode 1: WinnerTakesPot (seat 0),
    // mode 2: Environmental toll sink, mode 3: Treaty breach (seat 1 -> seat 2)
    if mode == 1 {
        let mut i = 1;
        while i < MAX_POD_SEATS {
            let move_c = if (pledge_cards[i] as u32) < seat_cards[i] {
                pledge_cards[i] as u32
            } else {
                seat_cards[i]
            };
            seat_cards[i] -= move_c;
            seat_cards[0] += move_c;

            let move_g = if (pledge_gems[i] as u64) < seat_gems[i] {
                pledge_gems[i] as u64
            } else {
                seat_gems[i]
            };
            let fee = compute_broker_fee_units(move_g, fee_bps);
            seat_gems[i] -= move_g;
            broker_gems += fee;
            seat_gems[0] += move_g - fee;
            i += 1;
        }
    } else if mode == 2 {
        let mut i = 0;
        while i < MAX_POD_SEATS {
            let move_c = if (pledge_cards[i] as u32) < seat_cards[i] {
                pledge_cards[i] as u32
            } else {
                seat_cards[i]
            };
            seat_cards[i] -= move_c;
            env_cards += move_c;

            let move_g = if (pledge_gems[i] as u64) < seat_gems[i] {
                pledge_gems[i] as u64
            } else {
                seat_gems[i]
            };
            let fee = compute_broker_fee_units(move_g, fee_bps);
            seat_gems[i] -= move_g;
            broker_gems += fee;
            env_gems += move_g - fee;
            i += 1;
        }
    } else if mode == 3 {
        let move_c = if (pledge_cards[1] as u32) < seat_cards[1] {
            pledge_cards[1] as u32
        } else {
            seat_cards[1]
        };
        seat_cards[1] -= move_c;
        seat_cards[2] += move_c;

        let move_g = if (pledge_gems[1] as u64) < seat_gems[1] {
            pledge_gems[1] as u64
        } else {
            seat_gems[1]
        };
        let fee = compute_broker_fee_units(move_g, fee_bps);
        seat_gems[1] -= move_g;
        broker_gems += fee;
        seat_gems[2] += move_g - fee;
    }

    let total_cards = seat_cards[0] + seat_cards[1] + seat_cards[2] + seat_cards[3] + env_cards;
    let total_gems =
        seat_gems[0] + seat_gems[1] + seat_gems[2] + seat_gems[3] + env_gems + broker_gems;
    (total_cards, total_gems)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_starter_protected_ownership_invariant() {
        let owner_initial: u8 = kani::any();
        let protected_selector: u8 = kani::any();
        let requested_wager: u8 = kani::any();
        let forfeit: bool = kani::any();

        let protected = owner_initial & protected_selector;
        let (owner_after, transferred) = model_starter_protected_settlement(
            owner_initial,
            protected_selector,
            requested_wager,
            forfeit,
        );

        // Every starter-protected card remains owned by the original owner.
        assert!((owner_after & protected) == protected);
        // Zero starter-protected cards ever transfer out to a counterparty or sink.
        assert!((transferred & protected) == 0);
        // Total ownership is partitioned without duplication or loss.
        assert!((owner_after | transferred) == owner_initial);
        assert!((owner_after & transferred) == 0);
    }

    #[kani::proof]
    fn verify_learned_design_count_strictly_monotonic() {
        let initial: u16 = kani::any();
        let newly_acquired: u16 = kani::any();
        let defeat_tag: u8 = kani::any();

        let after = model_learned_design_transition(initial, newly_acquired, defeat_tag);

        // Previously learned designs are never lost across defeat or failed extraction.
        assert!((after & initial) == initial);
        assert!(after.count_ones() >= initial.count_ones());

        // Acquiring any genuinely new design strictly increases the learned count.
        if (newly_acquired & !initial) != 0 {
            assert!(after.count_ones() > initial.count_ones());
        }
    }

    #[kani::proof]
    fn verify_escrow_settlement_conservation() {
        let cards = [
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
        ];
        let gems = [
            kani::any::<u16>(),
            kani::any::<u16>(),
            kani::any::<u16>(),
            kani::any::<u16>(),
        ];
        let pledge_cards = [
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
            kani::any::<u8>(),
        ];
        let pledge_gems = [
            kani::any::<u16>(),
            kani::any::<u16>(),
            kani::any::<u16>(),
            kani::any::<u16>(),
        ];
        let fee_bps: u16 = kani::any();
        let outcome_tag: u8 = kani::any();

        let cards_before = cards[0] as u32 + cards[1] as u32 + cards[2] as u32 + cards[3] as u32;
        let gems_before = gems[0] as u64 + gems[1] as u64 + gems[2] as u64 + gems[3] as u64;

        let (cards_after, gems_after) = model_pod_escrow_conservation(
            cards,
            gems,
            pledge_cards,
            pledge_gems,
            fee_bps,
            outcome_tag,
        );

        assert!(cards_after == cards_before);
        assert!(gems_after == gems_before);
    }
}
