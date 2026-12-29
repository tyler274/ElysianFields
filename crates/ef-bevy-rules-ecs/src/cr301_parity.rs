//! Live Bevy `World` parity bridge for CR 301.5 / CR 303.4 attachments,
//! checked permanent counters + CR 704.5q annihilation, and `AbilitySnapshot`
//! assertions against `ef-mtg-rules`.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use ef_layer_dependency_solver::CounterKind as SolverCounterKind;
use ef_mtg_rules::ids::ObjectId;
use ef_mtg_rules::state::{
    AbilityAssertionReport, AbilitySnapshot, CounterKind, CounterMutationError, PermanentState,
};
use ef_mtg_rules::zones::{
    AttachmentError, AttachmentKind, AttachmentRegistry, CounterAnnihilationOutcome,
    annihilate_plus_minus_counters,
};

use crate::components::{AttachedTo, Counters, EffectiveCharacteristics, ExternalObjectId};

/// Projects live Bevy `World` `(ExternalObjectId, AttachedTo)` entities into an
/// authoritative [`AttachmentRegistry`] (CR 301.5 / CR 303.4).
pub fn sync_attachments_to_registry(
    world: &mut World,
    attachment_kinds: &BTreeMap<ObjectId, AttachmentKind>,
) -> Result<AttachmentRegistry, AttachmentError> {
    let mut entity_to_oid: BTreeMap<Entity, ObjectId> = BTreeMap::new();
    let mut id_query = world.query::<(Entity, &ExternalObjectId)>();
    for (entity, ext) in id_query.iter(world) {
        let _ = entity_to_oid.insert(entity, ext.0);
    }

    let mut pairs: Vec<(ObjectId, ObjectId, AttachmentKind)> = Vec::new();
    let mut attach_query = world.query::<(&ExternalObjectId, &AttachedTo)>();
    for (ext, attached) in attach_query.iter(world) {
        if let Some(&host_oid) = entity_to_oid.get(&attached.0) {
            let kind = attachment_kinds
                .get(&ext.0)
                .copied()
                .unwrap_or(AttachmentKind::Equipment);
            pairs.push((ext.0, host_oid, kind));
        }
    }
    pairs.sort_by_key(|&(att_id, host_id, _)| (att_id, host_id));

    let mut registry = AttachmentRegistry::new();
    for (att_id, host_id, kind) in pairs {
        registry.attach(att_id, host_id, kind)?;
    }
    Ok(registry)
}

/// Applies CR 704.5q `+1/+1` and `-1/-1` counter annihilation directly on a live
/// Bevy entity's [`Counters`] component, pruning zeroed keys.
pub fn apply_ecs_counter_annihilation(
    world: &mut World,
    entity: Entity,
) -> Option<CounterAnnihilationOutcome> {
    let mut counters = world.get_mut::<Counters>(entity)?;
    let plus = counters
        .counts
        .get(&SolverCounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = counters
        .counts
        .get(&SolverCounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let outcome = annihilate_plus_minus_counters(plus, minus);
    if outcome.remaining_plus_one == 0 {
        let _ = counters.counts.remove(&SolverCounterKind::PlusOnePlusOne);
    } else {
        let _ = counters.counts.insert(
            SolverCounterKind::PlusOnePlusOne,
            outcome.remaining_plus_one,
        );
    }
    if outcome.remaining_minus_one == 0 {
        let _ = counters.counts.remove(&SolverCounterKind::MinusOneMinusOne);
    } else {
        let _ = counters.counts.insert(
            SolverCounterKind::MinusOneMinusOne,
            outcome.remaining_minus_one,
        );
    }
    Some(outcome)
}

/// Synchronizes `+1/+1` and `-1/-1` counts from an ECS [`Counters`] component into
/// a rules-kernel [`PermanentState`] using checked mutations and CR 704.5q annihilation.
pub fn sync_ecs_stat_counters_to_rules(
    perm: &mut PermanentState,
    counters: &Counters,
) -> Result<CounterAnnihilationOutcome, CounterMutationError> {
    let plus = counters
        .counts
        .get(&SolverCounterKind::PlusOnePlusOne)
        .copied()
        .unwrap_or(0);
    let minus = counters
        .counts
        .get(&SolverCounterKind::MinusOneMinusOne)
        .copied()
        .unwrap_or(0);
    let _ = perm.counters.remove(&CounterKind::PlusOnePlusOne);
    let _ = perm.counters.remove(&CounterKind::MinusOneMinusOne);
    if plus > 0 {
        let _ = perm.add_counters_checked(CounterKind::PlusOnePlusOne, plus)?;
    }
    if minus > 0 {
        let _ = perm.add_counters_checked(CounterKind::MinusOneMinusOne, minus)?;
    }
    Ok(perm.annihilate_plus_minus_sba())
}

/// Builds an [`AbilitySnapshot`] from a live Bevy entity's [`EffectiveCharacteristics`],
/// excluding any ability listed in `cant_have_abilities` (CR 613.1f).
#[must_use]
pub fn ability_snapshot_from_ecs(world: &World, entity: Entity) -> Option<AbilitySnapshot> {
    let eff = world.get::<EffectiveCharacteristics>(entity)?;
    let forbidden: BTreeSet<String> = eff
        .cant_have_abilities
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .collect();
    let allowed = eff
        .abilities
        .iter()
        .filter(|ab| !forbidden.contains(&ab.trim().to_ascii_lowercase()));
    Some(AbilitySnapshot::new(allowed))
}

/// Evaluates an [`AbilityAssertionReport`] directly against a live Bevy entity.
#[must_use]
pub fn assert_ecs_entity_ability(
    world: &World,
    entity: Entity,
    ability: &str,
    expected_present: bool,
) -> Option<AbilityAssertionReport> {
    let oid = world.get::<ExternalObjectId>(entity)?.0;
    let snap = ability_snapshot_from_ecs(world, entity)?;
    Some(snap.assert_ability(oid, ability, expected_present))
}

/// Compares two [`AttachmentRegistry`] instances and returns human-readable diffs
/// (empty `Vec` means exact single-source-of-truth parity).
#[must_use]
pub fn diff_cr301_attachment_parity(
    ecs_registry: &AttachmentRegistry,
    rules_registry: &AttachmentRegistry,
    candidate_attachments: &[ObjectId],
) -> Vec<String> {
    let mut diffs = Vec::new();
    for &att_id in candidate_attachments {
        let ecs_host = ecs_registry.host_of(att_id);
        let rules_host = rules_registry.host_of(att_id);
        if ecs_host != rules_host {
            diffs.push(format!(
                "attachment {att_id} host mismatch: ecs={ecs_host:?}, rules={rules_host:?}"
            ));
        }
    }
    diffs
}
