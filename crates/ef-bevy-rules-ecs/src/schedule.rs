#![forbid(unsafe_code)]
//! Dedicated single-threaded [`RulesSchedule`] implementing the exact 7-stage MTG rules loop:
//!
//! 1. `ValidateAction` (CR 601.2 / 728 staging + rollback on illegal cast)
//! 2. `ApplyReplacements` (CR 614)
//! 3. `CommitAction` (atomic mutations + Bevy `Observer` events)
//! 4. `EvaluateLayers` (CR 613.1-613.11 via `ef-layer-dependency-solver`)
//! 5. `StateBasedActionsLoop` (CR 704.5 fixed-point re-running layers until quiescent)
//! 6. `FlushApnapTriggers` (CR 603.3 APNAP trigger ordering onto stack)
//! 7. `UpdatePriorityAndAutoPass` (CR 117 + Arena Smart Auto-Pass policy)

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::schedule::{ScheduleLabel, SingleThreadedExecutor};
use bevy::prelude::*;
use bevy::state::state::NextState;
use ef_mtg_rules::{
    CardDefId, CommanderStatus, DestroyReason, FormatRules, GameState, LegendEntry,
    LibraryDrawState, LossReason, LoyaltyActivationContext, ManaCost, ManaUnit, ObjectId,
    PermanentState, Phase, PlayerId, PlayerStatus, PriorityOutcome, ReplacementEffect,
    ReplacementEvent, ReplacementKind, ReplacementOutcome, ReplacementState, SbaAction, TapState,
    ZoneContents, ZoneId, ZoneKind, apply_commander_hand_or_library_replacement, apply_replacement,
    check_planeswalker_zero_loyalty_sbas, check_saga_sacrifice_sbas,
};

use crate::actions::{
    ActionAuditEntry, ActionAuditLog, ActionQueue, LegendRuleChoices, ReplacementRegistry,
    ReplacementRule, RulesAction, StagedAction, StagingRollbackSnapshot,
};
use crate::components::{
    AttachedTo, CommanderDamageLedger, CommanderOf, CommanderTax, Controller, Counters,
    DamageMarked, DfcComponent, EffectiveCharacteristics, Eliminated, ExternalObjectId,
    IdentityAllocator, InZone, LifeTotal, ManaPoolComponent, MtgObjectEntity, ObjectIdentity,
    Owner, PendingTriggerData, PendingTriggerEntity, PlaneswalkerComponent, PlayerSeat,
    PoisonCounters, PrintedCharacteristics, SagaComponent, StackEntryData, StackKind,
    SummoningSick, Tapped, Timestamp, TokenEntity, ZoneEntity, ZoneOrder,
    apply_dfc_face_to_printed,
};
use crate::events::{
    CombatResolved, DamageDealt, LoyaltyActivated, PermanentTransformed, PhaseChanged,
    SagaChapterTriggered, SbaApplied, SbaKind, SpellCast, TriggerFlushed, ZoneChanged,
};
use crate::layers::{evaluate_ecs_layers, evaluate_layers_system};
use crate::swarm::{
    BatchedTriggerQueue, SwarmRulesStats, TokenSwarmBucketLink, TokenSwarmRegistry,
    refresh_swarm_rules_stats,
};
use crate::turn::{PriorityState, SmartAutoPassPolicy, TurnOrderResource, TurnPhase, TurnStep};

/// Hard safety limit on CR 704.5 fixed-point iterations inside a single rules cycle.
pub const MAX_SBA_FIXED_POINT_ITERATIONS: usize = 32;

/// Dedicated single-threaded schedule label executing all authoritative rules systems.
#[derive(ScheduleLabel, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RulesSchedule;

/// Strictly ordered system sets inside [`RulesSchedule`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RulesSet {
    /// CR 601.2 / CR 728 staging and atomic rollback validation.
    ValidateAction,
    /// CR 614 replacement effect rewriting.
    ApplyReplacements,
    /// Atomic ECS mutation and Bevy `Observer` event dispatch.
    CommitAction,
    /// CR 613.1-613.11 continuous-effect evaluation via `ef-layer-dependency-solver`.
    EvaluateLayers,
    /// CR 704.5 fixed-point SBA loop re-running layers until quiescent.
    StateBasedActionsLoop,
    /// CR 603.3 APNAP ordering of pending triggers onto the LIFO stack.
    FlushApnapTriggers,
    /// CR 117 priority updates and Arena-style Smart Auto-Pass.
    UpdatePriorityAndAutoPass,
}

/// Builds and configures the single-threaded [`RulesSchedule`].
pub fn build_rules_schedule() -> Schedule {
    let mut schedule = Schedule::new(RulesSchedule);
    schedule.set_executor(SingleThreadedExecutor::new());
    let _ = schedule.configure_sets(
        (
            RulesSet::ValidateAction,
            RulesSet::ApplyReplacements,
            RulesSet::CommitAction,
            RulesSet::EvaluateLayers,
            RulesSet::StateBasedActionsLoop,
            RulesSet::FlushApnapTriggers,
            RulesSet::UpdatePriorityAndAutoPass,
        )
            .chain(),
    );
    let _ = schedule
        .add_systems(validate_action_system.in_set(RulesSet::ValidateAction))
        .add_systems(apply_replacements_system.in_set(RulesSet::ApplyReplacements))
        .add_systems(commit_action_system.in_set(RulesSet::CommitAction))
        .add_systems(evaluate_layers_system.in_set(RulesSet::EvaluateLayers))
        .add_systems(sba_fixed_point_loop_system.in_set(RulesSet::StateBasedActionsLoop))
        .add_systems(flush_apnap_triggers_system.in_set(RulesSet::FlushApnapTriggers))
        .add_systems(
            update_priority_and_autopass_system.in_set(RulesSet::UpdatePriorityAndAutoPass),
        );
    schedule
}

// ============================================================================
// Internal Lookup Helpers
// ============================================================================

/// Finds a [`PlayerSeat`] entity by [`PlayerId`].
#[must_use]
pub fn find_player_entity(world: &mut World, player_id: PlayerId) -> Option<Entity> {
    let mut q = world.query::<(Entity, &PlayerSeat)>();
    q.iter(world)
        .find(|(_, seat)| seat.player_id == player_id)
        .map(|(ent, _)| ent)
}

/// Finds a [`ZoneEntity`] by kind and optional owning player entity.
#[must_use]
pub fn find_zone_entity(
    world: &mut World,
    kind: ZoneKind,
    owner: Option<Entity>,
) -> Option<Entity> {
    let mut q = world.query::<(Entity, &ZoneEntity)>();
    q.iter(world)
        .find(|(_, z)| z.kind == kind && z.owner == owner)
        .map(|(ent, _)| ent)
}

/// Finds an [`MtgObjectEntity`] by its stable [`ExternalObjectId`].
#[must_use]
pub fn find_object_entity(world: &mut World, object_id: ObjectId) -> Option<Entity> {
    let mut q = world.query_filtered::<(Entity, &ExternalObjectId), With<MtgObjectEntity>>();
    q.iter(world)
        .find(|(_, ext)| ext.0 == object_id)
        .map(|(ent, _)| ent)
}

fn zone_kind_of(world: &World, zone_entity: Entity) -> ZoneKind {
    world
        .get::<ZoneEntity>(zone_entity)
        .map_or(ZoneKind::Exile, |z| z.kind)
}

fn next_zone_order(world: &mut World, zone_entity: Entity) -> u32 {
    let mut q = world.query_filtered::<(&InZone, &ZoneOrder), With<MtgObjectEntity>>();
    let max_order = q
        .iter(world)
        .filter(|(z, _)| z.0 == zone_entity)
        .map(|(_, ord)| ord.0)
        .max();
    max_order.map_or(0, |m| m.saturating_add(1))
}

/// Moves an object entity to `to_zone`, assigns a strictly fresh CR 400.7 [`ObjectIdentity`],
/// updates [`Timestamp`] and [`ZoneOrder`], and triggers [`ZoneChanged`].
pub fn move_object_to_zone_internal(
    world: &mut World,
    object: Entity,
    to_zone: Entity,
) -> Option<(ObjectIdentity, ObjectIdentity)> {
    let from_zone = world.get::<InZone>(object)?.0;
    let old_identity = *world.get::<ObjectIdentity>(object)?;
    let from_kind = zone_kind_of(world, from_zone);
    let to_kind = zone_kind_of(world, to_zone);

    let (new_identity, new_ts) = {
        let mut alloc = world.resource_mut::<IdentityAllocator>();
        (alloc.alloc_identity(), alloc.alloc_timestamp())
    };
    let order = next_zone_order(world, to_zone);

    if let Some(mut iz) = world.get_mut::<InZone>(object) {
        iz.0 = to_zone;
    }
    if let Some(mut oid) = world.get_mut::<ObjectIdentity>(object) {
        *oid = new_identity;
    }
    if let Some(mut ts) = world.get_mut::<Timestamp>(object) {
        *ts = new_ts;
    }
    if let Some(mut ord) = world.get_mut::<ZoneOrder>(object) {
        ord.0 = order;
    } else {
        let _ = world.entity_mut(object).insert(ZoneOrder(order));
    }

    // Clear battlefield-only status markers when leaving the battlefield (CR 400.7).
    if from_kind == ZoneKind::Battlefield && to_kind != ZoneKind::Battlefield {
        let _ = world
            .entity_mut(object)
            .remove::<(Tapped, SummoningSick, DamageMarked, AttachedTo)>();
    }
    // Entering battlefield as a creature applies summoning sickness unless haste is present.
    if to_kind == ZoneKind::Battlefield {
        let has_creature = world
            .get::<PrintedCharacteristics>(object)
            .is_some_and(|p| p.card_types.contains("Creature"));
        let has_haste = world
            .get::<PrintedCharacteristics>(object)
            .is_some_and(|p| p.abilities.contains("haste"));
        if has_creature && !has_haste {
            let _ = world.entity_mut(object).insert(SummoningSick);
        }
    }

    world.trigger(ZoneChanged {
        object,
        old_identity,
        new_identity,
        from_zone,
        from_kind,
        to_zone,
        to_kind,
    });

    Some((old_identity, new_identity))
}

fn capture_staging_snapshot(world: &mut World) -> StagingRollbackSnapshot {
    let mut mana_pools = BTreeMap::new();
    let mut life_totals = BTreeMap::new();
    let mut land_drops_used = BTreeMap::new();
    {
        let mut q = world.query::<(&PlayerSeat, &ManaPoolComponent, &LifeTotal)>();
        for (seat, pool, life) in q.iter(world) {
            let _ = mana_pools.insert(seat.player_id, pool.0);
            let _ = life_totals.insert(seat.player_id, life.0);
            let _ = land_drops_used.insert(seat.player_id, seat.land_drops_used);
        }
    }
    let mut commander_taxes = BTreeMap::new();
    {
        let mut q = world.query::<(&ExternalObjectId, &CommanderTax)>();
        for (ext, tax) in q.iter(world) {
            let _ = commander_taxes.insert(ext.0, tax.0);
        }
    }
    let step = world
        .get_resource::<TurnOrderResource>()
        .map_or(TurnStep::PrecombatMain, |t| t.current_step);
    let (priority_holder, consecutive_passes) = world
        .get_resource::<PriorityState>()
        .map_or((None, 0), |p| (p.holder, p.consecutive_passes));
    StagingRollbackSnapshot {
        mana_pools,
        life_totals,
        land_drops_used,
        commander_taxes,
        step,
        priority_holder,
        consecutive_passes,
    }
}

fn restore_staging_snapshot(world: &mut World, snap: &StagingRollbackSnapshot) {
    {
        let mut q = world.query::<(&mut PlayerSeat, &mut ManaPoolComponent, &mut LifeTotal)>();
        for (mut seat, mut pool, mut life) in q.iter_mut(world) {
            if let Some(saved_pool) = snap.mana_pools.get(&seat.player_id) {
                pool.0 = *saved_pool;
            }
            if let Some(&saved_life) = snap.life_totals.get(&seat.player_id) {
                life.0 = saved_life;
            }
            if let Some(&saved_drops) = snap.land_drops_used.get(&seat.player_id) {
                seat.land_drops_used = saved_drops;
            }
        }
    }
    {
        let mut q = world.query::<(&ExternalObjectId, &mut CommanderTax)>();
        for (ext, mut tax) in q.iter_mut(world) {
            if let Some(&saved_tax) = snap.commander_taxes.get(&ext.0) {
                tax.0 = saved_tax;
            }
        }
    }
    if let Some(mut turn) = world.get_resource_mut::<TurnOrderResource>() {
        turn.current_step = snap.step;
        turn.current_phase = snap.step.phase();
    }
    if let Some(mut prio) = world.get_resource_mut::<PriorityState>() {
        prio.holder = snap.priority_holder;
        prio.consecutive_passes = snap.consecutive_passes;
    }
}

fn effective_spell_cost(base: &ManaCost, commander_tax: Option<u32>) -> ManaCost {
    match commander_tax {
        Some(casts) if casts > 0 => {
            let extra = casts.saturating_mul(ef_mtg_rules::COMMANDER_TAX_PER_CAST);
            base.with_additional_generic(extra)
        }
        _ => base.clone(),
    }
}

fn stack_is_empty(world: &mut World) -> bool {
    let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
        return true;
    };
    let mut q = world.query_filtered::<&InZone, With<MtgObjectEntity>>();
    !q.iter(world).any(|iz| iz.0 == stack_zone)
}

/// Counts legal non-pass actions available to `player_id` (used by Arena Smart Auto-Pass).
#[must_use]
pub fn count_legal_actions(world: &mut World, player_id: PlayerId) -> usize {
    let Some(turn) = world.get_resource::<TurnOrderResource>().cloned() else {
        return 0;
    };
    if turn.current_step == TurnStep::GameOver {
        return 0;
    }
    let Some(player_ent) = find_player_entity(world, player_id) else {
        return 0;
    };
    if world.get::<Eliminated>(player_ent).is_some() {
        return 0;
    }
    let Some(seat) = world.get::<PlayerSeat>(player_ent).cloned() else {
        return 0;
    };
    let pool = world
        .get::<ManaPoolComponent>(player_ent)
        .map(|p| p.0)
        .unwrap_or_default();
    let is_active = turn.active_player() == player_id;
    let is_main = turn.current_step.is_main_phase();
    let empty_stack = stack_is_empty(world);
    let can_sorcery = is_active && is_main && empty_stack;

    let mut count = 0usize;
    let hand_zone = find_zone_entity(world, ZoneKind::Hand, Some(player_ent));
    let cmd_zone = find_zone_entity(world, ZoneKind::Command, Some(player_ent));
    let bf_zone = find_zone_entity(world, ZoneKind::Battlefield, None);

    // Check lands and spells in hand, commanders in command zone, and untapped mana sources.
    let mut q = world.query_filtered::<(
        &InZone,
        &Controller,
        &PrintedCharacteristics,
        Option<&Tapped>,
        Option<&CommanderTax>,
    ), With<MtgObjectEntity>>();
    for (in_zone, ctrl, printed, tapped, tax) in q.iter(world) {
        if hand_zone == Some(in_zone.0) {
            if printed.is_land() && can_sorcery && seat.land_drops_used < seat.land_drops_per_turn {
                count += 1;
            } else if !printed.is_land()
                && (printed.is_instant_speed() || can_sorcery)
                && let Some(ref cost) = printed.mana_cost
                && pool.clone().spend_cost(cost).is_ok()
            {
                count += 1;
            }
        } else if cmd_zone == Some(in_zone.0)
            && !printed.is_land()
            && (printed.is_instant_speed() || can_sorcery)
            && let Some(ref base_cost) = printed.mana_cost
        {
            let eff_cost = effective_spell_cost(base_cost, tax.map(|t| t.0));
            if pool.clone().spend_cost(&eff_cost).is_ok() {
                count += 1;
            }
        } else if bf_zone == Some(in_zone.0)
            && ctrl.0 == player_ent
            && tapped.is_none()
            && !printed.mana_production.is_empty()
        {
            count += 1;
        }
    }
    count
}

// ============================================================================
// Stage 1: ValidateAction (CR 601.2 / CR 728 staging + atomic rollback)
// ============================================================================

/// Drains one pending action from [`ActionQueue`], captures a pre-action snapshot,
/// validates CR 601.2 / CR 305 / CR 117 legality, and rolls back on failure.
pub fn validate_action_system(world: &mut World) {
    let Some(action) = world
        .get_resource_mut::<ActionQueue>()
        .and_then(|mut q| q.pop())
    else {
        if let Some(mut staged) = world.get_resource_mut::<StagedAction>() {
            *staged = StagedAction::default();
        }
        return;
    };

    let snapshot = capture_staging_snapshot(world);
    let validation = validate_single_action(world, &action);
    match validation {
        Ok(()) => {
            *world.resource_mut::<StagedAction>() = StagedAction {
                current: Some(action),
                rejected_reason: None,
                replacements_applied: 0,
                rollback_snapshot: Some(snapshot),
            };
        }
        Err((citation, reason)) => {
            // CR 728.1: Restore pre-action snapshot atomically so zero state leaks.
            restore_staging_snapshot(world, &snapshot);
            let mut audit = world.resource_mut::<ActionAuditLog>();
            audit.rollbacks = audit.rollbacks.saturating_add(1);
            audit.entries.push(ActionAuditEntry {
                accepted: false,
                action,
                citation: Some(citation.to_owned()),
                reason: Some(reason.clone()),
                replacements_applied: 0,
            });
            *world.resource_mut::<StagedAction>() = StagedAction {
                current: None,
                rejected_reason: Some(reason),
                replacements_applied: 0,
                rollback_snapshot: None,
            };
        }
    }
}

fn validate_single_action(
    world: &mut World,
    action: &RulesAction,
) -> Result<(), (&'static str, String)> {
    let turn = world.resource::<TurnOrderResource>().clone();
    let prio = world.resource::<PriorityState>().clone();

    if turn.current_step == TurnStep::GameOver {
        return Err(("CR 104.1", "game is already over".to_owned()));
    }

    match action {
        RulesAction::PlayLand { player, object_id } => {
            if prio.holder != Some(*player) {
                return Err(("CR 117.1a", "player does not hold priority".to_owned()));
            }
            if !turn.current_step.is_main_phase() || turn.active_player() != *player {
                return Err((
                    "CR 305.1",
                    "lands may only be played during your main phase".to_owned(),
                ));
            }
            if !stack_is_empty(world) {
                return Err(("CR 305.1", "stack must be empty to play a land".to_owned()));
            }
            let pe = find_player_entity(world, *player)
                .ok_or(("CR 102.1", format!("unknown player {player}")))?;
            if world.get::<Eliminated>(pe).is_some() {
                return Err(("CR 104.2", "eliminated player cannot act".to_owned()));
            }
            let seat = world.resource_ref::<TurnOrderResource>();
            let _ = seat;
            let pseat = world
                .get::<PlayerSeat>(pe)
                .cloned()
                .ok_or(("CR 102.1", "missing PlayerSeat component".to_owned()))?;
            if pseat.land_drops_used >= pseat.land_drops_per_turn {
                return Err(("CR 305.2", "land drop already used this turn".to_owned()));
            }
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 400.7", format!("unknown object {object_id}")))?;
            let hand_zone = find_zone_entity(world, ZoneKind::Hand, Some(pe))
                .ok_or(("CR 400.1", "missing hand zone".to_owned()))?;
            if world.get::<InZone>(oe).map(|z| z.0) != Some(hand_zone) {
                return Err(("CR 305.1", "land card is not in hand".to_owned()));
            }
            if !world
                .get::<PrintedCharacteristics>(oe)
                .is_some_and(PrintedCharacteristics::is_land)
            {
                return Err(("CR 305.1", "object is not a land card".to_owned()));
            }
            Ok(())
        }
        RulesAction::TapForMana {
            player,
            object_id,
            color,
        } => {
            let pe = find_player_entity(world, *player)
                .ok_or(("CR 102.1", format!("unknown player {player}")))?;
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 400.7", format!("unknown object {object_id}")))?;
            let bf = find_zone_entity(world, ZoneKind::Battlefield, None)
                .ok_or(("CR 400.1", "missing battlefield".to_owned()))?;
            if world.get::<InZone>(oe).map(|z| z.0) != Some(bf) {
                return Err(("CR 605.3", "mana source is not on battlefield".to_owned()));
            }
            if world.get::<Controller>(oe).map(|c| c.0) != Some(pe) {
                return Err(("CR 605.3", "player does not control mana source".to_owned()));
            }
            if world.get::<Tapped>(oe).is_some() {
                return Err(("CR 605.3", "mana source is already tapped".to_owned()));
            }
            let can_produce = world
                .get::<PrintedCharacteristics>(oe)
                .is_some_and(|p| p.mana_production.contains(color));
            if !can_produce {
                return Err((
                    "CR 605.1",
                    format!("permanent cannot produce {color:?} mana"),
                ));
            }
            Ok(())
        }
        RulesAction::CastSpell {
            player,
            object_id,
            from_command_zone,
            ..
        } => {
            if prio.holder != Some(*player) {
                return Err(("CR 117.1a", "player does not hold priority".to_owned()));
            }
            let pe = find_player_entity(world, *player)
                .ok_or(("CR 102.1", format!("unknown player {player}")))?;
            if world.get::<Eliminated>(pe).is_some() {
                return Err(("CR 104.2", "eliminated player cannot cast".to_owned()));
            }
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 601.2", format!("unknown spell object {object_id}")))?;
            let required_zone = if *from_command_zone {
                find_zone_entity(world, ZoneKind::Command, Some(pe))
            } else {
                find_zone_entity(world, ZoneKind::Hand, Some(pe))
            };
            if world.get::<InZone>(oe).map(|z| z.0) != required_zone {
                return Err((
                    "CR 601.2a",
                    "spell is not in the expected source zone".to_owned(),
                ));
            }
            let printed = world.get::<PrintedCharacteristics>(oe).cloned().ok_or((
                "CR 601.2",
                "missing PrintedCharacteristics component".to_owned(),
            ))?;
            if printed.is_land() {
                return Err(("CR 305.1", "lands cannot be cast as spells".to_owned()));
            }
            let can_sorcery = turn.active_player() == *player
                && turn.current_step.is_main_phase()
                && stack_is_empty(world);
            if !printed.is_instant_speed() && !can_sorcery {
                return Err((
                    "CR 307.1",
                    "sorcery-speed spell cannot be cast now".to_owned(),
                ));
            }
            let base_cost = printed.mana_cost.unwrap_or_default();
            let tax = if *from_command_zone {
                world.get::<CommanderTax>(oe).map(|t| t.0)
            } else {
                None
            };
            let total_cost = effective_spell_cost(&base_cost, tax);
            let pool = world
                .get::<ManaPoolComponent>(pe)
                .map(|p| p.0)
                .unwrap_or_default();
            if pool.clone().spend_cost(&total_cost).is_err() {
                return Err((
                    "CR 601.2h",
                    format!("insufficient mana to pay cost {total_cost:?}"),
                ));
            }
            Ok(())
        }
        RulesAction::PassPriority { player } => {
            if prio.holder != Some(*player) {
                return Err(("CR 117.3d", "player does not hold priority".to_owned()));
            }
            Ok(())
        }
        RulesAction::DrawCard { player } | RulesAction::Concede { player } => {
            if find_player_entity(world, *player).is_none() {
                return Err(("CR 102.1", format!("unknown player {player}")));
            }
            Ok(())
        }
        RulesAction::DealDamage {
            target_player,
            target_permanent,
            ..
        } => {
            if let Some(pid) = target_player
                && find_player_entity(world, *pid).is_none()
            {
                return Err(("CR 120.1", format!("unknown target player {pid}")));
            }
            if let Some(oid) = target_permanent
                && find_object_entity(world, *oid).is_none()
            {
                return Err(("CR 120.1", format!("unknown target permanent {oid}")));
            }
            Ok(())
        }
        RulesAction::AddCounters { target, .. } => {
            if find_object_entity(world, *target).is_none() {
                return Err(("CR 122.1", format!("unknown target object {target}")));
            }
            Ok(())
        }
        RulesAction::Attach { attachment, target } => {
            if find_object_entity(world, *attachment).is_none()
                || find_object_entity(world, *target).is_none()
            {
                return Err(("CR 303.4", "attachment or target not found".to_owned()));
            }
            Ok(())
        }
        RulesAction::MoveZone { object_id, .. } => {
            if find_object_entity(world, *object_id).is_none() {
                return Err(("CR 400.7", format!("unknown object {object_id}")));
            }
            Ok(())
        }
        RulesAction::ActivateLoyalty {
            player,
            object_id,
            delta,
        } => {
            if prio.holder != Some(*player) {
                return Err(("CR 117.1a", "player does not hold priority".to_owned()));
            }
            let pe = find_player_entity(world, *player)
                .ok_or(("CR 102.1", format!("unknown player {player}")))?;
            if world.get::<Eliminated>(pe).is_some() {
                return Err((
                    "CR 104.2",
                    "eliminated player cannot activate loyalty abilities".to_owned(),
                ));
            }
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 400.7", format!("unknown planeswalker {object_id}")))?;
            let bf = find_zone_entity(world, ZoneKind::Battlefield, None)
                .ok_or(("CR 400.1", "missing battlefield".to_owned()))?;
            if world.get::<InZone>(oe).map(|z| z.0) != Some(bf) {
                return Err((
                    "CR 306.5d",
                    "planeswalker is not on the battlefield".to_owned(),
                ));
            }
            let Some(ctrl_ent) = world.get::<Controller>(oe).map(|c| c.0) else {
                return Err(("CR 306.5d", "planeswalker has no controller".to_owned()));
            };
            let Some(ctrl_pid) = world.get::<PlayerSeat>(ctrl_ent).map(|s| s.player_id) else {
                return Err(("CR 306.5d", "invalid planeswalker controller".to_owned()));
            };
            let Some(pw) = world.get::<PlaneswalkerComponent>(oe).map(|c| c.0.clone()) else {
                return Err(("CR 306.5", "object is not a planeswalker".to_owned()));
            };
            let phase = turn
                .current_step
                .to_rules_phase()
                .unwrap_or(Phase::Ending(ef_mtg_rules::EndingStep::Cleanup));
            let empty_stack = stack_is_empty(world);
            let ctx = LoyaltyActivationContext {
                object_id: *object_id,
                controller: ctrl_pid,
                actor: *player,
                active_player: turn.active_player(),
                phase,
                stack_empty: empty_stack,
            };
            if let Err(err) = pw.check_loyalty_activation(ctx, *delta) {
                return Err(("CR 306.5d", err.to_string()));
            }
            Ok(())
        }
        RulesAction::TransformPermanent { object_id } => {
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 712.18", format!("unknown object {object_id}")))?;
            let bf = find_zone_entity(world, ZoneKind::Battlefield, None)
                .ok_or(("CR 400.1", "missing battlefield".to_owned()))?;
            if world.get::<InZone>(oe).map(|z| z.0) != Some(bf) {
                return Err((
                    "CR 712.18",
                    "only permanents on the battlefield can transform".to_owned(),
                ));
            }
            if world.get::<DfcComponent>(oe).is_none() {
                return Err((
                    "CR 712.1",
                    "object is not a transforming double-faced permanent".to_owned(),
                ));
            }
            Ok(())
        }
        RulesAction::AdvanceSagaLore { object_id, .. } => {
            let oe = find_object_entity(world, *object_id)
                .ok_or(("CR 714.2b", format!("unknown Saga {object_id}")))?;
            let bf = find_zone_entity(world, ZoneKind::Battlefield, None)
                .ok_or(("CR 400.1", "missing battlefield".to_owned()))?;
            if world.get::<InZone>(oe).map(|z| z.0) != Some(bf) {
                return Err(("CR 714.2b", "Saga is not on the battlefield".to_owned()));
            }
            if world.get::<SagaComponent>(oe).is_none() {
                return Err(("CR 714.1", "object is not a Saga".to_owned()));
            }
            Ok(())
        }
        RulesAction::ResolveTopOfStack | RulesAction::AdvanceStep => Ok(()),
    }
}

// ============================================================================
// Stage 2: ApplyReplacements (CR 614)
// ============================================================================

/// Applies registered CR 614 replacement effects to the staged action before commit.
pub fn apply_replacements_system(world: &mut World) {
    let Some(mut action) = world
        .get_resource::<StagedAction>()
        .and_then(|s| s.current.clone())
    else {
        return;
    };

    let mut applied = 0u32;
    let mut rules = world
        .get_resource::<ReplacementRegistry>()
        .map(|r| r.rules.clone())
        .unwrap_or_default();
    let mut consumed_indices = Vec::new();

    match &mut action {
        RulesAction::DealDamage {
            target_player,
            amount,
            ..
        } => {
            for (idx, rule) in rules.iter().enumerate() {
                match rule {
                    ReplacementRule::MultiplyDamage {
                        factor,
                        target_player: filter_p,
                    } if filter_p.is_none() || *filter_p == *target_player => {
                        *amount = amount.saturating_mul(*factor);
                        applied = applied.saturating_add(1);
                    }
                    ReplacementRule::PreventDamage {
                        amount: prevent,
                        target_player: filter_p,
                        one_shot,
                    } if (filter_p.is_none() || *filter_p == *target_player) && *amount > 0 => {
                        *amount = amount.saturating_sub(*prevent);
                        applied = applied.saturating_add(1);
                        if *one_shot {
                            consumed_indices.push(idx);
                        }
                    }
                    _ => {}
                }
            }
        }
        RulesAction::MoveZone {
            object_id,
            to_zone,
            owner,
        } => {
            if let Some(oe) = find_object_entity(world, *object_id)
                && let Some(cmd_of) = world.get::<CommanderOf>(oe).copied()
            {
                let cmd_pid = world.get::<PlayerSeat>(cmd_of.0).map(|s| s.player_id);
                let from_kind = world
                    .get::<InZone>(oe)
                    .map_or(ZoneKind::Battlefield, |iz| zone_kind_of(world, iz.0));
                let event = ReplacementEvent::ZoneChange {
                    object_id: *object_id,
                    commander_status: CommanderStatus::Commander,
                    from: from_kind,
                    to: *to_zone,
                };
                match *to_zone {
                    ZoneKind::Graveyard | ZoneKind::Exile => {
                        let has_cmd_redirect = rules
                            .iter()
                            .any(|r| matches!(r, ReplacementRule::CommanderRedirectToCommandZone));
                        if has_cmd_redirect {
                            let mut effects = [ReplacementEffect {
                                id: 1,
                                source: *object_id,
                                target: *object_id,
                                kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
                                state: ReplacementState::Active,
                            }];
                            if let ReplacementOutcome::Replaced {
                                resulting_event: ReplacementEvent::ZoneChange { to, .. },
                                ..
                            } = apply_replacement(event, &mut effects)
                            {
                                *to_zone = to;
                                *owner = cmd_pid;
                                applied = applied.saturating_add(1);
                            }
                        }
                    }
                    ZoneKind::Hand | ZoneKind::Library => {
                        for (idx, rule) in rules.iter().enumerate() {
                            if let ReplacementRule::CommanderRedirectHandOrLibrary {
                                owner: filter_owner,
                                owner_opts_in,
                            } = rule
                                && (filter_owner.is_none() || *filter_owner == cmd_pid)
                                && let ReplacementOutcome::Replaced {
                                    resulting_event: ReplacementEvent::ZoneChange { to, .. },
                                    ..
                                } = apply_commander_hand_or_library_replacement(
                                    event,
                                    *owner_opts_in,
                                    idx as u64 + 1,
                                )
                            {
                                *to_zone = to;
                                *owner = cmd_pid;
                                applied = applied.saturating_add(1);
                                break;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    for idx in consumed_indices.into_iter().rev() {
        let _ = rules.remove(idx);
    }
    if let Some(mut reg) = world.get_resource_mut::<ReplacementRegistry>() {
        reg.rules = rules;
        reg.applications = reg.applications.saturating_add(u64::from(applied));
    }
    if let Some(mut staged) = world.get_resource_mut::<StagedAction>() {
        staged.current = Some(action);
        staged.replacements_applied = applied;
    }
}

// ============================================================================
// Stage 3: CommitAction (atomic mutations + Bevy Observer events)
// ============================================================================

/// Commits the validated & replacement-adjusted action and fires Bevy `Observer` events.
pub fn commit_action_system(world: &mut World) {
    let Some(staged) = world.get_resource_mut::<StagedAction>().map(|mut s| {
        let out = s.clone();
        *s = StagedAction::default();
        out
    }) else {
        return;
    };
    let Some(action) = staged.current else {
        return;
    };

    match &action {
        RulesAction::PlayLand { player, object_id } => {
            let Some(pe) = find_player_entity(world, *player) else {
                return;
            };
            let Some(oe) = find_object_entity(world, *object_id) else {
                return;
            };
            let Some(bf) = find_zone_entity(world, ZoneKind::Battlefield, None) else {
                return;
            };
            if let Some(mut seat) = world.get_mut::<PlayerSeat>(pe) {
                seat.land_drops_used = seat.land_drops_used.saturating_add(1);
            }
            let _ = move_object_to_zone_internal(world, oe, bf);
            world.resource_mut::<PriorityState>().record_action();
        }
        RulesAction::TapForMana {
            player,
            object_id,
            color,
        } => {
            let Some(pe) = find_player_entity(world, *player) else {
                return;
            };
            let Some(oe) = find_object_entity(world, *object_id) else {
                return;
            };
            let _ = world.entity_mut(oe).insert(Tapped);
            if let Some(mut pool) = world.get_mut::<ManaPoolComponent>(pe) {
                pool.0.add(ManaUnit::Colored(*color), 1);
            }
        }
        RulesAction::CastSpell {
            player,
            object_id,
            targets,
            from_command_zone,
        } => {
            let Some(pe) = find_player_entity(world, *player) else {
                return;
            };
            let Some(oe) = find_object_entity(world, *object_id) else {
                return;
            };
            let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
                return;
            };
            let Some(printed) = world.get::<PrintedCharacteristics>(oe).cloned() else {
                return;
            };
            let base_cost = printed.mana_cost.unwrap_or_default();
            let tax_opt = if *from_command_zone {
                world.get::<CommanderTax>(oe).map(|t| t.0)
            } else {
                None
            };
            let total_cost = effective_spell_cost(&base_cost, tax_opt);
            if let Some(mut pool) = world.get_mut::<ManaPoolComponent>(pe) {
                let _ = pool.0.spend_cost(&total_cost);
            }
            if *from_command_zone && let Some(mut tax) = world.get_mut::<CommanderTax>(oe) {
                tax.0 = tax.0.saturating_add(1);
            }
            let identity = move_object_to_zone_internal(world, oe, stack_zone)
                .map_or(ObjectIdentity(0), |(_, new_id)| new_id);
            let _ = world.entity_mut(oe).insert(StackEntryData {
                kind: StackKind::Spell,
                source: oe,
                controller_id: *player,
                label: printed.name,
                targets: targets.clone(),
                from_command_zone: *from_command_zone,
            });
            world.trigger(SpellCast {
                object: oe,
                identity,
                caster: pe,
                caster_id: *player,
                from_command_zone: *from_command_zone,
                targets: targets.clone(),
            });
            world.resource_mut::<PriorityState>().record_action();
        }
        RulesAction::PassPriority { .. } => {
            let apnap = world.resource::<TurnOrderResource>().apnap_order();
            let outcome = world.resource_mut::<PriorityState>().pass_priority(&apnap);
            if outcome == PriorityOutcome::ResolveTopOrAdvanceStep {
                if !stack_is_empty(world) {
                    resolve_top_of_stack(world);
                } else {
                    advance_turn_step(world);
                }
            }
        }
        RulesAction::DrawCard { player } => {
            draw_card_for_player(world, *player);
        }
        RulesAction::DealDamage {
            source,
            target_player,
            target_permanent,
            amount,
            is_combat,
            is_commander,
        } => {
            let source_ent = source.and_then(|oid| find_object_entity(world, oid));
            let tp_ent = target_player.and_then(|pid| find_player_entity(world, pid));
            let perm_ent = target_permanent.and_then(|oid| find_object_entity(world, oid));
            if let Some(pe) = tp_ent {
                if let Some(mut life) = world.get_mut::<LifeTotal>(pe) {
                    life.0 = life
                        .0
                        .saturating_sub(i32::try_from(*amount).unwrap_or(i32::MAX));
                }
                if *is_combat
                    && *is_commander
                    && let Some(cmd_oid) = source
                    && let Some(mut ledger) = world.get_mut::<CommanderDamageLedger>(pe)
                {
                    let _ = ledger.record(*cmd_oid, *amount);
                }
            }
            if let Some(oe) = perm_ent {
                let is_pw = world.get::<PlaneswalkerComponent>(oe).is_some();
                if is_pw {
                    // CR 306.8: Damage dealt to a planeswalker removes loyalty counters.
                    let new_loyalty = world
                        .get_mut::<PlaneswalkerComponent>(oe)
                        .map_or(0, |mut pw| pw.0.apply_damage(*amount));
                    set_named_counter(world, oe, "loyalty", new_loyalty);
                } else if let Some(mut dmg) = world.get_mut::<DamageMarked>(oe) {
                    dmg.0 = dmg.0.saturating_add(*amount);
                } else {
                    let _ = world.entity_mut(oe).insert(DamageMarked(*amount));
                }
            }
            world.trigger(DamageDealt {
                source: source_ent,
                target_player: tp_ent,
                target_permanent: perm_ent,
                amount: *amount,
                is_combat: *is_combat,
                is_commander: *is_commander,
            });
            if *is_combat {
                let turn_number = world.resource::<TurnOrderResource>().turn_number();
                world.trigger(CombatResolved {
                    turn_number,
                    attackers: source_ent.into_iter().collect(),
                    damage_events: 1,
                    total_player_damage: if tp_ent.is_some() { *amount } else { 0 },
                });
            }
        }
        RulesAction::AddCounters {
            target,
            kind,
            amount,
        } => {
            if let Some(oe) = find_object_entity(world, *target) {
                if let Some(mut counters) = world.get_mut::<Counters>(oe) {
                    counters.add(kind.clone(), *amount);
                } else {
                    let mut c = Counters::default();
                    c.add(kind.clone(), *amount);
                    let _ = world.entity_mut(oe).insert(c);
                }
            }
        }
        RulesAction::Attach { attachment, target } => {
            if let (Some(ae), Some(te)) = (
                find_object_entity(world, *attachment),
                find_object_entity(world, *target),
            ) {
                let _ = world.entity_mut(ae).insert(AttachedTo(te));
            }
        }
        RulesAction::MoveZone {
            object_id,
            to_zone,
            owner,
        } => {
            if let Some(oe) = find_object_entity(world, *object_id) {
                let zone_owner = if matches!(to_zone, ZoneKind::Battlefield | ZoneKind::Stack) {
                    None
                } else {
                    owner
                        .and_then(|pid| find_player_entity(world, pid))
                        .or_else(|| world.get::<Owner>(oe).map(|o| o.0))
                };
                if let Some(ze) = find_zone_entity(world, *to_zone, zone_owner) {
                    let _ = move_object_to_zone_internal(world, oe, ze);
                }
            }
        }
        RulesAction::ResolveTopOfStack => {
            resolve_top_of_stack(world);
        }
        RulesAction::AdvanceStep => {
            advance_turn_step(world);
        }
        RulesAction::ActivateLoyalty {
            player,
            object_id,
            delta,
        } => {
            let Some(oe) = find_object_entity(world, *object_id) else {
                return;
            };
            let turn = world.resource::<TurnOrderResource>().clone();
            let phase = turn
                .current_step
                .to_rules_phase()
                .unwrap_or(Phase::Ending(ef_mtg_rules::EndingStep::Cleanup));
            let empty_stack = stack_is_empty(world);
            let outcome = {
                let Some(ctrl_ent) = world.get::<Controller>(oe).map(|c| c.0) else {
                    return;
                };
                let Some(ctrl_pid) = world.get::<PlayerSeat>(ctrl_ent).map(|s| s.player_id) else {
                    return;
                };
                let Some(mut pw) = world.get_mut::<PlaneswalkerComponent>(oe) else {
                    return;
                };
                let ctx = LoyaltyActivationContext {
                    object_id: *object_id,
                    controller: ctrl_pid,
                    actor: *player,
                    active_player: turn.active_player(),
                    phase,
                    stack_empty: empty_stack,
                };
                pw.0.activate_loyalty(ctx, *delta)
            };
            if let Ok(outcome) = outcome {
                set_named_counter(world, oe, "loyalty", outcome.new_loyalty);
                world.trigger(LoyaltyActivated {
                    entity: oe,
                    controller_id: *player,
                    delta: outcome.delta,
                    previous_loyalty: outcome.previous_loyalty,
                    new_loyalty: outcome.new_loyalty,
                });
                world.resource_mut::<PriorityState>().record_action();
            }
        }
        RulesAction::TransformPermanent { object_id } => {
            let Some(oe) = find_object_entity(world, *object_id) else {
                return;
            };
            let Some(identity) = world.get::<ObjectIdentity>(oe).copied() else {
                return;
            };
            let transform_info = world.get_mut::<DfcComponent>(oe).map(|mut dfc| {
                let (from_face, to_face) = dfc.0.flip();
                let new_face = dfc.0.active_face().clone();
                let front_mv = dfc.0.effective_mana_value();
                (from_face, to_face, new_face, front_mv)
            });
            if let Some((from_face, to_face, new_face, front_mv)) = transform_info {
                if let Some(mut printed) = world.get_mut::<PrintedCharacteristics>(oe) {
                    // CR 712.18: Keep identity, counters, attachments, and tapped state intact;
                    // CR 712.8e: Back face keeps the front face's mana value.
                    apply_dfc_face_to_printed(&mut printed, &new_face, front_mv);
                }
                world.trigger(PermanentTransformed {
                    entity: oe,
                    identity,
                    from_face,
                    to_face,
                    new_name: new_face.name,
                });
            }
        }
        RulesAction::AdvanceSagaLore { object_id, amount } => {
            if let Some(oe) = find_object_entity(world, *object_id) {
                advance_saga_entity_lore(world, oe, *amount);
            }
        }
        RulesAction::Concede { player } => {
            if let Some(pe) = find_player_entity(world, *player) {
                eliminate_player(world, pe, *player, LossReason::Conceded);
            }
        }
    }

    world
        .resource_mut::<ActionAuditLog>()
        .entries
        .push(ActionAuditEntry {
            accepted: true,
            action,
            citation: None,
            reason: None,
            replacements_applied: staged.replacements_applied,
        });
}

fn draw_card_for_player(world: &mut World, player: PlayerId) {
    let Some(pe) = find_player_entity(world, player) else {
        return;
    };
    let (Some(lib_zone), Some(hand_zone)) = (
        find_zone_entity(world, ZoneKind::Library, Some(pe)),
        find_zone_entity(world, ZoneKind::Hand, Some(pe)),
    ) else {
        return;
    };
    let top_card = {
        let mut q = world.query_filtered::<(Entity, &InZone, &ZoneOrder), With<MtgObjectEntity>>();
        q.iter(world)
            .filter(|(_, iz, _)| iz.0 == lib_zone)
            .max_by_key(|(_, _, ord)| ord.0)
            .map(|(ent, _, _)| ent)
    };
    if let Some(card) = top_card {
        let _ = move_object_to_zone_internal(world, card, hand_zone);
    } else if let Some(mut seat) = world.get_mut::<PlayerSeat>(pe) {
        // CR 704.5b: Mark failed draw so SBA eliminates player deterministically.
        seat.empty_library_draw_failed = true;
    }
}

fn resolve_top_of_stack(world: &mut World) {
    let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
        return;
    };
    let top = {
        let mut q = world.query_filtered::<(Entity, &InZone, &ZoneOrder), With<MtgObjectEntity>>();
        q.iter(world)
            .filter(|(_, iz, _)| iz.0 == stack_zone)
            .max_by_key(|(_, _, ord)| ord.0)
            .map(|(ent, _, _)| ent)
    };
    let Some(item) = top else {
        return;
    };
    let is_permanent = world.get::<PrintedCharacteristics>(item).is_some_and(|p| {
        p.card_types.contains("Creature")
            || p.card_types.contains("Artifact")
            || p.card_types.contains("Enchantment")
            || p.card_types.contains("Planeswalker")
            || p.card_types.contains("Land")
    });
    let owner_ent = world.get::<Owner>(item).map(|o| o.0);
    let resolved_trigger_source = world.get::<StackEntryData>(item).and_then(|d| {
        if d.kind == StackKind::TriggeredAbility {
            Some(d.source)
        } else {
            None
        }
    });
    let _ = world.entity_mut(item).remove::<StackEntryData>();
    if is_permanent {
        if let Some(bf) = find_zone_entity(world, ZoneKind::Battlefield, None) {
            let _ = move_object_to_zone_internal(world, item, bf);
            if let Some(loyalty) = world
                .get::<PlaneswalkerComponent>(item)
                .map(|pw| pw.0.loyalty_counters)
            {
                set_named_counter(world, item, "loyalty", loyalty);
            }
            if world.get::<SagaComponent>(item).is_some() {
                // CR 714.3a: A Saga enters the battlefield with one lore counter.
                advance_saga_entity_lore(world, item, 1);
            }
        }
    } else if let Some(owner) = owner_ent
        && let Some(gy) = find_zone_entity(world, ZoneKind::Graveyard, Some(owner))
    {
        let _ = move_object_to_zone_internal(world, item, gy);
    }
    if let Some(saga_source) = resolved_trigger_source
        && world.get::<SagaComponent>(saga_source).is_some()
        && !saga_has_unresolved_chapter(world, saga_source)
        && let Some(mut saga) = world.get_mut::<SagaComponent>(saga_source)
    {
        saga.0.mark_final_chapter_resolved();
    }
    let active = world.resource::<TurnOrderResource>().active_player();
    world
        .resource_mut::<PriorityState>()
        .grant_to_active(active);
}

fn advance_turn_step(world: &mut World) {
    let (from_step, to_step, turn_number, active_seat, new_turn) = {
        let mut turn = world.resource_mut::<TurnOrderResource>();
        if turn.current_step == TurnStep::GameOver {
            return;
        }
        let from = turn.current_step;
        let (next, new_turn) = from.next_step();
        if new_turn {
            let _ = turn.advance_turn();
        }
        turn.current_step = next;
        turn.current_phase = next.phase();
        (
            from,
            next,
            turn.turn_number(),
            turn.active_player(),
            new_turn,
        )
    };

    // Sync Bevy States if StatePlugin is registered.
    if let Some(mut ns) = world.get_resource_mut::<NextState<TurnStep>>() {
        ns.set(to_step);
    }
    if let Some(mut np) = world.get_resource_mut::<NextState<TurnPhase>>() {
        np.set(to_step.phase());
    }

    // Empty mana pools at step transitions (CR 500.4).
    {
        let mut q = world.query::<&mut ManaPoolComponent>();
        for mut pool in q.iter_mut(world) {
            pool.0 = ef_mtg_rules::ManaPool::new();
        }
    }

    // Turn-based actions for Untap, Draw, and Cleanup.
    if new_turn || to_step == TurnStep::Untap {
        if let Some(active_ent) = find_player_entity(world, active_seat) {
            if let Some(mut seat) = world.get_mut::<PlayerSeat>(active_ent) {
                seat.land_drops_used = 0;
            }
            let controlled: Vec<Entity> = world
                .query_filtered::<(Entity, &Controller), With<MtgObjectEntity>>()
                .iter(world)
                .filter(|(_, c)| c.0 == active_ent)
                .map(|(e, _)| e)
                .collect();
            for perm in controlled {
                let _ = world.entity_mut(perm).remove::<(Tapped, SummoningSick)>();
                if let Some(mut pw) = world.get_mut::<PlaneswalkerComponent>(perm) {
                    pw.0.reset_turn_activation();
                }
            }
        }
    } else if to_step == TurnStep::PrecombatMain {
        // CR 714.3b: Turn-based action at beginning of precombat main phase advances
        // each Saga controlled by the active player by one lore counter.
        if let (Some(active_ent), Some(bf_zone)) = (
            find_player_entity(world, active_seat),
            find_zone_entity(world, ZoneKind::Battlefield, None),
        ) {
            let sagas: Vec<Entity> = world
                .query_filtered::<(Entity, &InZone, &Controller), With<SagaComponent>>()
                .iter(world)
                .filter(|(_, iz, ctrl)| iz.0 == bf_zone && ctrl.0 == active_ent)
                .map(|(ent, _, _)| ent)
                .collect();
            for saga_ent in sagas {
                advance_saga_entity_lore(world, saga_ent, 1);
            }
        }
    } else if to_step == TurnStep::Draw {
        // Commander multiplayer: everyone including first player draws on turn 1,
        // otherwise skip turn-1 draw only if 2-player standard.
        let player_count = world
            .resource::<TurnOrderResource>()
            .inner
            .seat_order()
            .len();
        if !(turn_number == 1 && player_count == 2) {
            draw_card_for_player(world, active_seat);
        }
    } else if to_step == TurnStep::Cleanup {
        let damaged: Vec<Entity> = world
            .query_filtered::<Entity, With<DamageMarked>>()
            .iter(world)
            .collect();
        for ent in damaged {
            let _ = world.entity_mut(ent).remove::<DamageMarked>();
        }
    }

    world.trigger(PhaseChanged {
        turn_number,
        from_step,
        to_step,
        active_seat,
    });

    if to_step.grants_normal_priority() {
        world
            .resource_mut::<PriorityState>()
            .grant_to_active(active_seat);
    } else {
        let mut prio = world.resource_mut::<PriorityState>();
        prio.holder = None;
        prio.consecutive_passes = 0;
    }
}

fn eliminate_player(world: &mut World, pe: Entity, pid: PlayerId, reason: LossReason) {
    if world.get::<Eliminated>(pe).is_some() {
        return;
    }
    let _ = world.entity_mut(pe).insert(Eliminated { reason });
    world
        .resource_mut::<TurnOrderResource>()
        .mark_eliminated(pid);
    world.trigger(SbaApplied {
        entity: pe,
        kind: SbaKind::PlayerLoses(reason),
    });

    // Check if <= 1 active player remains -> GameOver.
    let remaining = world.resource::<TurnOrderResource>().apnap_order();
    if remaining.len() <= 1 {
        let mut turn = world.resource_mut::<TurnOrderResource>();
        turn.current_step = TurnStep::GameOver;
        turn.current_phase = TurnPhase::GameOver;
        turn.winner = remaining.first().copied();
        if let Some(mut ns) = world.get_resource_mut::<NextState<TurnStep>>() {
            ns.set(TurnStep::GameOver);
        }
        if let Some(mut np) = world.get_resource_mut::<NextState<TurnPhase>>() {
            np.set(TurnPhase::GameOver);
        }
        world.resource_mut::<PriorityState>().holder = None;
    }
}

// ============================================================================
// Stage 5: StateBasedActionsLoop (CR 704.5 fixed-point re-running layers)
// ============================================================================

/// Fixed-point CR 704.5 loop executing simultaneously until quiescent, re-running CR 613 layers
/// after each batch of state-based actions.
///
/// Delegates player-loss detection (`check_all_player_loss_sbas`), token cease-to-exist cleanup
/// (`CR 704.5d`), and per-controller legend-rule resolution (`CR 704.5j`) directly to
/// [`ef_mtg_rules::GameState`] in O(entities / distinct token buckets).
pub fn sba_fixed_point_loop_system(world: &mut World) {
    for _ in 0..MAX_SBA_FIXED_POINT_ITERATIONS {
        let mut changed = false;

        // 1. Player SBAs via `ef_mtg_rules::GameState::check_all_player_loss_sbas`:
        //    0 life (704.5a), empty library draw (704.5b), 10 poison (704.5c), 21 commander dmg (903.10a).
        if run_player_loss_sbas(world) {
            changed = true;
        }

        // 2. Tokens in non-battlefield zones cease to exist (CR 704.5d) in O(distinct token entities).
        if run_token_cease_to_exist_sbas(world) {
            changed = true;
        }

        // 3. +1/+1 and -1/-1 counter annihilation (CR 704.5q).
        let counter_updates: Vec<(Entity, u32)> = {
            let mut q = world.query_filtered::<(Entity, &mut Counters), With<MtgObjectEntity>>();
            let mut out = Vec::new();
            for (ent, mut counters) in q.iter_mut(world) {
                let pairs = counters.annihilate_stat_counters();
                if pairs > 0 {
                    out.push((ent, pairs));
                }
            }
            out
        };
        for (ent, pairs) in counter_updates {
            changed = true;
            world.trigger(SbaApplied {
                entity: ent,
                kind: SbaKind::CounterAnnihilation(pairs),
            });
        }

        // 4. Battlefield permanent SBAs (0 toughness, lethal damage, legend rule, aura/equipment unattach).
        let Some(bf_zone) = find_zone_entity(world, ZoneKind::Battlefield, None) else {
            if !changed {
                break;
            }
            let _ = evaluate_ecs_layers(world);
            continue;
        };

        let mut destroy_list: Vec<(Entity, DestroyReason)> = Vec::new();
        let mut unattached_auras: Vec<Entity> = Vec::new();
        let mut detached_equipments: Vec<Entity> = Vec::new();
        let mut legend_candidates: Vec<LegendCandidate> = Vec::new();

        {
            let mut q = world.query_filtered::<(
                Entity,
                &ObjectIdentity,
                &ExternalObjectId,
                &InZone,
                &Owner,
                &Controller,
                &EffectiveCharacteristics,
                &Timestamp,
                Option<&DamageMarked>,
                Option<&AttachedTo>,
            ), With<MtgObjectEntity>>();
            for (ent, identity, ext_id, iz, owner, ctrl, eff, ts, dmg, attached) in q.iter(world) {
                if iz.0 != bf_zone {
                    continue;
                }
                if eff.is_creature() {
                    if eff.toughness <= 0 {
                        destroy_list.push((ent, DestroyReason::ZeroOrLessToughness));
                    } else if dmg
                        .is_some_and(|d| i32::try_from(d.0).unwrap_or(i32::MAX) >= eff.toughness)
                    {
                        destroy_list.push((ent, DestroyReason::LethalDamage));
                    }
                }
                if eff.is_legendary() {
                    legend_candidates.push(LegendCandidate {
                        entity: ent,
                        identity: *identity,
                        external_id: ext_id.0,
                        owner: owner.0,
                        controller: ctrl.0,
                        name: eff.name.clone(),
                        timestamp: ts.0,
                    });
                }
                if eff.is_aura() {
                    let valid_attach = attached
                        .is_some_and(|a| world.get::<InZone>(a.0).is_some_and(|z| z.0 == bf_zone));
                    if !valid_attach {
                        unattached_auras.push(ent);
                    }
                }
                if eff.is_equipment()
                    && let Some(a) = attached
                {
                    let valid_creature = world.get::<InZone>(a.0).is_some_and(|z| z.0 == bf_zone)
                        && world
                            .get::<EffectiveCharacteristics>(a.0)
                            .is_some_and(EffectiveCharacteristics::is_creature);
                    if !valid_creature {
                        detached_equipments.push(ent);
                    }
                }
            }
        }

        // Legend rule (CR 704.5j): delegated to `ef_mtg_rules::GameState::check_legend_rule_sbas`
        // and `apply_legend_rule_sba`, honoring `LegendRuleChoices` per controller.
        let legend_graveyard = resolve_legend_rule_sbas(world, &legend_candidates);

        // Planeswalker 0-loyalty SBA (CR 704.5i): delegated to `ef_mtg_rules::check_planeswalker_zero_loyalty_sbas`.
        let zero_loyalty_pws = collect_zero_loyalty_planeswalkers(world, bf_zone);

        // Saga final-chapter sacrifice SBA (CR 704.5s / CR 714.4): delegated to `ef_mtg_rules::check_saga_sacrifice_sbas`.
        let finished_sagas = collect_finished_sagas(world, bf_zone);

        // Deduplicate graveyard moves across destroy, legend, unattached aura, planeswalker, and saga rules.
        let mut moved_to_gy = BTreeSet::new();
        for (ent, reason) in destroy_list {
            if moved_to_gy.insert(ent) {
                changed = true;
                move_to_owners_graveyard(world, ent);
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::DestroyCreature(reason),
                });
            }
        }
        for ent in legend_graveyard {
            if moved_to_gy.insert(ent) {
                changed = true;
                move_to_owners_graveyard(world, ent);
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::LegendRuleSacrifice,
                });
            }
        }
        for ent in zero_loyalty_pws {
            if moved_to_gy.insert(ent) {
                changed = true;
                move_to_owners_graveyard(world, ent);
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::PlaneswalkerZeroLoyalty,
                });
            }
        }
        for ent in finished_sagas {
            if moved_to_gy.insert(ent) {
                changed = true;
                move_to_owners_graveyard(world, ent);
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::SagaFinalChapterSacrifice,
                });
            }
        }
        for ent in unattached_auras {
            if moved_to_gy.insert(ent) {
                changed = true;
                move_to_owners_graveyard(world, ent);
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::UnattachedAura,
                });
            }
        }
        for ent in detached_equipments {
            changed = true;
            let _ = world.entity_mut(ent).remove::<AttachedTo>();
            world.trigger(SbaApplied {
                entity: ent,
                kind: SbaKind::UnattachedEquipment,
            });
        }

        if !changed {
            break;
        }
        // Re-run CR 613 layers after every SBA batch until fixed point reached.
        let _ = evaluate_ecs_layers(world);
    }
}

struct LegendCandidate {
    entity: Entity,
    identity: ObjectIdentity,
    external_id: ObjectId,
    owner: Entity,
    controller: Entity,
    name: String,
    timestamp: u64,
}

fn collect_player_map(world: &mut World) -> (Vec<PlayerId>, BTreeMap<PlayerId, Entity>) {
    let mut rows: Vec<(PlayerId, Entity)> = world
        .query::<(Entity, &PlayerSeat)>()
        .iter(world)
        .map(|(ent, seat)| (seat.player_id, ent))
        .collect();
    rows.sort_by_key(|(pid, _)| *pid);
    let ids = rows.iter().map(|(pid, _)| *pid).collect();
    let map = rows.into_iter().collect();
    (ids, map)
}

fn run_player_loss_sbas(world: &mut World) -> bool {
    let (player_ids, player_entities) = collect_player_map(world);
    if player_ids.len() < 2 {
        return false;
    }
    let Ok(mut gs) = GameState::new_game(FormatRules::Commander, player_ids) else {
        return false;
    };

    {
        let mut q = world.query::<(
            &PlayerSeat,
            &LifeTotal,
            &PoisonCounters,
            &CommanderDamageLedger,
            Option<&Eliminated>,
        )>();
        for (seat, life, poison, ledger, elim) in q.iter(world) {
            if let Some(pstate) = gs.players.get_mut(&seat.player_id) {
                pstate.life = life.0;
                pstate.poison_counters = poison.0;
                pstate.library_draw_state = if seat.empty_library_draw_failed {
                    LibraryDrawState::DrewFromEmpty
                } else {
                    LibraryDrawState::Normal
                };
                if let Some(lost) = elim {
                    pstate.status = PlayerStatus::Lost(lost.reason);
                }
            }
            for (&cmd_id, &damage) in &ledger.by_commander {
                let _ = gs.commander_tracker.record_commander_combat_damage(
                    seat.player_id,
                    cmd_id,
                    damage,
                );
            }
        }
    }

    let loss_actions = gs.check_all_player_loss_sbas();
    if loss_actions.is_empty() {
        return false;
    }

    let mut per_player: BTreeMap<PlayerId, Vec<LossReason>> = BTreeMap::new();
    for action in loss_actions {
        if let SbaAction::PlayerLoses { player, reason } = action {
            per_player.entry(player).or_default().push(reason);
        }
    }

    for (pid, reasons) in per_player {
        let Some(&ent) = player_entities.get(&pid) else {
            continue;
        };
        let mut iter = reasons.into_iter();
        if let Some(primary) = iter.next() {
            eliminate_player(world, ent, pid, primary);
        }
        // Emit any simultaneous additional loss reasons without suppressing them.
        for extra in iter {
            world.trigger(SbaApplied {
                entity: ent,
                kind: SbaKind::PlayerLoses(extra),
            });
        }
    }
    true
}

fn run_token_cease_to_exist_sbas(world: &mut World) -> bool {
    let token_rows: Vec<(Entity, ObjectIdentity, Entity)> = world
        .query_filtered::<(Entity, &ObjectIdentity, &InZone), With<TokenEntity>>()
        .iter(world)
        .map(|(ent, identity, iz)| (ent, *identity, iz.0))
        .collect();
    if token_rows.is_empty() {
        return false;
    }

    let (player_ids, _) = collect_player_map(world);
    if player_ids.len() < 2 {
        return false;
    }
    let Ok(mut gs) = GameState::new_game(FormatRules::Commander, player_ids) else {
        return false;
    };

    let mut zone_id_by_ent: BTreeMap<Entity, ZoneId> = BTreeMap::new();
    let mut next_zone_id = 1_u64;
    let mut token_ids = BTreeSet::new();
    let mut entity_by_oid: BTreeMap<ObjectId, Entity> = BTreeMap::new();

    for (ent, identity, zone_ent) in token_rows {
        let zone_kind = zone_kind_of(world, zone_ent);
        let zone_owner = world
            .get::<ZoneEntity>(zone_ent)
            .and_then(|z| z.owner)
            .and_then(|owner_ent| world.get::<PlayerSeat>(owner_ent).map(|s| s.player_id));
        let zid = *zone_id_by_ent.entry(zone_ent).or_insert_with(|| {
            let id = ZoneId(next_zone_id);
            next_zone_id = next_zone_id.saturating_add(1);
            let _ = gs
                .zones
                .insert(id, ZoneContents::new(id, zone_kind, zone_owner));
            id
        });
        let oid = ObjectId(identity.0);
        let _ = token_ids.insert(oid);
        let _ = entity_by_oid.insert(oid, ent);
        if let Some(zone) = gs.zones.get_mut(&zid) {
            zone.push_top(oid);
        }
    }

    let cease_actions = gs.check_token_cease_to_exist_sbas(&token_ids);
    if cease_actions.is_empty() {
        return false;
    }
    gs.apply_token_cease_to_exist_sbas(&cease_actions);

    let mut removed_any_bucket = false;
    for action in cease_actions {
        let Some(&ent) = entity_by_oid.get(&action.object_id) else {
            continue;
        };
        if let Some(link) = world.get::<TokenSwarmBucketLink>(ent).copied() {
            let removed_count = world
                .get_resource_mut::<TokenSwarmRegistry>()
                .and_then(|mut reg| reg.remove_bucket(link.0))
                .map_or(0, |b| b.count);
            if removed_count > 0 {
                removed_any_bucket = true;
                if let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>() {
                    stats.sba_buckets_destroyed = stats.sba_buckets_destroyed.saturating_add(1);
                    stats.sba_tokens_destroyed =
                        stats.sba_tokens_destroyed.saturating_add(removed_count);
                }
            }
        }
        world.trigger(SbaApplied {
            entity: ent,
            kind: SbaKind::TokenCeasedToExist(action.zone_kind),
        });
        let _ = world.despawn(ent);
    }
    if removed_any_bucket {
        refresh_swarm_rules_stats(world);
    }
    true
}

fn resolve_legend_rule_sbas(world: &mut World, candidates: &[LegendCandidate]) -> Vec<Entity> {
    if candidates.len() < 2 {
        return Vec::new();
    }
    let (player_ids, _) = collect_player_map(world);
    if player_ids.len() < 2 {
        return Vec::new();
    }
    let Ok(mut gs) = GameState::new_game(FormatRules::Commander, player_ids.clone()) else {
        return Vec::new();
    };

    let bf_zid = ZoneId(1);
    let mut bf_zone = ZoneContents::new(bf_zid, ZoneKind::Battlefield, None);
    let mut next_zid = 2_u64;
    for pid in player_ids {
        let gid = ZoneId(next_zid);
        next_zid = next_zid.saturating_add(1);
        let _ = gs
            .zones
            .insert(gid, ZoneContents::new(gid, ZoneKind::Graveyard, Some(pid)));
    }

    let mut entries = Vec::with_capacity(candidates.len());
    let mut by_oid: BTreeMap<ObjectId, &LegendCandidate> = BTreeMap::new();
    for cand in candidates {
        let Some(ctrl_pid) = world
            .get::<PlayerSeat>(cand.controller)
            .map(|s| s.player_id)
        else {
            continue;
        };
        let owner_pid = world
            .get::<PlayerSeat>(cand.owner)
            .map_or(ctrl_pid, |s| s.player_id);
        let oid = ObjectId(cand.identity.0);
        bf_zone.push_top(oid);
        let _ = gs.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId(cand.name.clone()),
                controller: ctrl_pid,
                owner: owner_pid,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: 0,
                toughness: 0,
                marked_damage: 0,
                is_creature: false,
            },
        );
        entries.push(LegendEntry {
            object_id: oid,
            controller: ctrl_pid,
            name: cand.name.clone(),
            is_legendary: true,
        });
        let _ = by_oid.insert(oid, cand);
    }
    let _ = gs.zones.insert(bf_zid, bf_zone);

    let conflicts = gs.check_legend_rule_sbas(&entries);
    if conflicts.is_empty() {
        return Vec::new();
    }

    let mut moved_entities = Vec::new();
    for conflict in conflicts {
        let choice_key = (conflict.controller, conflict.name.clone());
        let chosen_ext = world
            .get_resource::<LegendRuleChoices>()
            .and_then(|c| c.keep_by_name.get(&choice_key).copied());
        let chosen_oid = chosen_ext.and_then(|ext| {
            conflict
                .permanents
                .iter()
                .copied()
                .find(|oid| by_oid.get(oid).is_some_and(|c| c.external_id == ext))
        });
        let keep_oid = if let Some(oid) = chosen_oid {
            if let Some(mut choices) = world.get_resource_mut::<LegendRuleChoices>() {
                let _ = choices.keep_by_name.remove(&choice_key);
            }
            oid
        } else {
            // Default deterministic fallback: keep newest CR 613.7 timestamp.
            conflict
                .permanents
                .iter()
                .copied()
                .max_by_key(|oid| {
                    by_oid
                        .get(oid)
                        .map_or((0, 0), |c| (c.timestamp, c.entity.to_bits()))
                })
                .unwrap_or(conflict.permanents[0])
        };

        if let Some(moved_oids) = gs.apply_legend_rule_sba(&conflict, keep_oid) {
            for oid in moved_oids {
                if let Some(cand) = by_oid.get(&oid) {
                    moved_entities.push(cand.entity);
                }
            }
        }
    }
    moved_entities
}

fn move_to_owners_graveyard(world: &mut World, ent: Entity) {
    if let Some(link) = world.get::<TokenSwarmBucketLink>(ent).copied() {
        let removed_count = world
            .get_resource_mut::<TokenSwarmRegistry>()
            .and_then(|mut reg| reg.remove_bucket(link.0))
            .map_or(0, |b| b.count);
        if removed_count > 0
            && let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>()
        {
            stats.sba_buckets_destroyed = stats.sba_buckets_destroyed.saturating_add(1);
            stats.sba_tokens_destroyed = stats.sba_tokens_destroyed.saturating_add(removed_count);
        }
    }
    let Some(owner) = world.get::<Owner>(ent).map(|o| o.0) else {
        return;
    };
    if let Some(gy) = find_zone_entity(world, ZoneKind::Graveyard, Some(owner)) {
        let _ = move_object_to_zone_internal(world, ent, gy);
    }
    refresh_swarm_rules_stats(world);
}

fn set_named_counter(world: &mut World, entity: Entity, name: &str, value: u32) {
    if let Some(mut counters) = world.get_mut::<Counters>(entity) {
        if value == 0 {
            let _ = counters.named.remove(name);
        } else {
            let _ = counters.named.insert(name.to_owned(), value);
        }
    } else if value > 0 {
        let mut counters = Counters::default();
        let _ = counters.named.insert(name.to_owned(), value);
        let _ = world.entity_mut(entity).insert(counters);
    }
}

fn saga_has_unresolved_chapter(world: &mut World, saga_ent: Entity) -> bool {
    let has_pending = world
        .query_filtered::<&PendingTriggerData, With<PendingTriggerEntity>>()
        .iter(world)
        .any(|d| d.source == saga_ent);
    if has_pending {
        return true;
    }
    let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
        return false;
    };
    world
        .query_filtered::<(&InZone, &StackEntryData), With<MtgObjectEntity>>()
        .iter(world)
        .any(|(iz, d)| {
            iz.0 == stack_zone && d.kind == StackKind::TriggeredAbility && d.source == saga_ent
        })
}

fn advance_saga_entity_lore(world: &mut World, saga_ent: Entity, amount: u32) {
    let Some(ext_id) = world.get::<ExternalObjectId>(saga_ent).map(|e| e.0) else {
        return;
    };
    let Some(ctrl_ent) = world.get::<Controller>(saga_ent).map(|c| c.0) else {
        return;
    };
    let Some(ctrl_pid) = world.get::<PlayerSeat>(ctrl_ent).map(|s| s.player_id) else {
        return;
    };
    let outcome = world.get_mut::<SagaComponent>(saga_ent).map(|mut saga| {
        let triggers = saga.0.advance_lore(ext_id, ctrl_pid, amount);
        (saga.0.lore_counters, triggers)
    });
    let Some((new_lore, triggers)) = outcome else {
        return;
    };
    set_named_counter(world, saga_ent, "lore", new_lore);

    for trigger in triggers {
        let seq = world
            .get_resource_mut::<IdentityAllocator>()
            .map_or(0, |mut alloc| alloc.alloc_timestamp().0);
        let _ = world.spawn((
            PendingTriggerEntity,
            PendingTriggerData {
                source: saga_ent,
                controller: ctrl_ent,
                controller_id: ctrl_pid,
                label: trigger.label.clone(),
                sequence: seq,
            },
        ));
        world.trigger(SagaChapterTriggered {
            entity: saga_ent,
            controller_id: ctrl_pid,
            chapter: trigger.chapter,
            label: trigger.label,
        });
    }
}

fn collect_zero_loyalty_planeswalkers(world: &mut World, bf_zone: Entity) -> Vec<Entity> {
    let mut rows: Vec<(ObjectId, PlayerId, ef_mtg_rules::PlaneswalkerState, Entity)> = Vec::new();
    {
        let mut q = world.query_filtered::<(
            Entity,
            &ExternalObjectId,
            &InZone,
            &Controller,
            &PlaneswalkerComponent,
        ), With<MtgObjectEntity>>();
        for (ent, ext_id, iz, ctrl, pw) in q.iter(world) {
            if iz.0 != bf_zone {
                continue;
            }
            let ctrl_pid = world
                .get::<PlayerSeat>(ctrl.0)
                .map_or(PlayerId(0), |s| s.player_id);
            rows.push((ext_id.0, ctrl_pid, pw.0.clone(), ent));
        }
    }
    let oid_to_ent: BTreeMap<ObjectId, Entity> =
        rows.iter().map(|(oid, _, _, ent)| (*oid, *ent)).collect();
    let sbas =
        check_planeswalker_zero_loyalty_sbas(rows.iter().map(|(oid, pid, pw, _)| (*oid, *pid, pw)));
    sbas.into_iter()
        .filter_map(|sba| oid_to_ent.get(&sba.object_id).copied())
        .collect()
}

fn collect_finished_sagas(world: &mut World, bf_zone: Entity) -> Vec<Entity> {
    let mut rows: Vec<(ObjectId, PlayerId, ef_mtg_rules::SagaState, Entity)> = Vec::new();
    {
        let mut q = world.query_filtered::<(
            Entity,
            &ExternalObjectId,
            &InZone,
            &Controller,
            &SagaComponent,
        ), With<MtgObjectEntity>>();
        for (ent, ext_id, iz, ctrl, saga) in q.iter(world) {
            if iz.0 != bf_zone {
                continue;
            }
            let ctrl_pid = world
                .get::<PlayerSeat>(ctrl.0)
                .map_or(PlayerId(0), |s| s.player_id);
            rows.push((ext_id.0, ctrl_pid, saga.0.clone(), ent));
        }
    }
    let oid_to_ent: BTreeMap<ObjectId, Entity> =
        rows.iter().map(|(oid, _, _, ent)| (*oid, *ent)).collect();
    let sbas = check_saga_sacrifice_sbas(rows.iter().map(|(oid, pid, s, _)| (*oid, *pid, s)));
    sbas.into_iter()
        .filter_map(|sba| oid_to_ent.get(&sba.object_id).copied())
        .filter(|&ent| !saga_has_unresolved_chapter(world, ent))
        .collect()
}

// ============================================================================
// Stage 6: FlushApnapTriggers (CR 603.3)
// ============================================================================

/// Flushes all [`PendingTriggerEntity`] instances onto the shared LIFO stack in APNAP order
/// and keeps [`BatchedTriggerQueue`] sorted in canonical APNAP order.
pub fn flush_apnap_triggers_system(world: &mut World) {
    if let Some(mut queue) = world.get_resource_mut::<BatchedTriggerQueue>() {
        queue.sort_apnap();
    }
    refresh_swarm_rules_stats(world);

    let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
        return;
    };
    let apnap = world.resource::<TurnOrderResource>().apnap_order();
    let mut pending: Vec<(Entity, PendingTriggerData)> = world
        .query_filtered::<(Entity, &PendingTriggerData), With<PendingTriggerEntity>>()
        .iter(world)
        .map(|(e, d)| (e, d.clone()))
        .collect();
    if pending.is_empty() {
        return;
    }

    // Active player's triggers hit the stack first (bottom), non-active players last (top / resolve first).
    pending.sort_by_key(|(_, d)| {
        let rank = apnap
            .iter()
            .position(|&p| p == d.controller_id)
            .unwrap_or(apnap.len());
        (rank, d.sequence)
    });

    for (trigger_ent, data) in pending {
        let _ = world.despawn(trigger_ent);
        let (identity, ts) = {
            let mut alloc = world.resource_mut::<IdentityAllocator>();
            (alloc.alloc_identity(), alloc.alloc_timestamp())
        };
        let order = next_zone_order(world, stack_zone);
        let printed = PrintedCharacteristics::instant(data.label.clone(), ManaCost::default());
        let eff = printed.to_effective_baseline(data.controller_id);
        let stack_ent = world
            .spawn((
                MtgObjectEntity,
                identity,
                ts,
                printed,
                eff,
                Owner(data.controller),
                Controller(data.controller),
                InZone(stack_zone),
                ZoneOrder(order),
                StackEntryData {
                    kind: StackKind::TriggeredAbility,
                    source: data.source,
                    controller_id: data.controller_id,
                    label: data.label.clone(),
                    targets: Vec::new(),
                    from_command_zone: false,
                },
            ))
            .id();
        world.trigger(TriggerFlushed {
            stack_entity: stack_ent,
            controller_id: data.controller_id,
            label: data.label,
        });
    }
}

// ============================================================================
// Stage 7: UpdatePriorityAndAutoPass (CR 117 + Arena Smart Auto-Pass)
// ============================================================================

/// Enforces Arena-semantics Smart Auto-Pass: automatically passes priority for any player
/// with zero legal actions while players with legal plays retain priority.
pub fn update_priority_and_autopass_system(world: &mut World) {
    let policy = world
        .get_resource::<SmartAutoPassPolicy>()
        .cloned()
        .unwrap_or_default();
    if !policy.enabled {
        return;
    }

    for _ in 0..policy.max_auto_passes_per_cycle {
        let step = world.resource::<TurnOrderResource>().current_step;
        if step == TurnStep::GameOver || !step.grants_normal_priority() {
            break;
        }
        let Some(holder) = world.resource::<PriorityState>().holder else {
            break;
        };
        let has_floating_mana = find_player_entity(world, holder)
            .and_then(|pe| world.get::<ManaPoolComponent>(pe))
            .is_some_and(|p| p.0.total() > 0);
        let legal_count = count_legal_actions(world, holder);
        if !policy.should_auto_pass(holder, step, legal_count, has_floating_mana) {
            break;
        }

        let apnap = world.resource::<TurnOrderResource>().apnap_order();
        let outcome = {
            let mut prio = world.resource_mut::<PriorityState>();
            prio.auto_passes_executed = prio.auto_passes_executed.saturating_add(1);
            prio.pass_priority(&apnap)
        };
        if outcome == PriorityOutcome::ResolveTopOrAdvanceStep {
            if !stack_is_empty(world) {
                resolve_top_of_stack(world);
            } else {
                advance_turn_step(world);
            }
            // Re-run layers after auto-resolution/step advance so legality stays fresh.
            let _ = evaluate_ecs_layers(world);
        }
    }
}
