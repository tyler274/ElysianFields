//! Match-controller bridge for Commander CR mechanics, Read Ahead Sagas,
//! turn-scoped watchers, and CR 728 rollback checkpoints.

use std::collections::BTreeMap;

use ef_mtg_rules::commander::{
    RulesGoadTracker, RulesInitiativeState, RulesMonarchState, RulesUndercityRoom,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::saga::{ReadAheadEntryOutcome, SagaChapterTrigger, SagaError, SagaState};
use ef_mtg_rules::state::{GameState, RollbackError, RollbackJournal};
use ef_mtg_rules::triggers::TurnWatchers;
use ef_mtg_rules::turn::Phase;
use serde::{Deserialize, Serialize};

/// Deterministic snapshot of Commander mechanics attached to a match replay/frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchMechanicsSnapshot {
    /// Current Monarch seat, if any (CR 724).
    pub monarch: Option<PlayerId>,
    /// Current Initiative holder seat, if any (CR 725).
    pub initiative_holder: Option<PlayerId>,
    /// Occupied Undercity room per active seat.
    pub initiative_rooms: BTreeMap<PlayerId, RulesUndercityRoom>,
    /// Completed Undercity runs per active seat.
    pub initiative_completions: BTreeMap<PlayerId, u32>,
    /// Total spells cast during the current turn.
    pub spells_cast_this_turn: u32,
    /// Total creatures that died during the current turn (Morbid).
    pub creatures_died_this_turn: u32,
    /// Whether Morbid is currently active.
    pub morbid_met: bool,
    /// Number of tracked active Sagas.
    pub active_sagas_count: usize,
    /// Active CR 728 rollback checkpoint nesting depth.
    pub rollback_depth: usize,
    /// Deterministic FNV-1a digest over the snapshot fields.
    pub snapshot_digest: u64,
}

/// Pure-Rust Commander mechanics controller state for `ef-match-controller`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchMechanicsState {
    /// CR 603 turn-scoped event watchers.
    pub watchers: TurnWatchers,
    /// CR 724 Monarch tracker.
    pub monarch: RulesMonarchState,
    /// CR 725 Initiative and Undercity tracker.
    pub initiative: RulesInitiativeState,
    /// CR 701.15 Goad combat tracker.
    pub goad: RulesGoadTracker,
    /// Active CR 714 Saga states keyed by permanent object ID.
    pub sagas: BTreeMap<ObjectId, SagaState>,
    /// CR 728 rollback journal for illegal action recovery.
    pub rollback_journal: RollbackJournal,
}

impl MatchMechanicsState {
    /// Creates an empty match mechanics state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts a new turn for `active_player`: resets watchers, clears goads authored by
    /// `active_player`, and fires CR 725.2 upkeep venture if holding Initiative.
    pub fn record_turn_start(&mut self, active_player: PlayerId) -> Option<RulesUndercityRoom> {
        self.watchers.reset_for_new_turn();
        self.goad.clear_for_goader_turn_start(active_player);
        self.initiative.upkeep_venture(active_player)
    }

    /// Records a spell cast during the current turn.
    pub fn record_spell_cast(&mut self, caster: PlayerId, is_creature: bool) {
        self.watchers.record_spell_cast(caster, is_creature);
    }

    /// Records a creature dying during the current turn.
    pub fn record_creature_died(&mut self) {
        self.watchers.record_creature_died();
    }

    /// Records a player declaring an attacker during the current turn.
    pub fn record_player_attacked(&mut self, attacker: PlayerId) {
        self.watchers.record_player_attacked(attacker);
    }

    /// Processes combat damage to a player, updating watchers, Monarch, and Initiative.
    pub fn record_combat_damage(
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

    /// Marks `creature` as goaded by `goader` (CR 701.15).
    pub fn goad_creature(&mut self, creature: ObjectId, goader: PlayerId) {
        self.goad.goad_creature(creature, goader);
    }

    /// Validates that attacking `defender` obeys CR 701.15b goad restrictions.
    pub fn verify_goaded_attack_declaration(
        &self,
        creature: ObjectId,
        defender: PlayerId,
        alive_opponents: &[PlayerId],
    ) -> Result<(), String> {
        let legal = self.goad.legal_attack_targets(creature, alive_opponents);
        if legal.contains(&defender) {
            Ok(())
        } else {
            Err(format!(
                "goad violation: creature {creature} cannot attack {defender}; legal={legal:?}"
            ))
        }
    }

    /// Registers a Saga entering with CR 714.3 / CR 702.155 Read Ahead.
    pub fn start_saga_read_ahead(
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

    /// Advances a tracked Saga on its controller's precombat main phase (CR 714.3b).
    pub fn advance_saga_precombat(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
    ) -> Vec<SagaChapterTrigger> {
        self.sagas
            .get_mut(&object_id)
            .map(|saga| saga.advance_on_precombat_main(object_id, controller, Phase::PrecombatMain))
            .unwrap_or_default()
    }

    /// Resolves a Saga's final chapter and returns whether CR 704.5s / CR 714.4 now triggers sacrifice.
    pub fn resolve_saga_final(&mut self, object_id: ObjectId) -> bool {
        if let Some(saga) = self.sagas.get_mut(&object_id) {
            saga.mark_final_chapter_resolved();
            saga.should_sacrifice_sba()
        } else {
            false
        }
    }

    /// Begins a CR 728 rollback checkpoint before a tentative cast.
    pub fn begin_cast_checkpoint(
        &mut self,
        state: &GameState,
        rng_state: u64,
        next_object_id: u64,
    ) -> u64 {
        self.rollback_journal
            .begin(state, rng_state, next_object_id)
    }

    /// Commits the top CR 728 rollback checkpoint after a legal cast completes.
    pub fn commit_cast_checkpoint(&mut self) -> Option<u64> {
        self.rollback_journal.commit()
    }

    /// Rolls back `state` after an illegal cast fails mid-flight.
    pub fn rollback_failed_cast(
        &mut self,
        state: &mut GameState,
    ) -> Result<(u64, u64), RollbackError> {
        self.rollback_journal.rollback_last(state)
    }

    /// Cleans up Monarch, Initiative, and Goad when a seat is eliminated.
    pub fn handle_player_eliminated(&mut self, departed: PlayerId, next_active: Option<PlayerId>) {
        self.monarch.on_player_left_game(departed, next_active);
        self.initiative.on_player_left_game(departed, next_active);
        self.goad.on_player_left_game(departed);
    }

    /// Builds a deterministic snapshot with an `ef_core::digest::fnv1a_64` digest.
    #[must_use]
    pub fn snapshot(&self, active_players: &[PlayerId]) -> MatchMechanicsSnapshot {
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
        let mut snap = MatchMechanicsSnapshot {
            monarch: self.monarch.current(),
            initiative_holder: self.initiative.holder(),
            initiative_rooms,
            initiative_completions,
            spells_cast_this_turn: self.watchers.spells_cast_total_this_turn,
            creatures_died_this_turn: self.watchers.creatures_died_this_turn,
            morbid_met: self.watchers.morbid_met(),
            active_sagas_count: self.sagas.len(),
            rollback_depth: self.rollback_journal.depth(),
            snapshot_digest: 0,
        };
        let bytes = serde_json::to_vec(&snap).unwrap_or_default();
        snap.snapshot_digest = ef_core::digest::fnv1a_64(&bytes);
        snap
    }
}
