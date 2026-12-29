#![forbid(unsafe_code)]
//! [`MtgRulesEcsPlugin`] and headless match-building helpers for Bevy `0.20.1`.

use std::collections::BTreeMap;

use bevy::MinimalPlugins;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use ef_layer_dependency_solver::{ColorSet, EffectOperation};
use ef_mtg_rules::{
    DfcState, FormatRules, ObjectId, PlaneswalkerState, PlayerId, SagaState, TurnOrder, ZoneKind,
};

use crate::actions::{
    ActionAuditLog, ActionQueue, LegendRuleChoices, ReplacementRegistry, StagedAction,
};
use crate::components::{
    CommanderDamageLedger, CommanderOf, CommanderTax, ContinuousEffectData, ContinuousEffectEntity,
    Controller, Counters, DfcComponent, ExternalObjectId, IdentityAllocator, InZone, LifeTotal,
    ManaPoolComponent, MtgObjectEntity, Owner, PlaneswalkerComponent, PlayerSeat, PoisonCounters,
    PrintedCharacteristics, SagaComponent, Timestamp, TokenEntity, ZoneEntity, ZoneOrder,
    dfc_face_to_printed,
};
use crate::error::RulesEcsError;
use crate::events::{
    RulesEventLog, observe_combat_resolved, observe_damage_dealt, observe_loyalty_activated,
    observe_permanent_transformed, observe_phase_changed, observe_saga_chapter_triggered,
    observe_sba_applied, observe_spell_cast, observe_trigger_flushed, observe_zone_changed,
};
use crate::layers::LayerEvaluationSummary;
use crate::replication::RulesSecurityAuditLog;
use crate::schedule::{RulesSchedule, build_rules_schedule, find_player_entity, find_zone_entity};
use crate::subgames::{SubgameMetaStack, SubgameWorldStack};
use crate::swarm::{BatchedTriggerQueue, SwarmRulesStats, TokenSwarmRegistry};
use crate::turn::{PriorityState, SmartAutoPassPolicy, TurnOrderResource, TurnPhase, TurnStep};

/// Authoritative Bevy `0.20.1` ECS-first MTG & Commander rules engine plugin.
#[derive(Debug, Clone, Copy)]
pub struct MtgRulesEcsPlugin {
    /// Initial auto-pass configuration (`enabled = true` by default).
    pub smart_auto_pass_enabled: bool,
}

impl Default for MtgRulesEcsPlugin {
    fn default() -> Self {
        Self {
            smart_auto_pass_enabled: true,
        }
    }
}

impl Plugin for MtgRulesEcsPlugin {
    fn build(&self, app: &mut App) {
        let turn_order = TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)])
            .expect("default 4-player turn order is valid");
        let auto_pass = SmartAutoPassPolicy {
            enabled: self.smart_auto_pass_enabled,
            ..Default::default()
        };

        app.init_state::<TurnPhase>()
            .init_state::<TurnStep>()
            .init_resource::<IdentityAllocator>()
            .insert_resource(TurnOrderResource::new(turn_order, TurnStep::PrecombatMain))
            .init_resource::<PriorityState>()
            .insert_resource(auto_pass)
            .init_resource::<ActionQueue>()
            .init_resource::<ReplacementRegistry>()
            .init_resource::<LegendRuleChoices>()
            .init_resource::<StagedAction>()
            .init_resource::<ActionAuditLog>()
            .init_resource::<RulesEventLog>()
            .init_resource::<LayerEvaluationSummary>()
            .init_resource::<SubgameWorldStack>()
            .init_resource::<SubgameMetaStack>()
            .init_resource::<RulesSecurityAuditLog>()
            .init_resource::<TokenSwarmRegistry>()
            .init_resource::<BatchedTriggerQueue>()
            .init_resource::<SwarmRulesStats>()
            .add_observer(observe_zone_changed)
            .add_observer(observe_spell_cast)
            .add_observer(observe_damage_dealt)
            .add_observer(observe_phase_changed)
            .add_observer(observe_combat_resolved)
            .add_observer(observe_sba_applied)
            .add_observer(observe_trigger_flushed)
            .add_observer(observe_loyalty_activated)
            .add_observer(observe_saga_chapter_triggered)
            .add_observer(observe_permanent_transformed)
            .add_schedule(build_rules_schedule());
    }
}

/// Builds a headless Bevy `0.20.1` [`App`] loaded with [`MtgRulesEcsPlugin`].
pub fn build_headless_rules_app(smart_auto_pass_enabled: bool) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        MtgRulesEcsPlugin {
            smart_auto_pass_enabled,
        },
    ));
    app.finish();
    app
}

/// Spawns player seats and all standard CR 400.1 zones (`Battlefield`, `Stack`, plus per-player
/// `Library`, `Hand`, `Graveyard`, `Exile`, `Command`). Returns a map from [`PlayerId`] to entity.
pub fn spawn_match_pod(
    world: &mut World,
    players: &[PlayerId],
    format: FormatRules,
    start_step: TurnStep,
) -> Result<BTreeMap<PlayerId, Entity>, RulesEcsError> {
    if players.len() < 2 {
        return Err(RulesEcsError::InsufficientPlayers(players.len()));
    }
    let turn_order = TurnOrder::new(players.to_vec()).map_err(|e| match e {
        ef_mtg_rules::TurnOrderError::TooFewPlayers { count } => {
            RulesEcsError::InsufficientPlayers(count)
        }
        ef_mtg_rules::TurnOrderError::DuplicatePlayer { player } => {
            RulesEcsError::DuplicatePlayer(player)
        }
    })?;

    // Clear any existing seats/zones/objects before fresh spawn.
    let stale: Vec<Entity> = world
        .query_filtered::<Entity, Or<(With<MtgObjectEntity>, With<PlayerSeat>, With<ZoneEntity>)>>()
        .iter(world)
        .collect();
    for e in stale {
        let _ = world.despawn(e);
    }

    // Shared zones.
    let _ = world.spawn(ZoneEntity {
        kind: ZoneKind::Battlefield,
        owner: None,
    });
    let _ = world.spawn(ZoneEntity {
        kind: ZoneKind::Stack,
        owner: None,
    });

    let starting_life = format.starting_life();
    let mut map = BTreeMap::new();
    for (idx, &pid) in players.iter().enumerate() {
        let seat_idx = u8::try_from(idx).unwrap_or(u8::MAX);
        let pe = world
            .spawn((
                PlayerSeat::new(seat_idx, pid, format!("Player {}", pid.0)),
                LifeTotal(starting_life),
                PoisonCounters(0),
                CommanderDamageLedger::default(),
                ManaPoolComponent::default(),
            ))
            .id();
        let _ = map.insert(pid, pe);

        for kind in [
            ZoneKind::Library,
            ZoneKind::Hand,
            ZoneKind::Graveyard,
            ZoneKind::Exile,
            ZoneKind::Command,
        ] {
            let _ = world.spawn(ZoneEntity {
                kind,
                owner: Some(pe),
            });
        }
    }

    world.insert_resource(TurnOrderResource::new(turn_order, start_step));
    let mut prio = PriorityState::new();
    if start_step.grants_normal_priority() {
        prio.grant_to_active(players[0]);
    }
    world.insert_resource(prio);
    Ok(map)
}

/// Spawns an [`MtgObjectEntity`] in the requested zone with fresh CR 400.7 identity and timestamp.
pub fn spawn_card_in_zone(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
    zone_kind: ZoneKind,
    order: u32,
) -> Result<Entity, RulesEcsError> {
    let owner_ent = find_player_entity(world, owner).ok_or(RulesEcsError::UnknownPlayer(owner))?;
    let zone_owner = if matches!(zone_kind, ZoneKind::Battlefield | ZoneKind::Stack) {
        None
    } else {
        Some(owner_ent)
    };
    let zone_ent =
        find_zone_entity(world, zone_kind, zone_owner).ok_or(RulesEcsError::MissingZone {
            zone: zone_kind,
            owner: Some(owner),
        })?;

    let (identity, timestamp) = {
        let mut alloc = world.resource_mut::<IdentityAllocator>();
        (alloc.alloc_identity(), alloc.alloc_timestamp())
    };
    let eff = printed.to_effective_baseline(owner);

    Ok(world
        .spawn((
            MtgObjectEntity,
            identity,
            timestamp,
            ExternalObjectId(external_id),
            printed,
            eff,
            Owner(owner_ent),
            Controller(owner_ent),
            InZone(zone_ent),
            ZoneOrder(order),
        ))
        .id())
}

/// Spawns a token [`MtgObjectEntity`] tagged with [`TokenEntity`] in the requested zone (CR 111.1).
pub fn spawn_token_in_zone(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
    zone_kind: ZoneKind,
    order: u32,
) -> Result<Entity, RulesEcsError> {
    let ent = spawn_card_in_zone(world, external_id, printed, owner, zone_kind, order)?;
    let _ = world.entity_mut(ent).insert(TokenEntity);
    Ok(ent)
}

/// Spawns a commander card in the owner's command zone with [`CommanderOf`] and [`CommanderTax(0)`].
pub fn spawn_commander(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
) -> Result<Entity, RulesEcsError> {
    let owner_ent = find_player_entity(world, owner).ok_or(RulesEcsError::UnknownPlayer(owner))?;
    let ent = spawn_card_in_zone(world, external_id, printed, owner, ZoneKind::Command, 0)?;
    let _ = world
        .entity_mut(ent)
        .insert((CommanderOf(owner_ent), CommanderTax(0)));
    Ok(ent)
}

/// Spawns a planeswalker card with [`PlaneswalkerComponent`] and synchronized `"loyalty"` counter.
pub fn spawn_planeswalker(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
    zone_kind: ZoneKind,
    order: u32,
    starting_loyalty: u32,
) -> Result<Entity, RulesEcsError> {
    let ent = spawn_card_in_zone(world, external_id, printed, owner, zone_kind, order)?;
    let mut counters = Counters::default();
    if zone_kind == ZoneKind::Battlefield {
        counters.add_named("loyalty", starting_loyalty);
    }
    let _ = world.entity_mut(ent).insert((
        PlaneswalkerComponent(PlaneswalkerState::new(starting_loyalty)),
        counters,
    ));
    Ok(ent)
}

/// Spawns a Saga enchantment card with [`SagaComponent`] and synchronized `"lore"` counter.
pub fn spawn_saga(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
    zone_kind: ZoneKind,
    order: u32,
    saga_state: SagaState,
) -> Result<Entity, RulesEcsError> {
    let ent = spawn_card_in_zone(world, external_id, printed, owner, zone_kind, order)?;
    let mut counters = Counters::default();
    if saga_state.lore_counters > 0 {
        counters.add_named("lore", saga_state.lore_counters);
    }
    let _ = world
        .entity_mut(ent)
        .insert((SagaComponent(saga_state), counters));
    Ok(ent)
}

/// Spawns a transforming double-faced card starting on its front face (CR 712).
pub fn spawn_dfc(
    world: &mut World,
    external_id: ObjectId,
    dfc_state: DfcState,
    owner: PlayerId,
    zone_kind: ZoneKind,
    order: u32,
) -> Result<Entity, RulesEcsError> {
    let printed = dfc_face_to_printed(dfc_state.active_face(), None, ColorSet::colorless());
    let ent = spawn_card_in_zone(world, external_id, printed, owner, zone_kind, order)?;
    let _ = world.entity_mut(ent).insert(DfcComponent(dfc_state));
    Ok(ent)
}

/// Spawns a [`ContinuousEffectEntity`] sourced from `source_entity` with explicit or auto timestamp.
#[allow(clippy::too_many_arguments)]
pub fn spawn_continuous_effect(
    world: &mut World,
    source_entity: Entity,
    label: impl Into<String>,
    layer: ef_layer_dependency_solver::Layer,
    filter: ef_layer_dependency_solver::ObjectFilter,
    operation: EffectOperation,
    timestamp: Option<u64>,
    group_id: Option<u64>,
    requires_source_ability: Option<String>,
) -> Entity {
    let (eff_id, eff_identity, ts) = {
        let mut alloc = world.resource_mut::<IdentityAllocator>();
        let id = alloc.alloc_effect_id();
        let identity = alloc.alloc_identity();
        let t = timestamp.map_or_else(|| alloc.alloc_timestamp(), Timestamp);
        (id, identity, t)
    };
    let data = ContinuousEffectData {
        effect_id: eff_id,
        group_id: group_id.unwrap_or(eff_id),
        label: label.into(),
        source_entity,
        required_source_zone: Some(ef_layer_dependency_solver::Zone::Battlefield),
        requires_source_ability,
        layer,
        is_cda: false,
        filter,
        operation,
    };
    world
        .spawn((ContinuousEffectEntity, eff_identity, ts, data))
        .id()
}

/// Runs a single full execution of the dedicated single-threaded [`RulesSchedule`].
pub fn run_rules_cycle(app: &mut App) {
    app.world_mut().run_schedule(RulesSchedule);
}
