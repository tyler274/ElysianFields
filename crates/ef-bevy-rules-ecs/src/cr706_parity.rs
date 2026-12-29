//! Live Bevy `World` parity bridge for CR 706 die rolls, choice-amount queues,
//! mana auto-payment policy, CR 730 day/night state, attacking objects, win flags,
//! emblem counts, and Undercity dungeon rooms against `ef-mtg-rules`.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_mtg_rules::commander::RulesUndercityRoom;
use ef_mtg_rules::ids::{ObjectId, PlayerId};
use ef_mtg_rules::mana::ManaAutoPaymentPolicy;
use ef_mtg_rules::random_and_choices::{ChoiceAmountQueue, DayNightState, DieRollQueue};
use ef_mtg_rules::state::GameState;
use serde::{Deserialize, Serialize};

/// Bevy `Resource` mirroring [`DieRollQueue`] from `ef-mtg-rules`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct DieRollQueueResource(pub DieRollQueue);

/// Bevy `Resource` mirroring [`ChoiceAmountQueue`] from `ef-mtg-rules`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct ChoiceAmountQueueResource(pub ChoiceAmountQueue);

/// Bevy `Resource` mirroring [`ManaAutoPaymentPolicy`] from `ef-mtg-rules`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct ManaAutoPaymentPolicyResource(pub ManaAutoPaymentPolicy);

/// Bevy `Resource` mirroring CR 730 [`DayNightState`] from `ef-mtg-rules`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct DayNightStateResource(pub DayNightState);

/// Bevy `Resource` tracking object IDs currently marked as attacking.
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct AttackingObjectsResource(pub BTreeSet<ObjectId>);

/// Bevy `Resource` tracking players recorded as winning the game (CR 104.2).
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct WonPlayersResource(pub BTreeSet<PlayerId>);

/// Bevy `Resource` tracking command-zone emblem counts per player (CR 114).
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct EmblemCountsResource(pub BTreeMap<PlayerId, usize>);

/// Bevy `Resource` tracking current Undercity dungeon room per player (CR 725).
#[derive(Debug, Clone, PartialEq, Eq, Default, Resource, Serialize, Deserialize)]
pub struct DungeonRoomsResource(pub BTreeMap<PlayerId, RulesUndercityRoom>);

/// Inserts default CR 706 / query parity resources into `world` idempotently.
pub fn insert_cr706_parity_resources(world: &mut World) {
    let _ = world.init_resource::<DieRollQueueResource>();
    let _ = world.init_resource::<ChoiceAmountQueueResource>();
    let _ = world.init_resource::<ManaAutoPaymentPolicyResource>();
    let _ = world.init_resource::<DayNightStateResource>();
    let _ = world.init_resource::<AttackingObjectsResource>();
    let _ = world.init_resource::<WonPlayersResource>();
    let _ = world.init_resource::<EmblemCountsResource>();
    let _ = world.init_resource::<DungeonRoomsResource>();
}

/// Synchronizes all CR 706 queues, mana auto-payment policy, and read-only query
/// mirrors into `world` directly from the authoritative [`GameState`].
pub fn sync_cr706_state_from_game(world: &mut World, game: &GameState) {
    insert_cr706_parity_resources(world);

    *world.resource_mut::<DieRollQueueResource>() = DieRollQueueResource(game.die_rolls.clone());
    *world.resource_mut::<ChoiceAmountQueueResource>() =
        ChoiceAmountQueueResource(game.choice_amounts.clone());
    *world.resource_mut::<ManaAutoPaymentPolicyResource>() =
        ManaAutoPaymentPolicyResource(game.mana_auto_payment_policy());
    *world.resource_mut::<DayNightStateResource>() = DayNightStateResource(game.day_night_state());
    *world.resource_mut::<AttackingObjectsResource>() =
        AttackingObjectsResource(game.attacking_objects.clone());
    *world.resource_mut::<WonPlayersResource>() = WonPlayersResource(game.won_players.clone());

    let mut emblems = BTreeMap::new();
    let mut rooms = BTreeMap::new();
    for &pid in game.players.keys() {
        let count = game.emblem_count(pid);
        if count > 0 {
            let _ = emblems.insert(pid, count);
        }
        if let Some(room) = game.current_dungeon_room(pid) {
            let _ = rooms.insert(pid, room);
        }
    }
    *world.resource_mut::<EmblemCountsResource>() = EmblemCountsResource(emblems);
    *world.resource_mut::<DungeonRoomsResource>() = DungeonRoomsResource(rooms);
}

/// Compares all CR 706 / query ECS resources in `world` against `game`, returning
/// human-readable mismatch diagnostics (empty `Vec` means exact parity).
#[must_use]
pub fn diff_cr706_ecs_parity(
    world: &World,
    game: &GameState,
    players: &[PlayerId],
    objects: &[ObjectId],
) -> Vec<String> {
    let mut diffs = Vec::new();

    match world.get_resource::<DieRollQueueResource>() {
        Some(res) => {
            if res.0 != game.die_rolls {
                diffs.push(format!(
                    "die_rolls mismatch: ecs_queued={} rolls={} vs game_queued={} rolls={}",
                    res.0.queued_len(),
                    res.0.rolls_made(),
                    game.die_rolls.queued_len(),
                    game.die_rolls.rolls_made()
                ));
            }
        }
        None => diffs.push("missing DieRollQueueResource".to_owned()),
    }

    match world.get_resource::<ChoiceAmountQueueResource>() {
        Some(res) => {
            if res.0 != game.choice_amounts {
                diffs.push(format!(
                    "choice_amounts mismatch: ecs_queued={} consumed={} vs game_queued={} consumed={}",
                    res.0.queued_len(),
                    res.0.choices_consumed(),
                    game.choice_amounts.queued_len(),
                    game.choice_amounts.choices_consumed()
                ));
            }
        }
        None => diffs.push("missing ChoiceAmountQueueResource".to_owned()),
    }

    match world.get_resource::<ManaAutoPaymentPolicyResource>() {
        Some(res) => {
            if res.0 != game.mana_auto_payment_policy() {
                diffs.push(format!(
                    "mana_auto_payment mismatch: ecs={:?} vs game={:?}",
                    res.0,
                    game.mana_auto_payment_policy()
                ));
            }
        }
        None => diffs.push("missing ManaAutoPaymentPolicyResource".to_owned()),
    }

    match world.get_resource::<DayNightStateResource>() {
        Some(res) => {
            if res.0 != game.day_night_state() {
                diffs.push(format!(
                    "day_night mismatch: ecs={:?} vs game={:?}",
                    res.0,
                    game.day_night_state()
                ));
            }
        }
        None => diffs.push("missing DayNightStateResource".to_owned()),
    }

    let attacking = world.get_resource::<AttackingObjectsResource>();
    for &oid in objects {
        let ecs_atk = attacking.is_some_and(|r| r.0.contains(&oid));
        let game_atk = game.is_attacking(oid);
        if ecs_atk != game_atk {
            diffs.push(format!(
                "is_attacking({oid}) mismatch: ecs={ecs_atk} vs game={game_atk}"
            ));
        }
    }

    let won = world.get_resource::<WonPlayersResource>();
    let emblems = world.get_resource::<EmblemCountsResource>();
    let rooms = world.get_resource::<DungeonRoomsResource>();
    for &pid in players {
        let ecs_won = won.is_some_and(|r| r.0.contains(&pid));
        let game_won = game.has_won_game(pid);
        if ecs_won != game_won {
            diffs.push(format!(
                "has_won_game({pid}) mismatch: ecs={ecs_won} vs game={game_won}"
            ));
        }
        let ecs_emblems = emblems.and_then(|r| r.0.get(&pid).copied()).unwrap_or(0);
        let game_emblems = game.emblem_count(pid);
        if ecs_emblems != game_emblems {
            diffs.push(format!(
                "emblem_count({pid}) mismatch: ecs={ecs_emblems} vs game={game_emblems}"
            ));
        }
        let ecs_room = rooms.and_then(|r| r.0.get(&pid).copied());
        let game_room = game.current_dungeon_room(pid);
        if ecs_room != game_room {
            diffs.push(format!(
                "current_dungeon_room({pid}) mismatch: ecs={ecs_room:?} vs game={game_room:?}"
            ));
        }
    }

    diffs
}
