#![forbid(unsafe_code)]
//! Multiplayer Commander Politics, Partner Damage & Dungeon/Emblem HUD Engine.
//!
//! Pure-Rust, `wasm32-unknown-unknown`-clean state controller combining:
//! - Table deals, truces, automatic turn expiry, and `Oathbreaker` reputation tracking
//! - Partner-aware 4x4 commander damage matrix enforcing CR 903.10a (never pooling slots 0 & 1)
//! - Monarch, Initiative, Undercity dungeon progression, Day/Night, Ring-Tempts 0..=4,
//!   Poison (`>= 10` lethal), Energy, Experience, Commander Tax, and Storm count
//! - Deterministic integer-bps Table Threat Radar and `TableArchenemy` ranking

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod commander_damage;
pub mod deal_escrow_and_monarch_bounds;
pub mod deals;
pub mod error;
pub mod threat;
pub mod trackers;

use serde::{Deserialize, Serialize};

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    CommanderPoliticsHudBevyPlugin, CommanderPoliticsHudState, PoliticsAcceptDealEvent,
    PoliticsAddPoisonEvent, PoliticsAdvanceTurnButton, PoliticsAdvanceTurnEvent,
    PoliticsArchenemyBadge, PoliticsBreakDealEvent, PoliticsDamageCell, PoliticsDealRow,
    PoliticsDeclineDealEvent, PoliticsHeaderText, PoliticsHudRoot, PoliticsProposeDealEvent,
    PoliticsRecordCombatDamageEvent, PoliticsRecordCommanderDamageEvent, PoliticsSeatPanel,
    PoliticsSetMonarchEvent, PoliticsTakeInitiativeEvent, PoliticsUpdateSeatBoardEvent,
};
pub use commander_damage::{
    COMMANDER_DANGER_THRESHOLD, COMMANDER_LETHAL_THRESHOLD, COMMANDER_SLOTS_PER_SEAT,
    CommanderDamageAlert, CommanderDamageAlertKind, CommanderDamageBoard,
};
pub use deal_escrow_and_monarch_bounds::{
    BoundedDealRecord, DealBoundsError, GoadBinding, MAX_DEAL_DURATION_TURNS,
    MIN_DEAL_DURATION_TURNS, assign_crown_exclusive_pure, clear_expired_goads,
    compute_politics_bounds_digest, count_crown_holders_pure, is_deal_expired_pure,
    is_goaded_attack_legal_pure, purge_expired_deals, transfer_crown_on_damage_pure,
    validate_deal_duration_pure, validate_goad_cast_pure, verify_trackers_crown_conservation,
};
pub use deals::{
    DealKind, DealLedger, DealStatus, DealViolationEvent, PoliticsActionKind, SeatReputation,
    TableDeal,
};
pub use error::PoliticsHudError;
pub use threat::{
    SeatBoardInput, SeatCrowns, SeatThreatBreakdown, SeatThreatSummary, TableThreatRadar,
    compute_threat_radar,
};
pub use trackers::{
    DayNightState, MAX_RING_TEMPTS_LEVEL, POISON_LETHAL_THRESHOLD, PoisonAlert, SeatCounters,
    SpecialTrackersState, UndercityAdvanceResult, UndercityProgress, UndercityRoom,
};

/// Default seat count for a standard multiplayer Commander pod.
pub const DEFAULT_COMMANDER_SEATS: u8 = 4;

/// Deterministic FNV-1a 64-bit hash over ordered string segments.
#[must_use]
pub fn hash_digest(parts: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Combined outcome emitted when resolving combat damage between two seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatDamageOutcome {
    pub attacker_seat: u8,
    pub defender_seat: u8,
    pub amount: u16,
    pub broken_deals: Vec<DealViolationEvent>,
    pub monarch_transferred: bool,
    pub initiative_advance: Option<UndercityAdvanceResult>,
    pub commander_alerts: Vec<CommanderDamageAlert>,
}

/// Serializable full HUD snapshot suitable for Desktop Bevy UI, Browser WASM, MCP, or CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoliticsHudSnapshot {
    pub turn: u32,
    pub seat_count: u8,
    pub deals: Vec<TableDeal>,
    pub reputations: Vec<SeatReputation>,
    pub commander_damage: CommanderDamageBoard,
    pub commander_alerts: Vec<CommanderDamageAlert>,
    pub trackers: SpecialTrackersState,
    pub poison_alerts: Vec<PoisonAlert>,
    pub threat_radar: TableThreatRadar,
    pub digest: u64,
}

/// Unified multiplayer Commander politics HUD controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoliticsHudController {
    seat_count: u8,
    turn: u32,
    deals: DealLedger,
    commander_damage: CommanderDamageBoard,
    trackers: SpecialTrackersState,
    board_inputs: Vec<SeatBoardInput>,
}

impl PoliticsHudController {
    /// Creates a new controller for a `seat_count`-seat multiplayer pod (`2..=8`).
    pub fn new(seat_count: u8) -> Result<Self, PoliticsHudError> {
        if !(2..=8).contains(&seat_count) {
            return Err(PoliticsHudError::InvalidSeatCount { seat_count });
        }
        let board_inputs = (0..seat_count)
            .map(SeatBoardInput::starting_commander)
            .collect();
        Ok(Self {
            seat_count,
            turn: 1,
            deals: DealLedger::new(seat_count),
            commander_damage: CommanderDamageBoard::new(seat_count),
            trackers: SpecialTrackersState::new(seat_count),
            board_inputs,
        })
    }

    /// Creates a standard 4-seat Commander pod controller.
    #[must_use]
    pub fn new_commander_pod() -> Self {
        Self {
            seat_count: DEFAULT_COMMANDER_SEATS,
            turn: 1,
            deals: DealLedger::new(DEFAULT_COMMANDER_SEATS),
            commander_damage: CommanderDamageBoard::new(DEFAULT_COMMANDER_SEATS),
            trackers: SpecialTrackersState::new(DEFAULT_COMMANDER_SEATS),
            board_inputs: (0..DEFAULT_COMMANDER_SEATS)
                .map(SeatBoardInput::starting_commander)
                .collect(),
        }
    }

    /// Returns the number of seats in this pod.
    #[must_use]
    pub fn seat_count(&self) -> u8 {
        self.seat_count
    }

    /// Returns the current global turn counter (1-based).
    #[must_use]
    pub fn current_turn(&self) -> u32 {
        self.turn
    }

    /// Advances the global turn counter, resets storm count, and expires elapsed active deals.
    /// Returns the IDs of all deals that expired unbroken this turn.
    pub fn advance_turn(&mut self) -> Vec<u64> {
        self.turn = self.turn.saturating_add(1);
        self.trackers.reset_storm();
        self.deals.expire_for_turn(self.turn)
    }

    /// Proposes a table deal between two distinct seats.
    pub fn propose_deal(
        &mut self,
        proposer_seat: u8,
        counterparty_seat: u8,
        kind: DealKind,
    ) -> Result<u64, PoliticsHudError> {
        self.deals
            .propose(proposer_seat, counterparty_seat, kind, self.turn)
    }

    /// Accepts a pending deal as its counterparty.
    pub fn accept_deal(
        &mut self,
        deal_id: u64,
        actor_seat: u8,
    ) -> Result<&TableDeal, PoliticsHudError> {
        self.deals.accept(deal_id, actor_seat, self.turn)
    }

    /// Declines a pending deal as its counterparty.
    pub fn decline_deal(
        &mut self,
        deal_id: u64,
        actor_seat: u8,
    ) -> Result<&TableDeal, PoliticsHudError> {
        self.deals.decline(deal_id, actor_seat)
    }

    /// Explicitly marks an active deal broken and stamps `violator_seat` as `Oathbreaker`.
    pub fn break_deal(
        &mut self,
        deal_id: u64,
        violator_seat: u8,
        reason: impl Into<String>,
    ) -> Result<DealViolationEvent, PoliticsHudError> {
        self.deals
            .break_deal(deal_id, violator_seat, reason, self.turn)
    }

    /// Checks a hostile attack or targeting action against active non-aggression truces.
    pub fn record_hostile_action(
        &mut self,
        actor_seat: u8,
        target_seat: u8,
        action: PoliticsActionKind,
    ) -> Result<Vec<DealViolationEvent>, PoliticsHudError> {
        self.deals
            .check_hostile_action(actor_seat, target_seat, action, self.turn)
    }

    /// Records combat damage dealt by a specific commander slot (Partner slots never pool).
    pub fn record_commander_damage(
        &mut self,
        attacker_seat: u8,
        commander_slot: u8,
        defender_seat: u8,
        amount: u16,
    ) -> Result<Vec<CommanderDamageAlert>, PoliticsHudError> {
        self.commander_damage
            .record_damage(attacker_seat, commander_slot, defender_seat, amount)
    }

    /// Resolves combat damage between two seats in one atomic HUD step:
    /// checks truces, transfers Monarch & Initiative, updates defender life,
    /// and records separate-slot commander damage when `commander_slot` is provided.
    pub fn record_combat_damage(
        &mut self,
        attacker_seat: u8,
        defender_seat: u8,
        amount: u16,
        commander_slot: Option<u8>,
    ) -> Result<CombatDamageOutcome, PoliticsHudError> {
        if attacker_seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat: attacker_seat,
                seat_count: self.seat_count,
            });
        }
        if defender_seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat: defender_seat,
                seat_count: self.seat_count,
            });
        }
        if let Some(slot) = commander_slot
            && usize::from(slot) >= COMMANDER_SLOTS_PER_SEAT
        {
            return Err(PoliticsHudError::InvalidCommanderSlot { slot });
        }

        let broken_deals = self.deals.check_hostile_action(
            attacker_seat,
            defender_seat,
            PoliticsActionKind::Attack,
            self.turn,
        )?;
        let (monarch_transferred, initiative_advance, commander_alerts) = if amount > 0 {
            let monarch = self
                .trackers
                .transfer_monarch_on_combat_damage(attacker_seat, defender_seat)?;
            let initiative = self
                .trackers
                .transfer_initiative_on_combat_damage(attacker_seat, defender_seat)?;
            let alerts = match commander_slot {
                Some(slot) => self.commander_damage.record_damage(
                    attacker_seat,
                    slot,
                    defender_seat,
                    amount,
                )?,
                None => Vec::new(),
            };
            (monarch, initiative, alerts)
        } else {
            (false, None, Vec::new())
        };

        if let Some(board) = self.board_inputs.get_mut(usize::from(defender_seat)) {
            board.life = board.life.saturating_sub(i32::from(amount));
        }

        Ok(CombatDamageOutcome {
            attacker_seat,
            defender_seat,
            amount,
            broken_deals,
            monarch_transferred,
            initiative_advance,
            commander_alerts,
        })
    }

    /// Updates the board-state inputs used for a seat's Threat Radar score.
    pub fn update_seat_board(&mut self, input: SeatBoardInput) -> Result<(), PoliticsHudError> {
        if input.seat >= self.seat_count {
            return Err(PoliticsHudError::InvalidSeat {
                seat: input.seat,
                seat_count: self.seat_count,
            });
        }
        self.board_inputs[usize::from(input.seat)] = input;
        Ok(())
    }

    /// Read-only access to the deal ledger.
    #[must_use]
    pub fn deals(&self) -> &DealLedger {
        &self.deals
    }

    /// Read-only access to the partner-aware commander damage matrix.
    #[must_use]
    pub fn commander_damage(&self) -> &CommanderDamageBoard {
        &self.commander_damage
    }

    /// Read-only access to the special multiplayer emblem and counter tracker strip.
    #[must_use]
    pub fn trackers(&self) -> &SpecialTrackersState {
        &self.trackers
    }

    /// Mutable access to the special multiplayer emblem and counter tracker strip.
    pub fn trackers_mut(&mut self) -> &mut SpecialTrackersState {
        &mut self.trackers
    }

    /// Computes the live Table Threat Radar and current `TableArchenemy`.
    #[must_use]
    pub fn threat_radar(&self) -> TableThreatRadar {
        compute_threat_radar(
            &self.board_inputs,
            &self.commander_damage,
            &self.trackers,
            &self.deals,
        )
    }

    /// Computes a deterministic FNV-1a 64-bit digest over the entire politics HUD state.
    #[must_use]
    pub fn state_digest(&self) -> u64 {
        let mut parts = Vec::new();
        parts.push(format!("seats:{}:turn:{}", self.seat_count, self.turn));
        self.deals.append_digest_parts(&mut parts);
        self.commander_damage.append_digest_parts(&mut parts);
        self.trackers.append_digest_parts(&mut parts);
        for board in &self.board_inputs {
            parts.push(format!(
                "board:{}:l={}:p={}:m={}:h={}",
                board.seat, board.life, board.total_power, board.open_mana, board.hand_count,
            ));
        }
        hash_digest(&parts)
    }

    /// Builds a complete serializable snapshot of the HUD state.
    #[must_use]
    pub fn snapshot(&self) -> PoliticsHudSnapshot {
        PoliticsHudSnapshot {
            turn: self.turn,
            seat_count: self.seat_count,
            deals: self.deals.deals().to_vec(),
            reputations: self.deals.reputations().to_vec(),
            commander_damage: self.commander_damage.clone(),
            commander_alerts: self.commander_damage.active_alerts(),
            trackers: self.trackers.clone(),
            poison_alerts: self.trackers.poison_alerts(),
            threat_radar: self.threat_radar(),
            digest: self.state_digest(),
        }
    }

    /// Serializes the controller state to JSON.
    pub fn to_json(&self) -> Result<String, PoliticsHudError> {
        serde_json::to_string_pretty(self)
            .map_err(|err| PoliticsHudError::Serialization(err.to_string()))
    }

    /// Deserializes a controller state from JSON, rejecting structurally tampered payloads.
    pub fn from_json(raw: &str) -> Result<Self, PoliticsHudError> {
        let controller: Self = serde_json::from_str(raw)
            .map_err(|err| PoliticsHudError::Serialization(err.to_string()))?;
        controller.validate()?;
        Ok(controller)
    }

    fn validate(&self) -> Result<(), PoliticsHudError> {
        if !(2..=8).contains(&self.seat_count) {
            return Err(PoliticsHudError::Serialization(format!(
                "invalid seat_count {}: expected 2..=8",
                self.seat_count
            )));
        }
        if self.turn == 0 {
            return Err(PoliticsHudError::Serialization(
                "turn must be at least 1".to_string(),
            ));
        }
        if self.board_inputs.len() != usize::from(self.seat_count) {
            return Err(PoliticsHudError::Serialization(format!(
                "board_inputs length {} does not match seat_count {}",
                self.board_inputs.len(),
                self.seat_count
            )));
        }
        for (idx, board) in self.board_inputs.iter().enumerate() {
            if usize::from(board.seat) != idx {
                return Err(PoliticsHudError::Serialization(format!(
                    "board_inputs entry at index {idx} has mismatched seat {}",
                    board.seat
                )));
            }
        }
        self.deals.validate_layout(self.seat_count)?;
        self.commander_damage.validate_layout(self.seat_count)?;
        self.trackers.validate_layout(self.seat_count)?;
        Ok(())
    }
}

/// Builds a rich deterministic 4-seat Commander showcase snapshot for MCP and CLI tools.
///
/// Panics are avoided by construction with validated seat/slot constants.
#[must_use]
pub fn showcase_commander_politics_hud() -> PoliticsHudSnapshot {
    let mut hud = PoliticsHudController::new_commander_pod();

    let _ = hud.update_seat_board(SeatBoardInput {
        seat: 0,
        life: 36,
        total_power: 14,
        open_mana: 4,
        hand_count: 6,
    });
    let _ = hud.update_seat_board(SeatBoardInput {
        seat: 1,
        life: 31,
        total_power: 7,
        open_mana: 2,
        hand_count: 5,
    });
    let _ = hud.update_seat_board(SeatBoardInput {
        seat: 2,
        life: 24,
        total_power: 22,
        open_mana: 6,
        hand_count: 7,
    });
    let _ = hud.update_seat_board(SeatBoardInput {
        seat: 3,
        life: 39,
        total_power: 5,
        open_mana: 3,
        hand_count: 4,
    });

    if let Ok(truce_id) = hud.propose_deal(0, 1, DealKind::NonAggressionTruce { turns: 2 }) {
        let _ = hud.accept_deal(truce_id, 1);
    }
    if let Ok(pact_id) = hud.propose_deal(0, 3, DealKind::TargetRemovalPact { target_seat: 2 }) {
        let _ = hud.accept_deal(pact_id, 3);
    }

    let _ = hud.trackers_mut().set_monarch(0);
    let _ = hud.trackers_mut().take_initiative(2);
    let _ = hud
        .trackers_mut()
        .venture_undercity(2, Some(UndercityRoom::LostWell));
    let _ = hud.trackers_mut().advance_day_night();
    let _ = hud.trackers_mut().tempt_by_ring(0);
    let _ = hud.trackers_mut().tempt_by_ring(0);
    let _ = hud.trackers_mut().add_energy(1, 6);
    let _ = hud.trackers_mut().add_experience(3, 4);
    let _ = hud.trackers_mut().add_poison(1, 4);
    let _ = hud.trackers_mut().record_commander_cast(2, 0);
    let _ = hud.trackers_mut().record_commander_cast(2, 1);
    let _ = hud.trackers_mut().increment_storm();
    let _ = hud.trackers_mut().increment_storm();

    let _ = hud.record_combat_damage(2, 0, 16, Some(0));
    let _ = hud.record_commander_damage(2, 1, 0, 8);
    let _ = hud.record_combat_damage(1, 0, 4, Some(0));

    hud.snapshot()
}
