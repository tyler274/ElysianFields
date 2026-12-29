#![forbid(unsafe_code)]
//! Bridge between ECS entities/components and the pure [`ef_layer_dependency_solver`] crate
//! (CR 613.1-613.11 + CR 613.8 dependency cycle resolution).

use std::collections::BTreeMap;

use bevy::prelude::*;
use ef_layer_dependency_solver::{
    BoardState, ContinuousEffect as SolverContinuousEffect, GameObject as SolverGameObject,
    ObjectId as SolverObjectId, PlayerState as SolverPlayerState, SolveResult, solve_layers,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::components::{
    ContinuousEffectData, ContinuousEffectEntity, Controller, Counters, EffectiveCharacteristics,
    InZone, MtgObjectEntity, ObjectIdentity, Owner, PlayerSeat, PrintedCharacteristics, Timestamp,
    TokenStackCount, ZoneEntity, to_solver_zone,
};
use crate::error::RulesEcsError;
use crate::swarm::{SwarmRulesStats, SwarmVisualBadge, TokenSwarmBucketLink, TokenSwarmRegistry};

/// Summary resource populated after every `EvaluateLayers` pass.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerEvaluationSummary {
    /// Number of times `evaluate_ecs_layers` has executed.
    pub evaluation_count: u64,
    /// Deterministic FNV-1a hex digest from the latest solve.
    pub last_digest_hex: String,
    /// Number of continuous effects submitted to the solver.
    pub effect_count: usize,
    /// Number of applied steps in the solver trace.
    pub applied_steps: usize,
    /// Number of skipped effects (e.g., Urborg stripped by Blood Moon).
    pub skipped_effects: usize,
    /// Number of CR 613.8b dependency cycles broken.
    pub cycle_breaks: usize,
    /// Object identities of battlefield creatures with effective toughness `<= 0`.
    pub zero_toughness_identities: Vec<u64>,
    /// Active global game rules produced by CR 613.11 effects.
    pub active_game_rules: Vec<String>,
}

/// Evaluates all CR 613.1-613.11 continuous effects against the ECS world using
/// [`ef_layer_dependency_solver::solve_layers`].
///
/// Effects are deterministically sorted by `(Timestamp, ObjectIdentity)` before solving,
/// matching CR 613.7 tie-break semantics. Resulting characteristics are written directly
/// back into each [`MtgObjectEntity`]'s [`EffectiveCharacteristics`] component.
pub fn evaluate_ecs_layers(world: &mut World) -> Result<SolveResult, RulesEcsError> {
    // 1. Collect PlayerSeat entity -> PlayerId map and build solver players.
    let mut player_entity_to_id: BTreeMap<Entity, PlayerId> = BTreeMap::new();
    let mut board = BoardState::default();
    {
        let mut q = world.query::<(Entity, &PlayerSeat)>();
        for (entity, seat) in q.iter(world) {
            let _ = player_entity_to_id.insert(entity, seat.player_id);
            board.insert_player(SolverPlayerState::new(u64::from(seat.player_id.0)));
        }
    }

    // 2. Collect ZoneEntity -> SolverZone map.
    let mut zone_map = BTreeMap::new();
    {
        let mut q = world.query::<(Entity, &ZoneEntity)>();
        for (entity, zone) in q.iter(world) {
            if let Some(sz) = to_solver_zone(zone.kind) {
                let _ = zone_map.insert(entity, sz);
            }
        }
    }

    // 3. Collect all MTG objects sorted deterministically by ObjectIdentity.
    let mut entity_to_obj_id: BTreeMap<Entity, SolverObjectId> = BTreeMap::new();
    let mut obj_id_to_entity: BTreeMap<SolverObjectId, Entity> = BTreeMap::new();
    let mut object_rows = Vec::new();
    {
        let mut q = world.query_filtered::<(
            Entity,
            &ObjectIdentity,
            &PrintedCharacteristics,
            &Owner,
            &Controller,
            &InZone,
            Option<&Counters>,
        ), With<MtgObjectEntity>>();
        for (entity, identity, printed, owner, controller, in_zone, counters) in q.iter(world) {
            let Some(&zone) = zone_map.get(&in_zone.0) else {
                continue;
            };
            let owner_id = player_entity_to_id
                .get(&owner.0)
                .copied()
                .map_or(0, |p| u64::from(p.0));
            let controller_id = player_entity_to_id
                .get(&controller.0)
                .copied()
                .map_or(0, |p| u64::from(p.0));

            object_rows.push((
                identity.0,
                entity,
                SolverGameObject {
                    object_id: identity.0,
                    name: printed.name.clone(),
                    zone,
                    controller: controller_id,
                    owner: owner_id,
                    mana_value: printed.mana_value,
                    supertypes: printed.supertypes.clone(),
                    card_types: printed.card_types.clone(),
                    subtypes: printed.subtypes.clone(),
                    colors: printed.colors.clone(),
                    abilities: printed.abilities.clone(),
                    cant_have_abilities: Default::default(),
                    text_words: printed.text_words.clone(),
                    power: printed.power,
                    toughness: printed.toughness,
                    counters: counters.map(|c| c.counts.clone()).unwrap_or_default(),
                    status_tags: printed.status_tags.clone(),
                },
            ));
        }
    }
    object_rows.sort_by_key(|row| row.0);
    for (id, entity, obj) in object_rows {
        let _ = entity_to_obj_id.insert(entity, id);
        let _ = obj_id_to_entity.insert(id, entity);
        board.insert_object(obj);
    }

    // 4. Collect all continuous-effect entities and sort by (Timestamp, ObjectIdentity).
    let mut effect_rows: Vec<((u64, u64), SolverContinuousEffect)> = Vec::new();
    {
        let mut q = world.query_filtered::<(
            &ContinuousEffectData,
            &Timestamp,
            &ObjectIdentity,
        ), With<ContinuousEffectEntity>>();
        for (data, ts, eff_identity) in q.iter(world) {
            let Some(&source_id) = entity_to_obj_id.get(&data.source_entity) else {
                continue;
            };
            let solver_eff = data.to_solver_effect(source_id, ts.0);
            effect_rows.push(((ts.0, eff_identity.0), solver_eff));
        }
    }
    effect_rows.sort_by_key(|(key, _)| *key);
    let effects: Vec<SolverContinuousEffect> =
        effect_rows.into_iter().map(|(_, eff)| eff).collect();

    // 5. Solve CR 613 layers via the pure deterministic solver.
    let result = solve_layers(&board, &effects)?;

    // 6. Write back EffectiveCharacteristics to every MtgObjectEntity and project O(1) stats
    //    back into linked TokenSwarmBucket + SwarmVisualBadge records.
    let mut swarm_reps_evaluated = 0_usize;
    for (obj_id, solved_obj) in &result.board.objects {
        let Some(&entity) = obj_id_to_entity.get(obj_id) else {
            continue;
        };
        let eff_controller = u32::try_from(solved_obj.controller)
            .map(PlayerId)
            .unwrap_or(PlayerId(0));
        let eff = EffectiveCharacteristics {
            name: solved_obj.name.clone(),
            controller: eff_controller,
            mana_value: solved_obj.mana_value,
            supertypes: solved_obj.supertypes.clone(),
            card_types: solved_obj.card_types.clone(),
            subtypes: solved_obj.subtypes.clone(),
            colors: solved_obj.colors.clone(),
            abilities: solved_obj.abilities.clone(),
            cant_have_abilities: solved_obj.cant_have_abilities.clone(),
            power: solved_obj.power,
            toughness: solved_obj.toughness,
            status_tags: solved_obj.status_tags.clone(),
        };
        let eff_pt = (eff.power, eff.toughness);
        if let Some(mut existing) = world.get_mut::<EffectiveCharacteristics>(entity) {
            *existing = eff;
        }

        if let Some(link) = world.get::<TokenSwarmBucketLink>(entity).copied() {
            swarm_reps_evaluated += 1;
            let count = world
                .get::<TokenStackCount>(entity)
                .map_or(1, |stack| stack.0);
            if let Some(mut reg) = world.get_resource_mut::<TokenSwarmRegistry>() {
                let _ = reg.apply_layer_projection(link.0, eff_pt.0, eff_pt.1);
            }
            if let Some(mut existing_badge) = world.get_mut::<SwarmVisualBadge>(entity) {
                if existing_badge.count != count || existing_badge.cr_613_stats != eff_pt {
                    *existing_badge = SwarmVisualBadge::new(count, eff_pt);
                }
            } else {
                let badge = SwarmVisualBadge::new(count, eff_pt);
                let _ = world.entity_mut(entity).insert(badge);
            }
        }
    }

    if let Some(mut swarm_stats) = world.get_resource_mut::<SwarmRulesStats>() {
        swarm_stats.layer_representatives_evaluated = swarm_reps_evaluated;
    }

    // 7. Update LayerEvaluationSummary resource.
    if let Some(mut summary) = world.get_resource_mut::<LayerEvaluationSummary>() {
        summary.evaluation_count = summary.evaluation_count.saturating_add(1);
        summary.last_digest_hex = result.digest_hex.clone();
        summary.effect_count = effects.len();
        summary.applied_steps = result.trace.len();
        summary.skipped_effects = result.skipped_effects.len();
        summary.cycle_breaks = result.cycle_breaks.len();
        summary.zero_toughness_identities = result.zero_toughness_creatures.clone();
        summary.active_game_rules = result.board.rules.active_rules.iter().cloned().collect();
    }

    Ok(result)
}

/// Exclusive system wrapper for [`evaluate_ecs_layers`] scheduled in `RulesSet::EvaluateLayers`.
pub fn evaluate_layers_system(world: &mut World) {
    let _ = evaluate_ecs_layers(world);
}

/// Evaluates a single CR 613.8 dependency-aware layer pass using `ef_mtg_rules::layers`.
#[must_use]
pub fn evaluate_ecs_layer_plan(
    base: &ef_mtg_rules::layers::BaseCharacteristics,
    effects: &[ef_mtg_rules::layers::ContinuousEffect],
    explicit_edges: &[ef_mtg_rules::layers::LayerDependencyEdge],
    skip_if_source_stripped: bool,
) -> (
    ef_mtg_rules::layers::EffectiveCharacteristics,
    ef_mtg_rules::layers::LayerOrderPlan,
) {
    ef_mtg_rules::layers::evaluate_layers_with_dependencies(
        base,
        effects,
        explicit_edges,
        skip_if_source_stripped,
    )
}

/// Resolves a CR 614-616 replacement chain for an ECS event deterministically.
#[must_use]
pub fn resolve_ecs_replacement_event(
    affected_player: PlayerId,
    initial_destination: ef_mtg_rules::layers::ReplacementDestination,
    candidates: &[ef_mtg_rules::layers::OrderedReplacementEntry],
    player_choice_queue: &[u64],
    already_applied: &std::collections::BTreeSet<u64>,
) -> ef_mtg_rules::layers::ReplacementChainOutcome {
    ef_mtg_rules::layers::resolve_replacement_chain(
        affected_player,
        initial_destination,
        candidates,
        player_choice_queue,
        already_applied,
    )
}
