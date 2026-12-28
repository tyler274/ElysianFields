//! Live-session integration for Commander CR mechanics and turn watchers:
//! - CR 603 turn-scoped watchers (`TurnWatchers`)
//! - CR 701.15 Goad combat forcing (`RulesGoadTracker`)
//! - CR 714.3 / CR 702.155 Read Ahead Sagas (`SagaState::enter_with_read_ahead`)
//! - CR 724 Monarch designation (`RulesMonarchState`)
//! - CR 725 Initiative and Undercity progression (`RulesInitiativeState`)
//! - CR 728 illegal-cast rollback (`RollbackJournal`)

use std::collections::BTreeMap;

use ef_mtg_rules::commander::{
    RulesGoadTracker, RulesInitiativeState, RulesMonarchState, RulesUndercityRoom,
};
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::saga::{
    ReadAheadEntryOutcome, SagaChapterTrigger, SagaError, SagaSacrificeSba, SagaState,
    check_saga_sacrifice_sbas,
};
use ef_mtg_rules::state::{GameState, RollbackError, RollbackJournal};
use ef_mtg_rules::triggers::TurnWatchers;
use ef_mtg_rules::turn::Phase;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Summary produced when advancing a Commander pod to a new active player's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnStartMechanicsSummary {
    /// Player whose turn just began.
    pub active_player: PlayerId,
    /// Undercity room entered via CR 725.2 upkeep venture, if the active player held Initiative.
    pub upkeep_room_entered: Option<RulesUndercityRoom>,
    /// Whether the active player currently holds the Monarch designation (CR 724.2 end-step draw).
    pub is_monarch: bool,
}

/// Outcome produced when unblocked combat damage hits a player in a Commander pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatDamageMechanicsOutcome {
    /// Whether the Monarch designation transferred from `damaged` to `attacker` (CR 724.2).
    pub monarch_transferred: bool,
    /// New current Monarch after resolving combat damage, if any.
    pub current_monarch: Option<PlayerId>,
    /// Undercity room entered if `attacker` stole the Initiative from `damaged` (CR 725.2).
    pub initiative_room_entered: Option<RulesUndercityRoom>,
    /// Current Initiative holder after resolving combat damage, if any.
    pub current_initiative_holder: Option<PlayerId>,
}

/// Outcome returned when a tentative cast fails and [`RollbackJournal`] restores the snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RollbackAttemptError<E> {
    /// The tentative action failed and state was cleanly restored to the checkpoint.
    #[error("action failed and rolled back cleanly")]
    RolledBack {
        /// Original error returned by the failed action.
        source: E,
        /// Restored deterministic PRNG cursor.
        rng_state: u64,
        /// Restored monotonic object ID allocator cursor.
        next_object_id: u64,
    },
    /// The rollback checkpoint itself could not be restored.
    #[error("rollback restore failed: {0}")]
    RollbackFailed(#[from] RollbackError),
}

/// Cohesive, deterministic tracker wiring G148 Commander mechanics and CR watchers
/// into a live 2-4 player Commander session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderMechanicsLedger {
    /// CR 603 turn-scoped event watchers (Morbid, Raid, Storm, life loss, damage dealt).
    pub watchers: TurnWatchers,
    /// CR 724 Monarch designation tracker.
    pub monarch: RulesMonarchState,
    /// CR 725 Initiative and Undercity progression tracker.
    pub initiative: RulesInitiativeState,
    /// CR 701.15 Goad combat forcing tracker.
    pub goad: RulesGoadTracker,
    /// Active CR 714 Saga states keyed deterministically by permanent [`ObjectId`].
    pub sagas: BTreeMap<ObjectId, SagaState>,
    /// CR 728 rollback journal for tentative illegal casts and cost payments.
    pub rollback_journal: RollbackJournal,
}

impl CommanderMechanicsLedger {
    /// Creates an empty Commander mechanics ledger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a spell cast in the turn-scoped CR 603 watcher ledger.
    pub fn record_spell_cast(&mut self, caster: PlayerId, is_creature: bool) {
        self.watchers.record_spell_cast(caster, is_creature);
    }

    /// Records a creature dying this turn (Morbid).
    pub fn record_creature_died(&mut self) {
        self.watchers.record_creature_died();
    }

    /// Records a player declaring at least one attacker this turn (Raid).
    pub fn record_player_attacked(&mut self, attacker: PlayerId) {
        self.watchers.record_player_attacked(attacker);
    }

    /// Advances turn-scoped state for `new_active_player`: resets watchers, expires goad
    /// effects created by `new_active_player`, and fires CR 725.2 upkeep venture if eligible.
    pub fn on_new_turn(&mut self, new_active_player: PlayerId) -> TurnStartMechanicsSummary {
        self.watchers.reset_for_new_turn();
        self.goad.clear_for_goader_turn_start(new_active_player);
        let upkeep_room_entered = self.initiative.upkeep_venture(new_active_player);
        let is_monarch = self.monarch.should_draw_at_end_step(new_active_player);
        TurnStartMechanicsSummary {
            active_player: new_active_player,
            upkeep_room_entered,
            is_monarch,
        }
    }

    /// Grants the CR 724 Monarch designation to `player`.
    pub const fn become_monarch(&mut self, player: PlayerId) {
        self.monarch.become_monarch(player);
    }

    /// Returns `true` when `player` draws a card from Monarch at end step (CR 724.2).
    #[must_use]
    pub fn monarch_should_draw_at_end_step(&self, player: PlayerId) -> bool {
        self.monarch.should_draw_at_end_step(player)
    }

    /// Grants the CR 725 Initiative to `player` and ventures immediately into the Undercity.
    pub fn take_initiative(&mut self, player: PlayerId) -> Option<RulesUndercityRoom> {
        self.initiative.take_initiative(player)
    }

    /// Processes combat damage dealt to `damaged` by `attacker`: records watchers and transfers
    /// Monarch (CR 724.2) and Initiative (CR 725.2) when `amount > 0`.
    pub fn on_combat_damage_to_player(
        &mut self,
        attacker: PlayerId,
        damaged: PlayerId,
        amount: u32,
    ) -> CombatDamageMechanicsOutcome {
        if amount == 0 {
            return CombatDamageMechanicsOutcome {
                monarch_transferred: false,
                current_monarch: self.monarch.current(),
                initiative_room_entered: None,
                current_initiative_holder: self.initiative.holder(),
            };
        }
        self.watchers.record_damage_dealt(damaged, amount);
        self.watchers.record_life_lost(damaged, amount);
        let monarch_transferred = self.monarch.transfer_on_combat_damage(attacker, damaged);
        let initiative_room_entered = self.initiative.steal_on_combat_damage(attacker, damaged);
        CombatDamageMechanicsOutcome {
            monarch_transferred,
            current_monarch: self.monarch.current(),
            initiative_room_entered,
            current_initiative_holder: self.initiative.holder(),
        }
    }

    /// Marks `creature` as goaded by `goader` until `goader`'s next turn (CR 701.15).
    pub fn goad_creature(&mut self, creature: ObjectId, goader: PlayerId) {
        self.goad.goad_creature(creature, goader);
    }

    /// Returns `true` when `creature` must attack this combat if able due to Goad (CR 701.15b).
    #[must_use]
    pub fn must_attack_this_combat(&self, creature: ObjectId) -> bool {
        self.goad.is_goaded(creature)
    }

    /// Returns legal attacking opponent targets for `creature` honoring CR 701.15b.
    #[must_use]
    pub fn legal_attack_targets_for(
        &self,
        creature: ObjectId,
        alive_opponents: &[PlayerId],
    ) -> Vec<PlayerId> {
        self.goad.legal_attack_targets(creature, alive_opponents)
    }

    /// Validates an attack declaration for a potentially goaded creature (CR 701.15b).
    pub fn validate_goaded_attack_target(
        &self,
        creature: ObjectId,
        chosen_defender: PlayerId,
        alive_opponents: &[PlayerId],
    ) -> Result<(), String> {
        let legal = self.legal_attack_targets_for(creature, alive_opponents);
        if legal.contains(&chosen_defender) {
            Ok(())
        } else {
            Err(format!(
                "goaded creature {creature} cannot attack {chosen_defender}; legal targets: {legal:?}"
            ))
        }
    }

    /// Enters a Saga using CR 714.3 / CR 702.155 Read Ahead, skipping chapters before
    /// `initial_chapter` and storing the active [`SagaState`].
    pub fn register_saga_read_ahead(
        &mut self,
        object_id: ObjectId,
        controller: PlayerId,
        chapter_count: u32,
        chapter_labels: impl IntoIterator<Item = (u32, impl Into<String>)>,
        initial_chapter: u32,
    ) -> Result<ReadAheadEntryOutcome, SagaError> {
        let mut saga = SagaState::new(chapter_count, chapter_labels);
        let outcome = saga.enter_with_read_ahead(object_id, controller, initial_chapter)?;
        let _ = self.sagas.insert(object_id, saga);
        Ok(outcome)
    }

    /// Advances all Sagas controlled by `controller` at the start of `controller`'s
    /// precombat main phase (CR 714.3b).
    pub fn advance_sagas_precombat_main(
        &mut self,
        controller: PlayerId,
        saga_controllers: &BTreeMap<ObjectId, PlayerId>,
    ) -> Vec<SagaChapterTrigger> {
        let mut triggers = Vec::new();
        for (&object_id, saga) in &mut self.sagas {
            if saga_controllers.get(&object_id).copied() == Some(controller) {
                triggers.extend(saga.advance_on_precombat_main(
                    object_id,
                    controller,
                    Phase::PrecombatMain,
                ));
            }
        }
        triggers
    }

    /// Marks the final chapter of `object_id` as having left the stack (CR 714.4).
    /// Returns `true` if the Saga was tracked.
    pub fn resolve_saga_final_chapter(&mut self, object_id: ObjectId) -> bool {
        if let Some(saga) = self.sagas.get_mut(&object_id) {
            saga.mark_final_chapter_resolved();
            true
        } else {
            false
        }
    }

    /// Collects CR 704.5s / CR 714.4 sacrifice SBAs for all tracked finished Sagas.
    #[must_use]
    pub fn check_finished_sagas(
        &self,
        saga_controllers: &BTreeMap<ObjectId, PlayerId>,
    ) -> Vec<SagaSacrificeSba> {
        let items = self.sagas.iter().filter_map(|(&object_id, saga)| {
            let controller = saga_controllers.get(&object_id).copied()?;
            Some((object_id, controller, saga))
        });
        check_saga_sacrifice_sbas(items)
    }

    /// Performs CR 724.4 Monarch, Initiative, and Goad cleanup when `departed` leaves the pod.
    pub fn on_player_left_game(&mut self, departed: PlayerId, next_active: Option<PlayerId>) {
        self.monarch.on_player_left_game(departed, next_active);
        self.initiative.on_player_left_game(departed, next_active);
        self.goad.on_player_left_game(departed);
    }

    /// Executes `op` guarded by [`RollbackJournal`]: commits on `Ok`, or restores the exact
    /// pre-attempt [`GameState`], PRNG cursor, and object ID cursor on `Err`.
    pub fn execute_with_rollback<T, E, F>(
        &mut self,
        state: &mut GameState,
        rng_state: u64,
        next_object_id: u64,
        op: F,
    ) -> Result<T, RollbackAttemptError<E>>
    where
        F: FnOnce(&mut GameState) -> Result<T, E>,
    {
        let _cp_id = self
            .rollback_journal
            .begin(state, rng_state, next_object_id);
        match op(state) {
            Ok(val) => {
                let _ = self.rollback_journal.commit();
                Ok(val)
            }
            Err(source) => {
                let (restored_rng, restored_obj) = self.rollback_journal.rollback_last(state)?;
                Err(RollbackAttemptError::RolledBack {
                    source,
                    rng_state: restored_rng,
                    next_object_id: restored_obj,
                })
            }
        }
    }

    /// Computes a deterministic 64-bit digest over this mechanics ledger using `ef_core`.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let encoded = serde_json::to_vec(self).unwrap_or_default();
        ef_core::digest::fnv1a_64(&encoded)
    }
}
