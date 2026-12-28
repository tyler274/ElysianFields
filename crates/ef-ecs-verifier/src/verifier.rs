#![forbid(unsafe_code)]
//! Static concurrent/residual conflict verifier, deterministic wave partitioner,
//! and upstream `bevy::ecs` runtime soundness probe.

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::query::With;
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs, Schedule, SystemSet};
use bevy::ecs::system::{Commands, ResMut};
use bevy::ecs::world::World;

use crate::model::{
    ArchetypeId, BevyEcsProbeSummary, ConflictKind, ConflictReport, ScheduleSpec, ScheduleStep,
    ScheduleVerificationReport, ScheduledWave, SyncBarrierSpec, SystemAccessSpec, VerifierError,
    WavePlan,
};

/// Bevy ECS marker component representing an audited archetype entity in the probe world.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
struct AuditedArchetypeComponent {
    name: String,
}

/// Bevy ECS marker component attached when a deferred structural mutation dirties an archetype.
#[derive(Component, Debug, Clone, Copy, Default)]
struct PendingDirtyMarker;

/// Bevy ECS marker component representing one verified system entity.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
struct VerifiedSystemMarker {
    name: String,
}

/// Parameterized ordering set so every probe step and `ApplyDeferred` barrier
/// executes strictly in declared schedule order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ProbeStepSet(usize);

/// Bevy ECS resource tracking live execution counts inside the probe schedule.
#[derive(Resource, Debug, Default, Clone, Copy)]
struct ProbeCounters {
    systems_executed: usize,
    barriers_executed: usize,
}

/// Verify a schedule specification for concurrent and residual archetype conflicts,
/// synthesize a deterministic conflict-free wave plan, re-verify the synthesized plan,
/// and run an upstream `bevy::ecs` execution probe.
///
/// # Errors
/// Returns [`VerifierError`] if system/barrier names collide, references are missing,
/// or `explicit_after` dependencies form a cycle.
pub fn verify_schedule(spec: &ScheduleSpec) -> Result<ScheduleVerificationReport, VerifierError> {
    let system_map = validate_schedule_spec(spec)?;
    let concurrent_conflicts = check_concurrent_conflicts(spec, &system_map);
    let residual_conflicts = check_residual_conflicts(spec);
    let is_sound = concurrent_conflicts.is_empty() && residual_conflicts.is_empty();

    let wave_plan = partition_into_waves(spec)?;
    let partitioned_spec = materialize_wave_plan(&wave_plan, &system_map);
    let rep_concurrent = check_concurrent_conflicts(&partitioned_spec, &system_map);
    let rep_residual = check_residual_conflicts(&partitioned_spec);
    let wave_plan_verified_sound = rep_concurrent.is_empty() && rep_residual.is_empty();

    let archetype_count = collect_all_archetypes(spec).len();
    let bevy_probe = run_bevy_ecs_soundness_probe(spec);

    let digest = compute_report_digest(
        &spec.name,
        system_map.len(),
        spec.barrier_count(),
        archetype_count,
        &concurrent_conflicts,
        &residual_conflicts,
        &wave_plan,
        wave_plan_verified_sound,
        &bevy_probe,
    );

    Ok(ScheduleVerificationReport {
        schedule_name: spec.name.clone(),
        system_count: system_map.len(),
        barrier_count: spec.barrier_count(),
        archetype_count,
        concurrent_conflicts,
        residual_conflicts,
        is_sound,
        wave_plan,
        wave_plan_verified_sound,
        bevy_probe,
        digest,
    })
}

/// Deterministically partition a schedule's systems into conflict-free parallel waves
/// separated by explicit `SyncBarrier`s whenever a wave emits deferred structural commands.
///
/// # Errors
/// Returns [`VerifierError`] if validation fails or `explicit_after` contains a cycle.
pub fn partition_into_waves(spec: &ScheduleSpec) -> Result<WavePlan, VerifierError> {
    let system_map = validate_schedule_spec(spec)?;
    let ordered: Vec<&SystemAccessSpec> = spec.systems().collect();
    let total_systems = ordered.len();

    let mut remaining: BTreeSet<String> = ordered.iter().map(|s| s.system_name.clone()).collect();
    let mut completed: BTreeSet<String> = BTreeSet::new();
    let mut dirty: BTreeSet<ArchetypeId> = BTreeSet::new();
    let mut waves: Vec<ScheduledWave> = Vec::new();
    let mut sync_barriers_inserted = 0usize;

    while !remaining.is_empty() {
        let mut wave_systems: Vec<&SystemAccessSpec> = Vec::new();
        let mut wave_reads: BTreeSet<ArchetypeId> = BTreeSet::new();
        let mut wave_writes: BTreeSet<ArchetypeId> = BTreeSet::new();
        let mut wave_dirty: BTreeSet<ArchetypeId> = BTreeSet::new();
        let mut wave_has_immediate = false;

        for candidate in &ordered {
            if !remaining.contains(&candidate.system_name) {
                continue;
            }
            if !candidate
                .explicit_after
                .iter()
                .all(|dep| completed.contains(dep))
            {
                continue;
            }
            // Residual check against prior unsynced dirty set (R & D = empty and W & D = empty).
            if !candidate.reads.is_disjoint(&dirty) || !candidate.writes.is_disjoint(&dirty) {
                continue;
            }
            // Immediate structural mutations always execute in their own exclusive wave.
            if candidate.immediate_structural_mutation && !wave_systems.is_empty() {
                continue;
            }
            if wave_has_immediate {
                continue;
            }
            // Concurrent check against systems already placed in this wave.
            if !candidate.reads.is_disjoint(&wave_writes)
                || !candidate.writes.is_disjoint(&wave_reads)
                || !candidate.writes.is_disjoint(&wave_writes)
            {
                continue;
            }
            // Intra-wave deferred dirty isolation: no reader in this wave touches an
            // archetype dirtied by another system in the same wave, and vice versa.
            let cand_dirty = candidate.dirty_archetypes();
            if !candidate.reads.is_disjoint(&wave_dirty)
                || !candidate.writes.is_disjoint(&wave_dirty)
                || !wave_reads.is_disjoint(&cand_dirty)
                || !wave_writes.is_disjoint(&cand_dirty)
            {
                continue;
            }

            wave_reads.extend(candidate.reads.iter().cloned());
            wave_writes.extend(candidate.writes.iter().cloned());
            wave_dirty.extend(cand_dirty);
            wave_has_immediate |= candidate.immediate_structural_mutation;
            wave_systems.push(candidate);
        }

        if wave_systems.is_empty() {
            // If only dirty-set blocking prevented progress, flush dirty state via barrier.
            if !dirty.is_empty() {
                if let Some(last) = waves.last_mut()
                    && !last.followed_by_sync_barrier
                {
                    last.followed_by_sync_barrier = true;
                    sync_barriers_inserted += 1;
                }
                dirty.clear();
                continue;
            }
            // Verify whether any remaining system has an unsatisfied dependency cycle.
            let has_ready = ordered.iter().any(|cand| {
                remaining.contains(&cand.system_name)
                    && cand.explicit_after.iter().all(|d| completed.contains(d))
            });
            if !has_ready {
                return Err(VerifierError::DependencyCycle(spec.name.clone()));
            }
            // Fallback unreachable for valid sets since an empty wave accepts the first ready item.
            break;
        }

        for sys in &wave_systems {
            remaining.remove(&sys.system_name);
            completed.insert(sys.system_name.clone());
        }

        let needs_barrier = !wave_dirty.is_empty();
        if needs_barrier {
            sync_barriers_inserted += 1;
            dirty.clear();
        } else {
            dirty.extend(wave_dirty.iter().cloned());
        }

        waves.push(ScheduledWave {
            wave_index: waves.len(),
            systems: wave_systems
                .iter()
                .map(|sys| sys.system_name.clone())
                .collect(),
            reads: wave_reads,
            writes: wave_writes,
            dirty_emitted: wave_dirty,
            followed_by_sync_barrier: needs_barrier,
        });
    }

    // Defensive sanity check: every validated system appears exactly once.
    debug_assert_eq!(completed.len(), system_map.len());

    Ok(WavePlan {
        schedule_name: spec.name.clone(),
        waves,
        sync_barriers_inserted,
        total_systems,
    })
}

/// Convert a [`WavePlan`] back into a [`ScheduleSpec`] with explicit parallel groups
/// and explicit `SyncBarrier`s so it can be independently re-verified.
#[must_use]
pub fn materialize_wave_plan(
    plan: &WavePlan,
    system_map: &BTreeMap<String, &SystemAccessSpec>,
) -> ScheduleSpec {
    let mut out = ScheduleSpec::new(format!("{}_wave_partitioned", plan.schedule_name));
    for wave in &plan.waves {
        if wave.systems.len() > 1 {
            out.parallel_groups.push(wave.systems.clone());
        }
        for name in &wave.systems {
            if let Some(sys) = system_map.get(name) {
                out.steps.push(ScheduleStep::System((*sys).clone()));
            }
        }
        if wave.followed_by_sync_barrier {
            out.steps
                .push(ScheduleStep::SyncBarrier(SyncBarrierSpec::full(format!(
                    "sync_wave_{}",
                    wave.wave_index
                ))));
        }
    }
    out
}

/// Execute a lightweight upstream `bevy::ecs` probe mirroring the schedule's archetypes,
/// deferred dirty markers, and `ApplyDeferred` sync barriers.
#[must_use]
pub fn run_bevy_ecs_soundness_probe(spec: &ScheduleSpec) -> BevyEcsProbeSummary {
    let mut world = World::new();
    world.insert_resource(ProbeCounters::default());

    let archetypes = collect_all_archetypes(spec);
    let mut arch_entities: Vec<Entity> = Vec::with_capacity(archetypes.len());
    for arch in &archetypes {
        let entity = world
            .spawn(AuditedArchetypeComponent {
                name: arch.0.clone(),
            })
            .id();
        arch_entities.push(entity);
    }

    let mut schedule = Schedule::default();
    let mut sys_entities_count = 0usize;
    let mut next_set_idx = 0usize;
    let mut pending_dirty_entities: Vec<Entity> = Vec::new();
    let arch_index: BTreeMap<ArchetypeId, Entity> = archetypes
        .iter()
        .cloned()
        .zip(arch_entities.iter().copied())
        .collect();

    for step in &spec.steps {
        match step {
            ScheduleStep::System(sys) => {
                sys_entities_count += 1;
                let sys_name = sys.system_name.clone();
                let to_dirty: Vec<Entity> = sys
                    .dirty_archetypes()
                    .into_iter()
                    .filter_map(|id| arch_index.get(&id).copied())
                    .collect();
                pending_dirty_entities.extend(to_dirty.iter().copied());

                let cur_set = ProbeStepSet(next_set_idx);
                if next_set_idx > 0 {
                    schedule.configure_sets(cur_set.after(ProbeStepSet(next_set_idx - 1)));
                }
                schedule.add_systems(
                    (move |mut commands: Commands, mut counters: ResMut<'_, ProbeCounters>| {
                        commands.spawn(VerifiedSystemMarker {
                            name: sys_name.clone(),
                        });
                        for entity in &to_dirty {
                            commands.entity(*entity).insert(PendingDirtyMarker);
                        }
                        counters.systems_executed = counters.systems_executed.saturating_add(1);
                    })
                    .in_set(cur_set),
                );
                next_set_idx += 1;
            }
            ScheduleStep::SyncBarrier(barrier) => {
                if barrier.flushes_all_deferred {
                    let to_clear = std::mem::take(&mut pending_dirty_entities);
                    let cur_set = ProbeStepSet(next_set_idx);
                    if next_set_idx > 0 {
                        schedule.configure_sets(cur_set.after(ProbeStepSet(next_set_idx - 1)));
                    }
                    schedule.add_systems(
                        (
                            ApplyDeferred,
                            move |mut commands: Commands, mut counters: ResMut<'_, ProbeCounters>| {
                                for entity in &to_clear {
                                    commands.entity(*entity).remove::<PendingDirtyMarker>();
                                }
                                counters.barriers_executed =
                                    counters.barriers_executed.saturating_add(1);
                            },
                            ApplyDeferred,
                        )
                            .chain()
                            .in_set(cur_set),
                    );
                    next_set_idx += 1;
                }
            }
        }
    }

    // Finalize with an explicit ApplyDeferred after the last step so all spawned
    // system marker entities are materialized deterministically.
    let final_set = ProbeStepSet(next_set_idx);
    if next_set_idx > 0 {
        schedule.configure_sets(final_set.after(ProbeStepSet(next_set_idx - 1)));
    }
    schedule.add_systems(ApplyDeferred.in_set(final_set));
    schedule.run(&mut world);

    // Ensure any dirty markers cleared inside the barrier phase are reflected.
    let mut dirty_query = world.query_filtered::<Entity, With<PendingDirtyMarker>>();
    let remaining_dirty_markers = dirty_query.iter(&world).count();

    let mut sys_query = world.query::<&VerifiedSystemMarker>();
    let system_entities_verified = sys_query.iter(&world).count();
    debug_assert_eq!(system_entities_verified, sys_entities_count);
    let counters = *world.resource::<ProbeCounters>();
    debug_assert_eq!(counters.systems_executed, sys_entities_count);

    // Also confirm archetype entities stayed intact across all deferred flushes.
    let mut arch_query = world.query::<&AuditedArchetypeComponent>();
    let archetype_entities_spawned = arch_query.iter(&world).count();

    BevyEcsProbeSummary {
        archetype_entities_spawned,
        system_entities_verified,
        apply_deferred_barriers_run: counters.barriers_executed,
        remaining_dirty_markers,
    }
}

fn validate_schedule_spec(
    spec: &ScheduleSpec,
) -> Result<BTreeMap<String, &SystemAccessSpec>, VerifierError> {
    let mut system_map: BTreeMap<String, &SystemAccessSpec> = BTreeMap::new();
    let mut barrier_names: BTreeSet<&str> = BTreeSet::new();

    for step in &spec.steps {
        match step {
            ScheduleStep::System(sys) => {
                if system_map.insert(sys.system_name.clone(), sys).is_some() {
                    return Err(VerifierError::DuplicateSystem(sys.system_name.clone()));
                }
            }
            ScheduleStep::SyncBarrier(barrier) => {
                if !barrier_names.insert(barrier.name.as_str()) {
                    return Err(VerifierError::DuplicateBarrier(barrier.name.clone()));
                }
            }
        }
    }

    for sys in system_map.values() {
        for dep in &sys.explicit_after {
            if !system_map.contains_key(dep) {
                return Err(VerifierError::UnknownDependency {
                    system: sys.system_name.clone(),
                    dependency: dep.clone(),
                });
            }
        }
    }

    for group in &spec.parallel_groups {
        for name in group {
            if !system_map.contains_key(name) {
                return Err(VerifierError::UnknownSystemInParallelGroup(name.clone()));
            }
        }
    }

    Ok(system_map)
}

fn check_concurrent_conflicts(
    spec: &ScheduleSpec,
    system_map: &BTreeMap<String, &SystemAccessSpec>,
) -> Vec<ConflictReport> {
    let mut conflicts = Vec::new();

    for group in &spec.parallel_groups {
        if group.len() < 2 {
            continue;
        }
        // Sort names deterministically for canonical pair ordering.
        let mut sorted_names: Vec<&str> = group.iter().map(String::as_str).collect();
        sorted_names.sort_unstable();
        sorted_names.dedup();
        if sorted_names.len() < 2 {
            continue;
        }

        for i in 0..sorted_names.len() {
            let Some(&a) = system_map.get(sorted_names[i]) else {
                continue;
            };
            if a.immediate_structural_mutation {
                conflicts.push(ConflictReport {
                    kind: ConflictKind::ImmediateStructuralInParallel,
                    archetype: ArchetypeId::new("<structural>"),
                    producer: a.system_name.clone(),
                    consumer: sorted_names
                        .iter()
                        .copied()
                        .find(|n| *n != a.system_name)
                        .unwrap_or(&a.system_name)
                        .to_owned(),
                    message: format!(
                        "system '{}' performs an immediate structural mutation inside a parallel wave group",
                        a.system_name
                    ),
                });
            }

            for name_b in sorted_names.iter().skip(i + 1) {
                let Some(&b) = system_map.get(*name_b) else {
                    continue;
                };

                for arch in a.writes.intersection(&b.writes) {
                    conflicts.push(ConflictReport {
                        kind: ConflictKind::ConcurrentWriteWrite,
                        archetype: arch.clone(),
                        producer: a.system_name.clone(),
                        consumer: b.system_name.clone(),
                        message: format!(
                            "concurrent write/write conflict on archetype '{arch}' between '{}' and '{}'",
                            a.system_name, b.system_name
                        ),
                    });
                }

                for arch in a.reads.intersection(&b.writes) {
                    conflicts.push(ConflictReport {
                        kind: ConflictKind::ConcurrentReadWrite,
                        archetype: arch.clone(),
                        producer: b.system_name.clone(),
                        consumer: a.system_name.clone(),
                        message: format!(
                            "concurrent read/write conflict on archetype '{arch}' between writer '{}' and reader '{}'",
                            b.system_name, a.system_name
                        ),
                    });
                }

                for arch in a.writes.intersection(&b.reads) {
                    conflicts.push(ConflictReport {
                        kind: ConflictKind::ConcurrentReadWrite,
                        archetype: arch.clone(),
                        producer: a.system_name.clone(),
                        consumer: b.system_name.clone(),
                        message: format!(
                            "concurrent read/write conflict on archetype '{arch}' between writer '{}' and reader '{}'",
                            a.system_name, b.system_name
                        ),
                    });
                }
            }
        }
    }

    conflicts.sort();
    conflicts.dedup();
    conflicts
}

fn check_residual_conflicts(spec: &ScheduleSpec) -> Vec<ConflictReport> {
    let mut conflicts = Vec::new();
    // Map dirty archetype -> set of upstream systems that emitted deferred events touching it.
    let mut dirty_producers: BTreeMap<ArchetypeId, BTreeSet<String>> = BTreeMap::new();

    for step in &spec.steps {
        match step {
            ScheduleStep::SyncBarrier(barrier) => {
                if barrier.flushes_all_deferred {
                    dirty_producers.clear();
                }
            }
            ScheduleStep::System(sys) => {
                // Check reads and in-place writes against the active unsynced dirty set D.
                for arch in sys.reads.union(&sys.writes) {
                    if let Some(producers) = dirty_producers.get(arch) {
                        for producer in producers {
                            conflicts.push(ConflictReport {
                                kind: ConflictKind::ResidualDirtyRead,
                                archetype: arch.clone(),
                                producer: producer.clone(),
                                consumer: sys.system_name.clone(),
                                message: format!(
                                    "residual conflict (R & D != empty): '{}' accesses archetype '{arch}' dirtied by deferred command from '{}' without an intervening SyncBarrier",
                                    sys.system_name, producer
                                ),
                            });
                        }
                    }
                }

                // Update dirty set D with deferred events emitted by this system.
                for ev in &sys.deferred_events {
                    dirty_producers
                        .entry(ev.archetype.clone())
                        .or_default()
                        .insert(sys.system_name.clone());
                }
            }
        }
    }

    conflicts.sort();
    conflicts.dedup();
    conflicts
}

fn collect_all_archetypes(spec: &ScheduleSpec) -> BTreeSet<ArchetypeId> {
    let mut out = BTreeSet::new();
    for sys in spec.systems() {
        out.extend(sys.reads.iter().cloned());
        out.extend(sys.writes.iter().cloned());
        out.extend(sys.dirty_archetypes());
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn compute_report_digest(
    schedule_name: &str,
    system_count: usize,
    barrier_count: usize,
    archetype_count: usize,
    concurrent_conflicts: &[ConflictReport],
    residual_conflicts: &[ConflictReport],
    wave_plan: &WavePlan,
    wave_plan_verified_sound: bool,
    bevy_probe: &BevyEcsProbeSummary,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    let mix_str = |h: &mut u64, s: &str| {
        mix(h, &(s.len() as u64).to_le_bytes());
        mix(h, s.as_bytes());
    };

    mix_str(&mut hash, schedule_name);
    mix(&mut hash, &(system_count as u64).to_le_bytes());
    mix(&mut hash, &(barrier_count as u64).to_le_bytes());
    mix(&mut hash, &(archetype_count as u64).to_le_bytes());
    mix(
        &mut hash,
        &(concurrent_conflicts.len() as u64).to_le_bytes(),
    );
    for c in concurrent_conflicts {
        mix_str(&mut hash, c.archetype.as_str());
        mix_str(&mut hash, &c.producer);
        mix_str(&mut hash, &c.consumer);
    }
    mix(&mut hash, &(residual_conflicts.len() as u64).to_le_bytes());
    for c in residual_conflicts {
        mix_str(&mut hash, c.archetype.as_str());
        mix_str(&mut hash, &c.producer);
        mix_str(&mut hash, &c.consumer);
    }
    mix(&mut hash, &(wave_plan.waves.len() as u64).to_le_bytes());
    mix(
        &mut hash,
        &(wave_plan.sync_barriers_inserted as u64).to_le_bytes(),
    );
    for w in &wave_plan.waves {
        mix(&mut hash, &(w.wave_index as u64).to_le_bytes());
        mix(&mut hash, &[u8::from(w.followed_by_sync_barrier)]);
        for s in &w.systems {
            mix_str(&mut hash, s);
        }
    }
    mix(&mut hash, &[u8::from(wave_plan_verified_sound)]);
    mix(
        &mut hash,
        &(bevy_probe.archetype_entities_spawned as u64).to_le_bytes(),
    );
    mix(
        &mut hash,
        &(bevy_probe.system_entities_verified as u64).to_le_bytes(),
    );
    mix(
        &mut hash,
        &(bevy_probe.apply_deferred_barriers_run as u64).to_le_bytes(),
    );
    mix(
        &mut hash,
        &(bevy_probe.remaining_dirty_markers as u64).to_le_bytes(),
    );
    hash
}
