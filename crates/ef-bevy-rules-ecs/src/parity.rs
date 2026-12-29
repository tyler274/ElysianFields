#![forbid(unsafe_code)]
//! Differential parity snapshot comparing `ef-bevy-rules-ecs` against `ef-mtg-rules::GameState`.

use std::collections::BTreeMap;

use bevy::prelude::*;
use ef_mtg_rules::combat::ExtendedCombatOutcome;
use ef_mtg_rules::{
    CombatDamageEvent, CommanderStatus, CommanderTracker, GameState, ObjectId, Phase, PlayerId,
    PlayerState, PlayerStatus,
};
use serde::{Deserialize, Serialize};

use crate::components::{
    CommanderDamageLedger, DamageMarked, Eliminated, ExternalObjectId, LifeTotal, PlayerSeat,
    PoisonCounters,
};
use crate::turn::{PriorityState, TurnOrderResource};

/// Canonicalized parity projection extracted from either an ECS `World` or `ef_mtg_rules::GameState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesParitySnapshot {
    /// Current turn number.
    pub turn_number: u32,
    /// Current CR 500-514 step/phase (`None` if game over).
    pub phase: Option<Phase>,
    /// Current active player ID.
    pub active_player: PlayerId,
    /// Current priority holder.
    pub priority_holder: Option<PlayerId>,
    /// Consecutive pass count.
    pub consecutive_passes: usize,
    /// Per-player `(life, poison, eliminated)` sorted deterministically by [`PlayerId`].
    pub players: BTreeMap<PlayerId, (i32, u32, bool)>,
}

/// Projects an ECS [`World`] into a [`RulesParitySnapshot`].
#[must_use]
pub fn snapshot_from_ecs_world(world: &mut World) -> RulesParitySnapshot {
    let turn = world.resource::<TurnOrderResource>().clone();
    let prio = world.resource::<PriorityState>().clone();
    let mut players = BTreeMap::new();
    {
        let mut q = world.query::<(
            &PlayerSeat,
            &LifeTotal,
            &PoisonCounters,
            Option<&Eliminated>,
        )>();
        for (seat, life, poison, elim) in q.iter(world) {
            let _ = players.insert(seat.player_id, (life.0, poison.0, elim.is_some()));
        }
    }
    RulesParitySnapshot {
        turn_number: turn.turn_number(),
        phase: turn.current_step.to_rules_phase(),
        active_player: turn.active_player(),
        priority_holder: prio.holder,
        consecutive_passes: prio.consecutive_passes,
        players,
    }
}

/// Projects an [`ef_mtg_rules::GameState`] into a [`RulesParitySnapshot`].
#[must_use]
pub fn snapshot_from_mtg_rules(state: &GameState) -> RulesParitySnapshot {
    let mut players = BTreeMap::new();
    for (&pid, pstate) in &state.players {
        let elim = !matches!(pstate.status, PlayerStatus::Active);
        let _ = players.insert(pid, (pstate.life, pstate.poison_counters, elim));
    }
    let active_count = players.values().filter(|(_, _, elim)| !*elim).count();
    RulesParitySnapshot {
        turn_number: state.turn_order.turn_number(),
        phase: if active_count <= 1 {
            None
        } else {
            Some(state.phase)
        },
        active_player: state.turn_order.active_player(),
        priority_holder: state.priority.holder(),
        consecutive_passes: state.priority.consecutive_passes(),
        players,
    }
}

/// Returns human-readable divergence descriptions (empty vector means `0` divergence).
#[must_use]
pub fn diff_parity_snapshots(
    ecs: &RulesParitySnapshot,
    oracle: &RulesParitySnapshot,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if ecs.turn_number != oracle.turn_number {
        diffs.push(format!(
            "turn_number mismatch: ecs={} oracle={}",
            ecs.turn_number, oracle.turn_number
        ));
    }
    if ecs.phase != oracle.phase {
        diffs.push(format!(
            "phase mismatch: ecs={:?} oracle={:?}",
            ecs.phase, oracle.phase
        ));
    }
    if ecs.active_player != oracle.active_player {
        diffs.push(format!(
            "active_player mismatch: ecs={} oracle={}",
            ecs.active_player, oracle.active_player
        ));
    }
    if ecs.priority_holder != oracle.priority_holder {
        diffs.push(format!(
            "priority_holder mismatch: ecs={:?} oracle={:?}",
            ecs.priority_holder, oracle.priority_holder
        ));
    }
    if ecs.consecutive_passes != oracle.consecutive_passes {
        diffs.push(format!(
            "consecutive_passes mismatch: ecs={} oracle={}",
            ecs.consecutive_passes, oracle.consecutive_passes
        ));
    }
    if ecs.players != oracle.players {
        diffs.push(format!(
            "players mismatch: ecs={:?} oracle={:?}",
            ecs.players, oracle.players
        ));
    }
    diffs
}

/// Canonicalized combat damage parity projection comparing Bevy ECS against `ef-mtg-rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatParityProjection {
    /// Per-player life totals sorted deterministically by [`PlayerId`].
    pub players_life: BTreeMap<PlayerId, i32>,
    /// Marked damage per object ID sorted deterministically by [`ObjectId`].
    pub marked_damage: BTreeMap<ObjectId, u32>,
    /// Cumulative commander combat damage keyed by `(defending_player, commander_object_id)`.
    pub commander_damage: BTreeMap<(PlayerId, ObjectId), u32>,
    /// Whether the first-strike combat damage sub-step ran.
    pub first_strike_step_ran: bool,
    /// Whether the regular combat damage sub-step ran.
    pub regular_step_ran: bool,
    /// Sorted list of creatures destroyed by combat damage.
    pub creatures_to_destroy: Vec<ObjectId>,
}

/// Replays a `ef_mtg_rules::combat::CombatDamageEvent` stream directly onto a live Bevy [`World`]
/// and returns the resulting [`CombatParityProjection`] read back from ECS components.
#[must_use]
pub fn apply_combat_events_to_ecs_world(
    world: &mut World,
    events: &[CombatDamageEvent],
    first_strike_step_ran: bool,
    regular_step_ran: bool,
    creatures_to_destroy: &[ObjectId],
) -> CombatParityProjection {
    let mut player_entities = BTreeMap::new();
    {
        let mut q = world.query::<(Entity, &PlayerSeat)>();
        for (entity, seat) in q.iter(world) {
            let _ = player_entities.insert(seat.player_id, entity);
        }
    }
    let mut object_entities = BTreeMap::new();
    {
        let mut q = world.query::<(Entity, &ExternalObjectId)>();
        for (entity, ext) in q.iter(world) {
            let _ = object_entities.insert(ext.0, entity);
        }
    }

    for event in events {
        match *event {
            CombatDamageEvent::DealtToPlayer {
                source,
                target,
                amount,
                commander_status,
                ..
            } => {
                if let Some(&entity) = player_entities.get(&target) {
                    if let Some(mut life) = world.get_mut::<LifeTotal>(entity) {
                        let loss = i32::try_from(amount).unwrap_or(i32::MAX);
                        life.0 = life.0.saturating_sub(loss);
                    }
                    if commander_status == CommanderStatus::Commander {
                        if let Some(mut ledger) = world.get_mut::<CommanderDamageLedger>(entity) {
                            let _ = ledger.record(source, amount);
                        } else {
                            let mut ledger = CommanderDamageLedger::default();
                            let _ = ledger.record(source, amount);
                            let _ = world.entity_mut(entity).insert(ledger);
                        }
                    }
                }
            }
            CombatDamageEvent::LifeGained { player, amount, .. } => {
                if let Some(&entity) = player_entities.get(&player)
                    && let Some(mut life) = world.get_mut::<LifeTotal>(entity)
                {
                    let gain = i32::try_from(amount).unwrap_or(i32::MAX);
                    life.0 = life.0.saturating_add(gain);
                }
            }
            CombatDamageEvent::DealtToCreature { target, amount, .. } => {
                if let Some(&entity) = object_entities.get(&target)
                    && let Some(mut dmg) = world.get_mut::<DamageMarked>(entity)
                {
                    dmg.0 = dmg.0.saturating_add(amount);
                }
            }
        }
    }

    let mut players_life = BTreeMap::new();
    let mut commander_damage = BTreeMap::new();
    {
        let mut q = world.query::<(&PlayerSeat, &LifeTotal, Option<&CommanderDamageLedger>)>();
        for (seat, life, ledger) in q.iter(world) {
            let _ = players_life.insert(seat.player_id, life.0);
            if let Some(ledger) = ledger {
                for (&cmd_id, &dmg) in &ledger.by_commander {
                    let _ = commander_damage.insert((seat.player_id, cmd_id), dmg);
                }
            }
        }
    }
    let mut marked_damage = BTreeMap::new();
    {
        let mut q = world.query::<(&ExternalObjectId, &DamageMarked)>();
        for (ext, dmg) in q.iter(world) {
            let _ = marked_damage.insert(ext.0, dmg.0);
        }
    }

    let mut destroyed = creatures_to_destroy.to_vec();
    destroyed.sort_unstable();
    destroyed.dedup();

    CombatParityProjection {
        players_life,
        marked_damage,
        commander_damage,
        first_strike_step_ran,
        regular_step_ran,
        creatures_to_destroy: destroyed,
    }
}

/// Projects an `ef-mtg-rules` post-combat state into a [`CombatParityProjection`].
#[must_use]
pub fn project_oracle_combat_parity(
    outcome: &ExtendedCombatOutcome,
    players: &BTreeMap<PlayerId, PlayerState>,
    marked_damage: BTreeMap<ObjectId, u32>,
    commander_tracker: &CommanderTracker,
) -> CombatParityProjection {
    let players_life = players.iter().map(|(&pid, ps)| (pid, ps.life)).collect();
    let mut destroyed = outcome.summary.creatures_to_destroy.clone();
    destroyed.sort_unstable();
    destroyed.dedup();
    CombatParityProjection {
        players_life,
        marked_damage,
        commander_damage: commander_tracker.combat_damage.clone(),
        first_strike_step_ran: outcome.first_strike_step_ran,
        regular_step_ran: outcome.regular_step_ran,
        creatures_to_destroy: destroyed,
    }
}

/// Returns human-readable divergence descriptions between ECS and `ef-mtg-rules` combat projections.
#[must_use]
pub fn diff_combat_parity(
    ecs: &CombatParityProjection,
    oracle: &CombatParityProjection,
) -> Vec<String> {
    let mut diffs = Vec::new();
    if ecs.players_life != oracle.players_life {
        diffs.push(format!(
            "players_life mismatch: ecs={:?} oracle={:?}",
            ecs.players_life, oracle.players_life
        ));
    }
    if ecs.marked_damage != oracle.marked_damage {
        diffs.push(format!(
            "marked_damage mismatch: ecs={:?} oracle={:?}",
            ecs.marked_damage, oracle.marked_damage
        ));
    }
    if ecs.commander_damage != oracle.commander_damage {
        diffs.push(format!(
            "commander_damage mismatch: ecs={:?} oracle={:?}",
            ecs.commander_damage, oracle.commander_damage
        ));
    }
    if ecs.first_strike_step_ran != oracle.first_strike_step_ran {
        diffs.push(format!(
            "first_strike_step_ran mismatch: ecs={} oracle={}",
            ecs.first_strike_step_ran, oracle.first_strike_step_ran
        ));
    }
    if ecs.regular_step_ran != oracle.regular_step_ran {
        diffs.push(format!(
            "regular_step_ran mismatch: ecs={} oracle={}",
            ecs.regular_step_ran, oracle.regular_step_ran
        ));
    }
    if ecs.creatures_to_destroy != oracle.creatures_to_destroy {
        diffs.push(format!(
            "creatures_to_destroy mismatch: ecs={:?} oracle={:?}",
            ecs.creatures_to_destroy, oracle.creatures_to_destroy
        ));
    }
    diffs
}
