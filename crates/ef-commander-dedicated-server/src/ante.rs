//! Room-level opt-in unanimous ante consent, forged variant normalization,
//! starter-deck floor checks, and single-shot atomic settlement ledger.
//!
//! Mirrors the canonical ante and ascendancy DTOs cleanly without adding
//! workspace dependency cycles.

use std::collections::{BTreeMap, BTreeSet};

use ef_format_ruleset_engine::{AnteRulesetMode, ForgedVariantPolicy};
use serde::{Deserialize, Serialize};

use crate::protocol::RoomId;

/// Hard upper bound on ante cards staked per seat in a single room pod.
pub const MAX_ANTE_CARDS_PER_SEAT: usize = 16;

/// Minimum number of legal starter decks a wagering seat must retain.
pub const MIN_LEGAL_STARTER_DECK_FLOOR: usize = 1;

/// Ownership provenance mirrored 1:1 with the extraction/ante contract.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum AnteCardProvenance {
    /// Starter deck floor card. Always immune to ante, trade, or forfeiture.
    SoulboundStarter,
    /// Non-starter card earned through play. Eligible for opt-in ante.
    #[default]
    EarnedTradable,
    /// Gem-forged variant card. Eligible for opt-in ante and normalized under
    /// [`ForgedVariantPolicy::TournamentNormalized`].
    ForgedVariant,
}

impl AnteCardProvenance {
    /// Returns `true` when this provenance is unlosable starter-deck stock.
    #[must_use]
    pub const fn is_soulbound(self) -> bool {
        matches!(self, Self::SoulboundStarter)
    }

    /// Returns `true` when this provenance may be staked in an opt-in ante wager.
    #[must_use]
    pub const fn can_be_wagered(self) -> bool {
        !self.is_soulbound()
    }
}

/// Enforcement category mirrored 1:1 with the ante enforcement contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteEnforcementKind {
    /// Players directly negotiate and unanimously opt into a wagered match.
    #[default]
    PlayerNegotiated,
    /// A faction or merchant broker NPC escrows and enforces the wager.
    NpcEnforced,
    /// An environmental hazard enforces an agreed toll wager.
    EnvironmentalEnforced,
}

/// A single staked card submitted by a seat for an opt-in ante match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteStakeItem {
    /// Unique card instance identifier within the player's vault.
    pub instance_id: u64,
    /// Base canonical card identifier (never an unplayed decklist dump).
    pub base_card_id: String,
    /// Ownership provenance controlling soulbound immunity.
    pub provenance: AnteCardProvenance,
    /// Forged power bonus before format normalization.
    #[serde(default)]
    pub forged_power_bonus: i8,
    /// Forged toughness bonus before format normalization.
    #[serde(default)]
    pub forged_toughness_bonus: i8,
    /// Forged extra ability slots before format normalization.
    #[serde(default)]
    pub forged_ability_slots: u8,
    /// Cosmetic shimmer tier preserved even under `TournamentNormalized`.
    #[serde(default)]
    pub shimmer_tier: u8,
}

impl AnteStakeItem {
    /// Projects this stake's effective gameplay stats under `policy`.
    ///
    /// Under [`ForgedVariantPolicy::TournamentNormalized`], power, toughness,
    /// and extra ability-slot bonuses are zeroed while cosmetic `shimmer_tier`
    /// remains preserved.
    #[must_use]
    pub fn normalize_for_policy(&self, policy: ForgedVariantPolicy) -> NormalizedStakeStats {
        let forged_active =
            policy.allows_forged() && matches!(self.provenance, AnteCardProvenance::ForgedVariant);
        if forged_active {
            NormalizedStakeStats {
                instance_id: self.instance_id,
                base_card_id: self.base_card_id.clone(),
                power_bonus: self.forged_power_bonus,
                toughness_bonus: self.forged_toughness_bonus,
                ability_slots: self.forged_ability_slots,
                shimmer_tier: self.shimmer_tier,
                forged_active: true,
                cosmetic_preserved: true,
            }
        } else {
            NormalizedStakeStats {
                instance_id: self.instance_id,
                base_card_id: self.base_card_id.clone(),
                power_bonus: 0,
                toughness_bonus: 0,
                ability_slots: 0,
                shimmer_tier: self.shimmer_tier,
                forged_active: false,
                cosmetic_preserved: true,
            }
        }
    }
}

/// Format-normalized stake stats projected in `AnteStatusUpdated` broadcasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedStakeStats {
    pub instance_id: u64,
    pub base_card_id: String,
    pub power_bonus: i8,
    pub toughness_bonus: i8,
    pub ability_slots: u8,
    pub shimmer_tier: u8,
    pub forged_active: bool,
    pub cosmetic_preserved: bool,
}

/// Public per-seat ante consent and stake summary.
///
/// Structurally omits unplayed decklists and hidden card identities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteSeatStatus {
    pub seat: u8,
    pub opted_in: bool,
    pub staked_card_count: usize,
    pub legal_starter_deck_count: usize,
    pub normalized_stakes: Vec<NormalizedStakeStats>,
}

/// Lifecycle state of a room's ante escrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteEscrowState {
    #[default]
    Unlocked,
    Locked,
    Settled,
    Refunded,
}

/// Single transfer line inside a room's [`AnteSettlementLedger`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteTransferEntry {
    pub from_seat: u8,
    pub to_seat: Option<u8>,
    pub card_instance_ids: Vec<u64>,
}

/// Deterministic, single-shot settlement ledger emitted when an ante match ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteSettlementLedger {
    pub room_id: RoomId,
    pub enforcement: AnteEnforcementKind,
    pub winner_seat: Option<u8>,
    pub refunded: bool,
    pub transfers: Vec<AnteTransferEntry>,
    pub total_cards_transferred: usize,
}

/// Authoritative room-level ante consent, escrow, and single-shot settlement state.
#[derive(Debug, Clone, Default)]
pub struct RoomAnteState {
    pub enforcement: AnteEnforcementKind,
    pub seat_consent: BTreeMap<u8, bool>,
    pub seat_stakes: BTreeMap<u8, Vec<AnteStakeItem>>,
    pub seat_starter_deck_counts: BTreeMap<u8, usize>,
    pub escrow_state: AnteEscrowState,
    pub settlement_ledger: Option<AnteSettlementLedger>,
}

impl RoomAnteState {
    /// Creates an unlocked, empty ante tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets transient lobby consent and stakes (for example, when ante is disabled).
    pub fn clear_unlocked(&mut self) {
        if self.escrow_state == AnteEscrowState::Unlocked {
            self.seat_consent.clear();
            self.seat_stakes.clear();
            self.seat_starter_deck_counts.clear();
            self.settlement_ledger = None;
        }
    }

    /// Removes a seat's consent/stake records when it leaves or is kicked pre-start.
    pub fn clear_seat(&mut self, seat: u8) {
        if self.escrow_state == AnteEscrowState::Unlocked {
            let _ = self.seat_consent.remove(&seat);
            let _ = self.seat_stakes.remove(&seat);
            let _ = self.seat_starter_deck_counts.remove(&seat);
        }
    }

    /// Updates a seat's explicit opt-in consent flag.
    pub fn set_consent(&mut self, seat: u8, opted_in: bool) -> Result<(), String> {
        if self.escrow_state != AnteEscrowState::Unlocked {
            return Err("cannot modify ante consent after escrow is locked".to_string());
        }
        let _ = self.seat_consent.insert(seat, opted_in);
        Ok(())
    }

    /// Validates and records a seat's proposed stake items.
    ///
    /// Anti-bait-and-switch invariant: changing a stake clears other seats'
    /// `opted_in` flags so unanimous consent must cover the final stake set.
    pub fn submit_stake(
        &mut self,
        seat: u8,
        cards: Vec<AnteStakeItem>,
        legal_starter_deck_count: usize,
        ante_mode: AnteRulesetMode,
    ) -> Result<(), String> {
        if !ante_mode.is_enabled() {
            return Err("ante wagering is disabled by room ruleset".to_string());
        }
        if self.escrow_state != AnteEscrowState::Unlocked {
            return Err("cannot modify ante stake after escrow is locked".to_string());
        }
        if cards.len() > MAX_ANTE_CARDS_PER_SEAT {
            return Err(format!(
                "seat {seat} staked {} cards, exceeding limit {MAX_ANTE_CARDS_PER_SEAT}",
                cards.len()
            ));
        }
        if legal_starter_deck_count < MIN_LEGAL_STARTER_DECK_FLOOR {
            return Err(format!(
                "starter deck floor violation: seat {seat} must retain at least {MIN_LEGAL_STARTER_DECK_FLOOR} legal starter deck"
            ));
        }

        let mut seen_ids = BTreeSet::new();
        for (&other_seat, other_cards) in &self.seat_stakes {
            if other_seat == seat {
                continue;
            }
            for card in other_cards {
                let _ = seen_ids.insert(card.instance_id);
            }
        }
        for card in &cards {
            if card.provenance.is_soulbound() {
                return Err(format!(
                    "soulbound starter card {} belonging to seat {seat} cannot be staked",
                    card.instance_id
                ));
            }
            if !seen_ids.insert(card.instance_id) {
                return Err(format!(
                    "duplicate card instance {} appears across stakes",
                    card.instance_id
                ));
            }
        }

        // Bait-and-switch defense: changing stakes invalidates prior consents
        // from all other seats until they re-affirm opt-in.
        for (&other_seat, opted_in) in &mut self.seat_consent {
            if other_seat != seat {
                *opted_in = false;
            }
        }

        let _ = self.seat_stakes.insert(seat, cards);
        let _ = self
            .seat_starter_deck_counts
            .insert(seat, legal_starter_deck_count);
        Ok(())
    }

    /// Validates all ante invariants across `required_seats` and locks escrow.
    pub fn validate_and_lock(
        &mut self,
        ante_mode: AnteRulesetMode,
        required_seats: &[u8],
    ) -> Result<(), String> {
        if !ante_mode.is_enabled() {
            return Ok(());
        }
        if self.escrow_state != AnteEscrowState::Unlocked {
            return Err("ante escrow is already locked or settled".to_string());
        }

        let mut all_checked: BTreeSet<u8> = required_seats.iter().copied().collect();
        all_checked.extend(self.seat_stakes.keys().copied());

        let mut seen_ids = BTreeSet::new();
        for seat in all_checked {
            let opted_in = self.seat_consent.get(&seat).copied().unwrap_or(false);
            if !opted_in {
                return Err(format!(
                    "unanimous ante consent violated: seat {seat} has not opted in"
                ));
            }

            if let Some(cards) = self.seat_stakes.get(&seat) {
                if !cards.is_empty() {
                    let floor = self
                        .seat_starter_deck_counts
                        .get(&seat)
                        .copied()
                        .unwrap_or(0);
                    if floor < MIN_LEGAL_STARTER_DECK_FLOOR {
                        return Err(format!(
                            "starter deck floor violation: seat {seat} would have fewer than {MIN_LEGAL_STARTER_DECK_FLOOR} legal starter deck"
                        ));
                    }
                }
                for card in cards {
                    if card.provenance.is_soulbound() {
                        return Err(format!(
                            "soulbound starter card {} belonging to seat {seat} cannot be staked",
                            card.instance_id
                        ));
                    }
                    if !seen_ids.insert(card.instance_id) {
                        return Err(format!(
                            "duplicate card instance {} appears across stakes",
                            card.instance_id
                        ));
                    }
                }
            }
        }

        self.escrow_state = AnteEscrowState::Locked;
        Ok(())
    }

    /// Executes single-shot atomic escrow settlement on match completion.
    ///
    /// Fails closed if escrow is not locked or has already been settled.
    pub fn settle_once(
        &mut self,
        room_id: &RoomId,
        winner_seat: Option<u8>,
    ) -> Result<AnteSettlementLedger, String> {
        match self.escrow_state {
            AnteEscrowState::Locked => {}
            AnteEscrowState::Unlocked => {
                return Err("cannot settle ante escrow before it is locked".to_string());
            }
            AnteEscrowState::Settled | AnteEscrowState::Refunded => {
                return Err("ante escrow has already been settled".to_string());
            }
        }

        let ledger = if let Some(winner) = winner_seat {
            let mut transfers = Vec::new();
            let mut total_cards = 0usize;
            for (&seat, cards) in &self.seat_stakes {
                if seat == winner || cards.is_empty() {
                    continue;
                }
                let card_instance_ids: Vec<u64> = cards.iter().map(|c| c.instance_id).collect();
                total_cards = total_cards.saturating_add(card_instance_ids.len());
                transfers.push(AnteTransferEntry {
                    from_seat: seat,
                    to_seat: Some(winner),
                    card_instance_ids,
                });
            }
            self.escrow_state = AnteEscrowState::Settled;
            AnteSettlementLedger {
                room_id: room_id.clone(),
                enforcement: self.enforcement,
                winner_seat: Some(winner),
                refunded: false,
                transfers,
                total_cards_transferred: total_cards,
            }
        } else {
            self.escrow_state = AnteEscrowState::Refunded;
            AnteSettlementLedger {
                room_id: room_id.clone(),
                enforcement: self.enforcement,
                winner_seat: None,
                refunded: true,
                transfers: Vec::new(),
                total_cards_transferred: 0,
            }
        };

        self.settlement_ledger = Some(ledger.clone());
        Ok(ledger)
    }

    /// Projects per-seat public ante status under `forged_variant_policy` with
    /// zero unplayed decklist disclosure.
    #[must_use]
    pub fn build_seat_statuses(
        &self,
        occupied_seats: &[u8],
        forged_variant_policy: ForgedVariantPolicy,
    ) -> Vec<AnteSeatStatus> {
        occupied_seats
            .iter()
            .map(|&seat| {
                let opted_in = self.seat_consent.get(&seat).copied().unwrap_or(false);
                let cards = self.seat_stakes.get(&seat).map_or(&[][..], Vec::as_slice);
                let normalized_stakes: Vec<NormalizedStakeStats> = cards
                    .iter()
                    .map(|c| c.normalize_for_policy(forged_variant_policy))
                    .collect();
                let legal_starter_deck_count = self
                    .seat_starter_deck_counts
                    .get(&seat)
                    .copied()
                    .unwrap_or(MIN_LEGAL_STARTER_DECK_FLOOR);
                AnteSeatStatus {
                    seat,
                    opted_in,
                    staked_card_count: cards.len(),
                    legal_starter_deck_count,
                    normalized_stakes,
                }
            })
            .collect()
    }
}
