//! Authoritative replication sync, reconnect parity, CR 800.4a concession +
//! CR 724.4 Monarch transfer, and Spectator fog-of-war projections for
//! Monarch, Initiative/Undercity, Goad, Read Ahead Sagas, Watchers, and Rollback.

use std::collections::BTreeMap;

use bevy::prelude::Component;
use ef_mtg_rules::GameAction;
use ef_mtg_rules::commander::{
    RulesGoadTracker, RulesInitiativeState, RulesMonarchState, RulesUndercityRoom,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::saga::{ReadAheadEntryOutcome, SagaError, SagaState};
use ef_mtg_rules::state::RollbackJournal;
use ef_mtg_rules::triggers::TurnWatchers;
use serde::{Deserialize, Serialize};

use crate::protocol::{NetCommandError, PublicTableState};
use crate::server::AuthoritativeServerState;

/// Replicated public summary of active Commander mechanics safe for all seats and spectators.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplicatedMechanicsState {
    /// Current Monarch seat, if any (CR 724).
    pub monarch: Option<PlayerId>,
    /// Current Initiative holder seat, if any (CR 725).
    pub initiative_holder: Option<PlayerId>,
    /// Occupied Undercity rooms keyed deterministically by seat.
    pub initiative_rooms: BTreeMap<PlayerId, RulesUndercityRoom>,
    /// Completed Undercity runs keyed deterministically by seat.
    pub initiative_completions: BTreeMap<PlayerId, u32>,
    /// Active goaded creature count.
    pub goaded_creatures_count: usize,
    /// Lore counter totals for active Sagas keyed deterministically by permanent ID.
    pub saga_lore_counters: BTreeMap<ObjectId, u32>,
    /// Total spells cast this turn (CR 603 watcher).
    pub spells_cast_this_turn: u32,
    /// Total creatures that died this turn (CR 603 Morbid watcher).
    pub creatures_died_this_turn: u32,
    /// Current CR 728 rollback checkpoint nesting depth.
    pub rollback_depth: usize,
    /// Deterministic 64-bit integrity digest over the replicated payload.
    pub state_digest: u64,
}

/// Strictly redacted view safe to transmit to a non-seated spectator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpectatorMechanicsProjection {
    /// Spectator identifier label (never maps to a hidden player hand/library).
    pub spectator_label: String,
    /// Public table summary.
    pub public_table: PublicTableState,
    /// Public Commander mechanics summary.
    pub mechanics: ReplicatedMechanicsState,
    /// Guaranteed `true`: opponent hands are never exposed to spectators.
    pub hand_cards_hidden: bool,
    /// Guaranteed `true`: library orders are never exposed to spectators.
    pub library_orders_hidden: bool,
}

/// Authoritative coordinator tracking Commander mechanics alongside [`AuthoritativeServerState`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MechanicsSyncController {
    /// CR 724 Monarch tracker.
    pub monarch: RulesMonarchState,
    /// CR 725 Initiative and Undercity tracker.
    pub initiative: RulesInitiativeState,
    /// CR 701.15 Goad combat tracker.
    pub goad: RulesGoadTracker,
    /// Active CR 714 Sagas keyed by permanent object ID.
    pub sagas: BTreeMap<ObjectId, SagaState>,
    /// CR 603 turn-scoped event watchers.
    pub watchers: TurnWatchers,
    /// CR 728 rollback journal.
    pub rollback_journal: RollbackJournal,
}

impl MechanicsSyncController {
    /// Creates an empty mechanics sync controller.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Assigns the Monarch designation to `player`.
    pub const fn become_monarch(&mut self, player: PlayerId) {
        self.monarch.become_monarch(player);
    }

    /// Gives `player` the Initiative and ventures immediately into the Undercity.
    pub fn take_initiative(&mut self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.initiative.take_initiative(player)
    }

    /// Marks `creature` as goaded by `goader` (CR 701.15).
    pub fn goad_creature(&mut self, creature: ObjectId, goader: PlayerId) {
        self.goad.goad_creature(creature, goader);
    }

    /// Registers a Saga entering with CR 714.3 / CR 702.155 Read Ahead.
    pub fn register_saga_read_ahead(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        chapter_count: u32,
        initial_chapter: u32,
    ) -> Result<ReadAheadEntryOutcome, SagaError> {
        let mut saga = SagaState::with_chapters(chapter_count);
        let outcome = saga.enter_with_read_ahead(object_id, controller, initial_chapter)?;
        let _ = self.sagas.insert(object_id, saga);
        Ok(outcome)
    }

    /// Processes combat damage to a player, updating watchers, Monarch, and Initiative.
    pub fn on_combat_damage(
        &mut self,
        attacker: PlayerId,
        damaged: PlayerId,
        amount: u32,
    ) -> (bool, Option<RulesUndercityRoom>) {
        if amount == 0 {
            return (false, None);
        }
        self.watchers.record_damage_dealt(damaged, amount);
        self.watchers.record_life_lost(damaged, amount);
        let monarch_moved = self.monarch.transfer_on_combat_damage(attacker, damaged);
        let next_room = self.initiative.steal_on_combat_damage(attacker, damaged);
        (monarch_moved, next_room)
    }

    /// Advances turn-scoped watchers, expires `active_player`'s goads, and triggers upkeep venture.
    pub fn on_new_turn(&mut self, active_player: PlayerId) -> Option<RulesUndercityRoom> {
        self.watchers.reset_for_new_turn();
        self.goad.clear_for_goader_turn_start(active_player);
        self.initiative.upkeep_venture(active_player)
    }

    /// Applies CR 800.4a concession via `server.engine` and performs CR 724.4 Monarch,
    /// Initiative, and Goad cleanup atomically.
    pub fn handle_seat_concede_cr800_4a(
        &mut self,
        server: &mut AuthoritativeServerState,
        conceding_seat: PlayerId,
        next_active: Option<PlayerId>,
    ) -> Result<(), NetCommandError> {
        if !server
            .engine
            .state
            .game
            .players
            .contains_key(&conceding_seat)
        {
            return Err(NetCommandError::UnknownSeat(conceding_seat));
        }
        server
            .engine
            .apply_action(conceding_seat, GameAction::Concede)
            .map_err(|reason| NetCommandError::RulesRejected(reason.plain_language_hint()))?;
        self.monarch
            .on_player_left_game(conceding_seat, next_active);
        self.initiative
            .on_player_left_game(conceding_seat, next_active);
        self.goad.on_player_left_game(conceding_seat);
        Ok(())
    }

    /// Builds a deterministic replicated mechanics payload with a 64-bit integrity digest.
    #[must_use]
    pub fn build_replicated_mechanics(
        &self,
        active_players: &[PlayerId],
        tracked_creatures: &[ObjectId],
    ) -> ReplicatedMechanicsState {
        let mut initiative_rooms = BTreeMap::new();
        let mut initiative_completions = BTreeMap::new();
        for &player in active_players {
            if let Some(room) = self.initiative.current_room(player) {
                let _ = initiative_rooms.insert(player, room);
            }
            let runs = self.initiative.completed_runs(player);
            if runs > 0 {
                let _ = initiative_completions.insert(player, runs);
            }
        }
        let goaded_creatures_count = tracked_creatures
            .iter()
            .filter(|&&cid| self.goad.is_goaded(cid))
            .count();
        let saga_lore_counters: BTreeMap<ObjectId, u32> = self
            .sagas
            .iter()
            .map(|(&id, saga)| (id, saga.lore_counters))
            .collect();

        let mut payload = ReplicatedMechanicsState {
            monarch: self.monarch.current(),
            initiative_holder: self.initiative.holder(),
            initiative_rooms,
            initiative_completions,
            goaded_creatures_count,
            saga_lore_counters,
            spells_cast_this_turn: self.watchers.spells_cast_total_this_turn,
            creatures_died_this_turn: self.watchers.creatures_died_this_turn,
            rollback_depth: self.rollback_journal.depth(),
            state_digest: 0,
        };
        let encoded = serde_json::to_vec(&payload).unwrap_or_default();
        payload.state_digest = compute_payload_digest_64(&encoded);
        payload
    }

    /// Builds a strictly redacted public + mechanics projection for a spectator.
    #[must_use]
    pub fn build_spectator_projection(
        &self,
        server: &AuthoritativeServerState,
        spectator_label: impl Into<String>,
        active_players: &[PlayerId],
        tracked_creatures: &[ObjectId],
    ) -> SpectatorMechanicsProjection {
        SpectatorMechanicsProjection {
            spectator_label: spectator_label.into(),
            public_table: server.build_public_table_state(),
            mechanics: self.build_replicated_mechanics(active_players, tracked_creatures),
            hand_cards_hidden: true,
            library_orders_hidden: true,
        }
    }
}

/// Verifies exact reconnect parity between live and reconnected replicated mechanics snapshots.
#[must_use]
pub fn verify_reconnect_mechanics_parity(
    live: &ReplicatedMechanicsState,
    reconnected: &ReplicatedMechanicsState,
) -> bool {
    live == reconnected && live.state_digest != 0 && live.state_digest == reconnected.state_digest
}

/// Verifies that none of `secret_tokens` leak anywhere inside a spectator projection JSON.
#[must_use]
pub fn verify_spectator_zero_leak(
    projection: &SpectatorMechanicsProjection,
    secret_tokens: &[&str],
) -> bool {
    if !projection.hand_cards_hidden || !projection.library_orders_hidden {
        return false;
    }
    let Ok(serialized) = serde_json::to_string(projection) else {
        return false;
    };
    secret_tokens
        .iter()
        .filter(|tok| !tok.is_empty())
        .all(|tok| !serialized.contains(*tok))
}

fn compute_payload_digest_64(bytes: &[u8]) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = OFFSET_BASIS;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}
