#![forbid(unsafe_code)]
//! Unification bridge between `ef-bevy-rules-ecs` (`MtgRulesEcsPlugin`, `TokenStackCount`,
//! CR 613 layers, CR 704 SBAs, CR 603 APNAP triggers, `bevy_replicon`) and `ef-gpu-ecs-swarms`
//! (`TokenSwarmBucket`, CoW split-on-divergence, `BatchedTriggerQueue`, 64 B
//! `ReplicatedTokenBucket`, and `SwarmVisualBadge`).

use std::collections::BTreeMap;

use bevy::prelude::*;
pub use ef_gpu_ecs_swarms::{
    BatchedTriggerEntry, BatchedTriggerQueue, CombatRole, LayerBucketDescriptor,
    MAX_REPLICATED_TOKEN_BUCKET_BYTES, MAX_SWARM_DISPLAY_INSTANCES, REPLICATED_TOKEN_BUCKET_BYTES,
    ReplicatedTokenBucket, SbaSweepSummary, SingleTriggerInstance, SplitBucketResult,
    SwarmVisualBadge, TOKEN_FLAG_ATTACHMENT_FREE, TOKEN_FLAG_SUMMONING_SICK, TOKEN_FLAG_TAPPED,
    TOKEN_FLAG_TARGETED, TokenEquivalenceKey, TokenMutation, TokenStatusFlags, TokenSwarmBucket,
    TokenSwarmRegistry, TriggerKind, compute_counters_hash, display_instances_for_count,
    format_token_badge_ascii,
};
use ef_layer_dependency_solver::{
    CounterKind as SolverCounterKind, EffectOperation, Layer as SolverLayer, ObjectFilter,
};
use ef_mtg_rules::{DestroyReason, ManaCost, ObjectId, PlayerId, ZoneKind};
use serde::{Deserialize, Serialize};

use crate::components::{
    ContinuousEffectData, ContinuousEffectEntity, Controller, Counters, DamageMarked,
    EffectiveCharacteristics, ExternalObjectId, IdentityAllocator, InZone, MtgObjectEntity, Owner,
    PlayerSeat, PrintedCharacteristics, StackEntryData, StackKind, SummoningSick, Tapped,
    TokenEntity, TokenStackCount, ZoneOrder,
};
use crate::error::RulesEcsError;
use crate::events::{SbaApplied, SbaKind, TriggerFlushed};
use crate::schedule::{find_player_entity, find_zone_entity, move_object_to_zone_internal};
use crate::turn::TurnOrderResource;

/// Links a single authoritative [`MtgObjectEntity`] (carrying [`TokenStackCount`]) to its
/// logical [`TokenSwarmBucket`] inside [`TokenSwarmRegistry`].
#[derive(
    Component, Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TokenSwarmBucketLink(pub u64);

/// Marker tagging an entity created as a Layer 7c wrath/anthem sweep continuous effect
/// synthesized by [`apply_token_swarm_pt_sweep`].
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct SwarmPtSweepEffect;

/// Aggregate runtime metrics tracking unified token swarm scaling inside `MtgRulesEcsPlugin`.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmRulesStats {
    /// Current count of distinct live [`TokenSwarmBucket`] records.
    pub distinct_buckets: usize,
    /// Current total logical token population summed across all live buckets.
    pub total_tokens: u64,
    /// Number of distinct bucket representatives evaluated in the last CR 613 pass.
    pub layer_representatives_evaluated: usize,
    /// Total pending triggers currently collapsed in [`BatchedTriggerQueue`].
    pub batched_triggers_pending: u64,
    /// Cumulative triggers flushed or resolved through [`BatchedTriggerQueue`].
    pub batched_triggers_flushed: u64,
    /// Cumulative distinct buckets destroyed by CR 704.5 SBAs.
    pub sba_buckets_destroyed: u64,
    /// Cumulative logical tokens destroyed by CR 704.5 SBAs.
    pub sba_tokens_destroyed: u64,
    /// Total outbound wire bytes of all projected 64 B [`ReplicatedTokenBucket`] DTOs.
    pub replicated_wire_bytes: usize,
}

/// Find the ECS entity linked to `bucket_id`, if any.
#[must_use]
pub fn find_bucket_entity(world: &mut World, bucket_id: u64) -> Option<Entity> {
    let mut q = world.query::<(Entity, &TokenSwarmBucketLink)>();
    q.iter(world)
        .find(|(_, link)| link.0 == bucket_id)
        .map(|(ent, _)| ent)
}

/// Find the `TokenSwarmBucket` snapshot stored in [`TokenSwarmRegistry`] for `bucket_id`.
fn get_bucket_snapshot(world: &World, bucket_id: u64) -> Option<TokenSwarmBucket> {
    world
        .get_resource::<TokenSwarmRegistry>()
        .and_then(|reg| reg.get(bucket_id).cloned())
}

/// Synchronize bucket-derived ECS components (`TokenStackCount`, `SwarmVisualBadge`, `Tapped`,
/// `SummoningSick`, `DamageMarked`, `Counters`) onto `entity`.
fn sync_entity_components_from_bucket(
    world: &mut World,
    entity: Entity,
    bucket: &TokenSwarmBucket,
) {
    if let Some(mut stack) = world.get_mut::<TokenStackCount>(entity) {
        stack.0 = bucket.count;
    } else {
        let _ = world
            .entity_mut(entity)
            .insert(TokenStackCount(bucket.count));
    }
    if let Some(mut existing_badge) = world.get_mut::<SwarmVisualBadge>(entity) {
        let eff_pt = (bucket.effective_power(), bucket.effective_toughness());
        if existing_badge.count != bucket.count || existing_badge.cr_613_stats != eff_pt {
            *existing_badge = SwarmVisualBadge::from_bucket(bucket);
        }
    } else {
        let badge = SwarmVisualBadge::from_bucket(bucket);
        let _ = world.entity_mut(entity).insert(badge);
    }

    if bucket.key.flags.is_tapped() {
        if world.get::<Tapped>(entity).is_none() {
            let _ = world.entity_mut(entity).insert(Tapped);
        }
    } else if world.get::<Tapped>(entity).is_some() {
        let _ = world.entity_mut(entity).remove::<Tapped>();
    }
    if bucket.key.flags.is_summoning_sick() {
        if world.get::<SummoningSick>(entity).is_none() {
            let _ = world.entity_mut(entity).insert(SummoningSick);
        }
    } else if world.get::<SummoningSick>(entity).is_some() {
        let _ = world.entity_mut(entity).remove::<SummoningSick>();
    }
    if bucket.key.damage_marked > 0 {
        if let Some(mut dmg) = world.get_mut::<DamageMarked>(entity) {
            dmg.0 = bucket.key.damage_marked;
        } else {
            let _ = world
                .entity_mut(entity)
                .insert(DamageMarked(bucket.key.damage_marked));
        }
    } else if world.get::<DamageMarked>(entity).is_some() {
        let _ = world.entity_mut(entity).remove::<DamageMarked>();
    }

    if bucket.plus_one_counters > 0 || bucket.minus_one_counters > 0 {
        let mut counters = Counters::default();
        if bucket.plus_one_counters > 0 {
            counters.add(
                SolverCounterKind::PlusOnePlusOne,
                u32::try_from(bucket.plus_one_counters).unwrap_or(u32::MAX),
            );
        }
        if bucket.minus_one_counters > 0 {
            counters.add(
                SolverCounterKind::MinusOneMinusOne,
                u32::try_from(bucket.minus_one_counters).unwrap_or(u32::MAX),
            );
        }
        let _ = world.entity_mut(entity).insert(counters);
    } else if world.get::<Counters>(entity).is_some() {
        let _ = world.entity_mut(entity).remove::<Counters>();
    }

    if let Some(mut eff) = world.get_mut::<EffectiveCharacteristics>(entity) {
        eff.power = bucket.effective_power();
        eff.toughness = bucket.effective_toughness();
    }
}

/// Update aggregate counts inside [`SwarmRulesStats`] from [`TokenSwarmRegistry`] and
/// [`BatchedTriggerQueue`].
pub fn refresh_swarm_rules_stats(world: &mut World) {
    let (distinct_buckets, total_tokens) = world
        .get_resource::<TokenSwarmRegistry>()
        .map_or((0, 0), |reg| (reg.bucket_count(), reg.total_token_count()));
    let batched_triggers_pending = world
        .get_resource::<BatchedTriggerQueue>()
        .map_or(0, BatchedTriggerQueue::total_pending_triggers);
    let replicated_wire_bytes = distinct_buckets.saturating_mul(REPLICATED_TOKEN_BUCKET_BYTES);

    if let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>() {
        stats.distinct_buckets = distinct_buckets;
        stats.total_tokens = total_tokens;
        stats.batched_triggers_pending = batched_triggers_pending;
        stats.replicated_wire_bytes = replicated_wire_bytes;
    }
}

/// Spawn or coalesce `count` identical tokens into [`TokenSwarmRegistry`] while maintaining
/// **strictly 1** representative [`MtgObjectEntity`] per distinct bucket on the battlefield.
///
/// The returned entity carries [`TokenStackCount`], [`TokenSwarmBucketLink`], and a pure-ASCII
/// [`SwarmVisualBadge`].
pub fn spawn_token_swarm_bucket(
    world: &mut World,
    external_id: ObjectId,
    printed: PrintedCharacteristics,
    owner: PlayerId,
    key: TokenEquivalenceKey,
    count: u64,
) -> Result<(Entity, u64), RulesEcsError> {
    let owner_ent = find_player_entity(world, owner).ok_or(RulesEcsError::UnknownPlayer(owner))?;
    let bf_zone =
        find_zone_entity(world, ZoneKind::Battlefield, None).ok_or(RulesEcsError::MissingZone {
            zone: ZoneKind::Battlefield,
            owner: None,
        })?;

    let (bucket_id, bucket_snap) = {
        let mut reg = world.resource_mut::<TokenSwarmRegistry>();
        let id = reg.spawn_or_coalesce(key, count, printed.power, printed.toughness)?;
        let snap = reg
            .get(id)
            .cloned()
            .ok_or_else(|| RulesEcsError::Swarm(format!("missing spawned bucket {id}")))?;
        (id, snap)
    };

    if let Some(existing_ent) = find_bucket_entity(world, bucket_id) {
        sync_entity_components_from_bucket(world, existing_ent, &bucket_snap);
        refresh_swarm_rules_stats(world);
        return Ok((existing_ent, bucket_id));
    }

    let order = {
        let mut q = world.query_filtered::<(&InZone, &ZoneOrder), With<MtgObjectEntity>>();
        q.iter(world)
            .filter(|(z, _)| z.0 == bf_zone)
            .map(|(_, o)| o.0)
            .max()
            .map_or(0, |m| m.saturating_add(1))
    };
    let (identity, timestamp) = {
        let mut alloc = world.resource_mut::<IdentityAllocator>();
        (alloc.alloc_identity(), alloc.alloc_timestamp())
    };
    let eff = printed.to_effective_baseline(owner);
    let badge = SwarmVisualBadge::from_bucket(&bucket_snap);

    let ent = world
        .spawn((
            MtgObjectEntity,
            TokenEntity,
            TokenStackCount(bucket_snap.count),
            TokenSwarmBucketLink(bucket_id),
            badge,
            identity,
            timestamp,
            ExternalObjectId(external_id),
            printed,
            eff,
            Owner(owner_ent),
            Controller(owner_ent),
            InZone(bf_zone),
            ZoneOrder(order),
        ))
        .id();
    sync_entity_components_from_bucket(world, ent, &bucket_snap);
    refresh_swarm_rules_stats(world);
    Ok((ent, bucket_id))
}

/// Double all live buckets matching `(template_id, controller)` (e.g. Scute Swarm landfall)
/// in O(distinct buckets), keeping linked [`TokenStackCount`] and [`SwarmVisualBadge`] synced.
pub fn double_token_swarm_buckets(
    world: &mut World,
    template_id: u64,
    controller: u32,
) -> Result<u64, RulesEcsError> {
    let added = world
        .resource_mut::<TokenSwarmRegistry>()
        .double_matching_buckets(template_id, controller)?;

    let links: Vec<(Entity, u64)> = {
        let mut q = world.query::<(Entity, &TokenSwarmBucketLink)>();
        q.iter(world).map(|(ent, link)| (ent, link.0)).collect()
    };
    let updates: Vec<(Entity, TokenSwarmBucket)> = {
        let reg = world.resource::<TokenSwarmRegistry>();
        links
            .into_iter()
            .filter_map(|(ent, bucket_id)| {
                let b = reg.get(bucket_id)?;
                if b.key.template_id == template_id && b.key.controller == controller {
                    Some((ent, b.clone()))
                } else {
                    None
                }
            })
            .collect()
    };
    for (ent, bucket) in updates {
        sync_entity_components_from_bucket(world, ent, &bucket);
    }
    refresh_swarm_rules_stats(world);
    Ok(added)
}

/// Perform copy-on-write split-on-divergence for `split_count` tokens inside `bucket_id`,
/// synchronizing linked ECS entities, CR 400.7 identities, [`TokenStackCount`], and
/// [`SwarmVisualBadge`] in O(distinct buckets).
pub fn split_token_swarm_bucket(
    world: &mut World,
    bucket_id: u64,
    split_count: u64,
    mutation: TokenMutation,
) -> Result<SplitBucketResult, RulesEcsError> {
    let source_ent = find_bucket_entity(world, bucket_id);
    let source_template = source_ent.and_then(|ent| {
        Some((
            world.get::<PrintedCharacteristics>(ent)?.clone(),
            *world.get::<Owner>(ent)?,
            *world.get::<Controller>(ent)?,
            *world.get::<InZone>(ent)?,
            *world.get::<ExternalObjectId>(ent)?,
        ))
    });

    let res = world.resource_mut::<TokenSwarmRegistry>().split_bucket(
        bucket_id,
        split_count,
        mutation,
    )?;

    // 1. Update remainder bucket entity if still live.
    if let Some(rem_id) = res.remainder_bucket_id
        && let Some(rem_snap) = get_bucket_snapshot(world, rem_id)
        && let Some(rem_ent) = find_bucket_entity(world, rem_id)
    {
        sync_entity_components_from_bucket(world, rem_ent, &rem_snap);
    }

    // 2. If the entire source bucket coalesced into an existing sibling, despawn the old entity.
    if res.remainder_bucket_id.is_none()
        && res.coalesced_into_existing
        && let Some(old_ent) = source_ent
        && res.target_bucket_id != bucket_id
    {
        let _ = world.despawn(old_ent);
    }

    // 3. Update existing target entity or spawn one new representative entity for the diverged bucket.
    if let Some(target_snap) = get_bucket_snapshot(world, res.target_bucket_id) {
        if let Some(target_ent) = find_bucket_entity(world, res.target_bucket_id) {
            sync_entity_components_from_bucket(world, target_ent, &target_snap);
        } else if let Some((printed, owner, controller, in_zone, ext_id)) = source_template {
            let order = {
                let mut q = world.query_filtered::<(&InZone, &ZoneOrder), With<MtgObjectEntity>>();
                q.iter(world)
                    .filter(|(z, _)| z.0 == in_zone.0)
                    .map(|(_, o)| o.0)
                    .max()
                    .map_or(0, |m| m.saturating_add(1))
            };
            let (identity, timestamp) = {
                let mut alloc = world.resource_mut::<IdentityAllocator>();
                (alloc.alloc_identity(), alloc.alloc_timestamp())
            };
            let ctrl_pid = world
                .get::<PlayerSeat>(controller.0)
                .map_or(PlayerId(0), |s| s.player_id);
            let eff = printed.to_effective_baseline(ctrl_pid);
            let badge = SwarmVisualBadge::from_bucket(&target_snap);
            let new_ent = world
                .spawn((
                    MtgObjectEntity,
                    TokenEntity,
                    TokenStackCount(target_snap.count),
                    TokenSwarmBucketLink(res.target_bucket_id),
                    badge,
                    identity,
                    timestamp,
                    ext_id,
                    printed,
                    eff,
                    owner,
                    controller,
                    in_zone,
                    ZoneOrder(order),
                ))
                .id();
            sync_entity_components_from_bucket(world, new_ent, &target_snap);
        }
    }

    refresh_swarm_rules_stats(world);
    Ok(res)
}

/// Apply a uniform power/toughness sweep (e.g. `-1/-1` wrath or anthem) across all matching
/// buckets in O(distinct buckets), keeping linked entities and [`SwarmVisualBadge`] synchronized.
///
/// Also records a corresponding Layer 7c [`ContinuousEffectEntity`] so subsequent CR 613 solves
/// preserve the sweep delta faithfully (CR 613.4c).
pub fn apply_token_swarm_pt_sweep(
    world: &mut World,
    controller_filter: Option<u32>,
    d_power: i32,
    d_toughness: i32,
) -> usize {
    let touched = world
        .resource_mut::<TokenSwarmRegistry>()
        .apply_global_pt_sweep(controller_filter, d_power, d_toughness);

    let links: Vec<(Entity, u64)> = {
        let mut q = world.query::<(Entity, &TokenSwarmBucketLink)>();
        q.iter(world).map(|(ent, link)| (ent, link.0)).collect()
    };
    let updates: Vec<(Entity, TokenSwarmBucket)> = {
        let reg = world.resource::<TokenSwarmRegistry>();
        links
            .into_iter()
            .filter_map(|(ent, bucket_id)| reg.get(bucket_id).cloned().map(|b| (ent, b)))
            .collect()
    };
    let anchor_source = updates.first().map(|(e, _)| *e);
    for (ent, bucket) in updates {
        sync_entity_components_from_bucket(world, ent, &bucket);
    }

    if touched > 0
        && let Some(source_entity) = anchor_source
    {
        let (eff_id, eff_identity, ts) = {
            let mut alloc = world.resource_mut::<IdentityAllocator>();
            (
                alloc.alloc_effect_id(),
                alloc.alloc_identity(),
                alloc.alloc_timestamp(),
            )
        };
        let filter = match controller_filter {
            Some(seat) => ObjectFilter::And(vec![
                ObjectFilter::creatures(),
                ObjectFilter::ControlledBy(u64::from(seat)),
            ]),
            None => ObjectFilter::creatures(),
        };
        let _ = world.spawn((
            ContinuousEffectEntity,
            SwarmPtSweepEffect,
            eff_identity,
            ts,
            ContinuousEffectData {
                effect_id: eff_id,
                group_id: eff_id,
                label: format!("Swarm P/T sweep {d_power:+}/{d_toughness:+}"),
                source_entity,
                required_source_zone: None,
                requires_source_ability: None,
                layer: SolverLayer::Layer7c,
                is_cda: false,
                filter,
                operation: EffectOperation::ModifyPt {
                    power_delta: d_power,
                    toughness_delta: d_toughness,
                },
            },
        ));
    }

    refresh_swarm_rules_stats(world);
    touched
}

/// Execute O(distinct buckets) CR 704.5 state-based action sweep across [`TokenSwarmRegistry`],
/// removing destroyed linked ECS entities and emitting [`SbaApplied`] events.
pub fn apply_token_swarm_sba_sweep(world: &mut World) -> SbaSweepSummary {
    let (summary, destroyed) = world
        .resource_mut::<TokenSwarmRegistry>()
        .run_state_based_actions_with_details();

    if !destroyed.is_empty() {
        let mut by_id: BTreeMap<u64, Entity> = BTreeMap::new();
        {
            let mut q = world.query::<(Entity, &TokenSwarmBucketLink)>();
            for (ent, link) in q.iter(world) {
                let _ = by_id.insert(link.0, ent);
            }
        }
        for bucket in destroyed {
            let reason = if bucket.effective_toughness() <= 0 {
                DestroyReason::ZeroOrLessToughness
            } else {
                DestroyReason::LethalDamage
            };
            if let Some(ent) = by_id.get(&bucket.bucket_id).copied() {
                world.trigger(SbaApplied {
                    entity: ent,
                    kind: SbaKind::DestroyCreature(reason),
                });
                let _ = world.despawn(ent);
            }
        }
    }

    if let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>() {
        stats.sba_buckets_destroyed = stats
            .sba_buckets_destroyed
            .saturating_add(summary.buckets_destroyed as u64);
        stats.sba_tokens_destroyed = stats
            .sba_tokens_destroyed
            .saturating_add(summary.tokens_destroyed);
    }
    refresh_swarm_rules_stats(world);
    summary
}

/// Synchronize any direct mutations on [`TokenStackCount`] / [`EffectiveCharacteristics`] into
/// [`SwarmVisualBadge`] across all [`MtgObjectEntity`] instances carrying a bucket link.
pub fn sync_token_swarm_from_world(world: &mut World) {
    let linked: Vec<(Entity, u64, u64, i32, i32)> = {
        let mut q = world.query::<(
            Entity,
            &TokenSwarmBucketLink,
            &TokenStackCount,
            &EffectiveCharacteristics,
        )>();
        q.iter(world)
            .map(|(ent, link, stack, eff)| (ent, link.0, stack.0, eff.power, eff.toughness))
            .collect()
    };

    for (ent, _bucket_id, count, power, toughness) in linked {
        let badge = SwarmVisualBadge::new(count, (power, toughness));
        if let Some(mut existing) = world.get_mut::<SwarmVisualBadge>(ent) {
            *existing = badge;
        } else {
            let _ = world.entity_mut(ent).insert(badge);
        }
    }
    refresh_swarm_rules_stats(world);
}

/// Compute CR 603.3 APNAP rank for `controller` from [`TurnOrderResource`] (`0` = active player,
/// `1..` = non-active players in turn order).
#[must_use]
pub fn apnap_rank_for_player(world: &World, controller: PlayerId) -> u8 {
    let apnap = world
        .get_resource::<TurnOrderResource>()
        .map_or_else(Vec::new, TurnOrderResource::apnap_order);
    let idx = apnap
        .iter()
        .position(|&pid| pid == controller)
        .unwrap_or(apnap.len());
    u8::try_from(idx).unwrap_or(u8::MAX)
}

/// Enqueue `trigger_count` identical triggers into [`BatchedTriggerQueue`] using the authoritative
/// APNAP rank derived from [`TurnOrderResource`].
pub fn enqueue_batched_trigger_apnap(
    world: &mut World,
    kind: TriggerKind,
    source_template_id: u64,
    controller: PlayerId,
    trigger_count: u64,
    payload_hash: u64,
) -> Result<u64, RulesEcsError> {
    let rank = apnap_rank_for_player(world, controller);
    let id = world
        .resource_mut::<BatchedTriggerQueue>()
        .enqueue_batched(
            kind,
            source_template_id,
            controller.0,
            rank,
            trigger_count,
            payload_hash,
        )?;
    refresh_swarm_rules_stats(world);
    Ok(id)
}

/// Flush all collapsed [`BatchedTriggerQueue`] entries onto the shared LIFO stack in APNAP order,
/// creating **strictly 1** [`StackEntryData`] entity per batch (carrying
/// [`TokenStackCount(entry.trigger_count)`]).
pub fn flush_batched_triggers_as_stack_entries(world: &mut World) -> usize {
    let Some(stack_zone) = find_zone_entity(world, ZoneKind::Stack, None) else {
        return 0;
    };
    let mut batches: Vec<BatchedTriggerEntry> = Vec::new();
    {
        let mut queue = world.resource_mut::<BatchedTriggerQueue>();
        queue.sort_apnap();
        while !queue.is_empty() {
            // Drain from bottom (active player) to top (highest APNAP rank) so stack order is LIFO.
            if let Some(first) = queue.entries().first().copied() {
                batches.push(first);
                let remaining: Vec<BatchedTriggerEntry> = queue.entries()[1..].to_vec();
                let mut rebuilt = BatchedTriggerQueue::new();
                for entry in remaining {
                    let _ = rebuilt.enqueue_batched(
                        entry.kind,
                        entry.source_template_id,
                        entry.controller,
                        entry.apnap_rank,
                        entry.trigger_count,
                        entry.payload_hash,
                    );
                }
                *queue = rebuilt;
            } else {
                break;
            }
        }
    }
    if batches.is_empty() {
        return 0;
    }

    let mut flushed_triggers = 0_u64;
    let count = batches.len();
    for entry in batches {
        let controller_id = PlayerId(entry.controller);
        let Some(controller_ent) = find_player_entity(world, controller_id) else {
            continue;
        };
        let order = {
            let mut q = world.query_filtered::<(&InZone, &ZoneOrder), With<MtgObjectEntity>>();
            q.iter(world)
                .filter(|(z, _)| z.0 == stack_zone)
                .map(|(_, o)| o.0)
                .max()
                .map_or(0, |m| m.saturating_add(1))
        };
        let (identity, ts) = {
            let mut alloc = world.resource_mut::<IdentityAllocator>();
            (alloc.alloc_identity(), alloc.alloc_timestamp())
        };
        let label = format!("{:?} x{}", entry.kind, entry.trigger_count);
        let printed = PrintedCharacteristics::instant(label.clone(), ManaCost::default());
        let eff = printed.to_effective_baseline(controller_id);
        let stack_ent = world
            .spawn((
                MtgObjectEntity,
                TokenStackCount(entry.trigger_count),
                identity,
                ts,
                printed,
                eff,
                Owner(controller_ent),
                Controller(controller_ent),
                InZone(stack_zone),
                ZoneOrder(order),
                StackEntryData {
                    kind: StackKind::TriggeredAbility,
                    source: controller_ent,
                    controller_id,
                    label: label.clone(),
                    targets: Vec::new(),
                    from_command_zone: false,
                },
            ))
            .id();
        world.trigger(TriggerFlushed {
            stack_entity: stack_ent,
            controller_id,
            label,
        });
        flushed_triggers = flushed_triggers.saturating_add(entry.trigger_count);
    }

    if let Some(mut stats) = world.get_resource_mut::<SwarmRulesStats>() {
        stats.batched_triggers_flushed = stats
            .batched_triggers_flushed
            .saturating_add(flushed_triggers);
    }
    refresh_swarm_rules_stats(world);
    count
}

/// Move a linked token bucket entity to its owner's graveyard and remove its bucket from
/// [`TokenSwarmRegistry`] if it leaves the battlefield.
pub fn move_bucket_entity_to_owners_graveyard(world: &mut World, ent: Entity) {
    if let Some(link) = world.get::<TokenSwarmBucketLink>(ent).copied()
        && let Some(mut reg) = world.get_resource_mut::<TokenSwarmRegistry>()
    {
        let _ = reg.remove_bucket(link.0);
    }
    let Some(owner) = world.get::<Owner>(ent).map(|o| o.0) else {
        return;
    };
    if let Some(gy) = find_zone_entity(world, ZoneKind::Graveyard, Some(owner)) {
        let _ = move_object_to_zone_internal(world, ent, gy);
    }
    refresh_swarm_rules_stats(world);
}
