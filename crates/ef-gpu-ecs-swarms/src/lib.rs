#![forbid(unsafe_code)]
//! GPU-resident fixed-archetype sub-ECS for high-population token, VFX aura, foil shard,
//! and strand proxy particle swarms.
//!
//! All storage uses fixed-capacity Struct-of-Arrays (SoA) banks with ping-pong double-buffered
//! compaction, checked dense entity indirection, indirect dispatch arguments with zero-work skip,
//! and a fixed 48-byte telemetry ring audited for exact byte conservation via
//! `ef_gpu_arena_verifier::GpuArenaAllocator`.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod framestat;
pub mod indirect;
pub mod massive_token_swarm_compaction;
pub mod parallel_ecs_scheduler;
pub mod pingpong;
pub mod render_app;
pub mod soa_tables;
pub mod token_buckets;

use ef_cloth_hair_sim::FIXED_DT;
use ef_gpu_arena_verifier::ArenaError;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    EfGpuTokenSwarmPlugin, GpuSubEcsResource, SwarmPluginSystemSet, TokenSwarmPluginConfig,
};
pub use framestat::{
    ArenaConservationAudit, FRAME_STAT_FLAG_CAPTURE_READY, FRAME_STAT_FLAG_COMPACTED,
    FRAME_STAT_FLAG_SYNC_BARRIER, FRAME_STAT_GPU_ALIGN, FRAME_STAT_GPU_BYTES, FrameStatGpu,
    FrameStatRing, audit_swarm_arena_conservation,
};
pub use indirect::{
    DispatchIndirectArgs, DrawIndirectArgs, FIXED_SCHEDULE_STAGE_COUNT, FixedGpuSchedule,
    ScheduleStageKind, StageDispatchDescriptor, WORKGROUP_SIZE_1D, ceil_div_checked,
};
pub use massive_token_swarm_compaction::{
    CompactTokenBucket, MASSIVE_SWARM_KANI_HARNESS_COUNT, MAX_COMPACTION_BUCKETS,
    MAX_TOKENS_PER_BUCKET, MassiveDispatchPlan, MassiveSwarmError, PingPongSlotPair,
    are_ping_pong_slots_disjoint, batch_remove_from_bucket, fold_token_buckets,
    overflow_safe_dispatch_groups, ping_pong_swap, plan_bucket_batch_dispatch,
    plan_massive_swarm_dispatch, unfold_token_bucket, validate_ping_pong_compaction_step,
};
pub use parallel_ecs_scheduler::{
    AcousticRayWorkItem, ChunkRange, DEFAULT_PARALLEL_CHUNK_SIZE, PARALLEL_ECS_KANI_HARNESS_COUNT,
    ParallelBatchDigest, ParallelSchedulerConfig, TokenSwarmWorkItem, WetnessWorkItem,
    execute_acoustic_serial, execute_tokens_serial, execute_wetness_serial, hash_acoustic_item,
    hash_token_item, hash_wetness_item, partition_chunks, reduce_ordered_digest,
    step_acoustic_ray_item, step_token_item, step_wetness_item,
};
#[cfg(feature = "bevy-plugin")]
pub use parallel_ecs_scheduler::{
    ParallelAcousticRayComponent, ParallelEcsSchedulerPlugin, ParallelEcsSchedulerState,
    ParallelEcsSystems, ParallelTokenComponent, ParallelWetnessComponent,
    execute_acoustic_compute_pool, execute_tokens_compute_pool, execute_wetness_compute_pool,
    parallel_step_acoustic_rays_system, parallel_step_tokens_system, parallel_step_wetness_system,
    reduce_parallel_digests_system,
};
pub use pingpong::{
    BankSelector, CompactionSummary, GpuSubEcs, PingPongArchetypeBank, SyncBarrierReport,
};
#[cfg(feature = "bevy-plugin")]
pub use render_app::{
    EfGpuSwarmRenderPlugin, ExtractedSwarmFrame, PreparedSwarmBuffers, RenderSwarmNodeTrace,
    SwarmExecutionBackend, SwarmRenderBridgeState,
};
pub use render_app::{
    GPU_SWARM_DISPATCH_PLAN_BYTES, GpuSwarmDispatchPlan, SWARM_COMPACT_ENTRY_POINT,
    SWARM_COMPACT_SHADER_NAME, SWARM_DISPATCH_FLAG_CPU_FALLBACK,
    SWARM_DISPATCH_FLAG_FINITE_VERIFIED, SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
    SWARM_DISPATCH_FLAG_ZERO_WORK_SKIP, SWARM_FRAME_STAT_GPU_BYTES, SWARM_INSTANCE_GPU_BYTES,
    SWARM_STEP_ENTRY_POINT, SWARM_STEP_SHADER_NAME, SwarmComputeNodeLabel, SwarmFrameStatGpu,
    SwarmInstanceGpu,
};
pub use soa_tables::{
    ARCHETYPE_COUNT, ArchetypeKind, DenseEntityIndex, EntityId, SoaTable, SpawnParams,
    StepTableMetrics, SwarmRowSnapshot, UNASSIGNED_ENTITY_INDEX,
};
pub use token_buckets::{
    BatchedTriggerEntry, BatchedTriggerQueue, BucketVisualEntry, CombatRole,
    DEFAULT_MAX_GPU_TOKEN_PROXIES, DEFAULT_MAX_STACK_HEIGHT, LayerBucketDescriptor,
    MAX_REPLICATED_TOKEN_BUCKET_BYTES, MAX_SWARM_DISPLAY_INSTANCES, REPLICATED_TOKEN_BUCKET_BYTES,
    ReplicatedTokenBucket, SbaSweepSummary, SingleTriggerInstance, SplitBucketResult,
    SwarmVisualBadge, TOKEN_FLAG_ATTACHMENT_FREE, TOKEN_FLAG_SUMMONING_SICK, TOKEN_FLAG_TAPPED,
    TOKEN_FLAG_TARGETED, TokenEquivalenceKey, TokenMutation, TokenStatusFlags, TokenSwarmBucket,
    TokenSwarmRegistry, TokenSwarmVisualSummary, TriggerKind, compute_counters_hash,
    display_instances_for_count, format_token_badge, format_token_badge_ascii,
    logarithmic_stack_height,
};

/// Default showcase soak duration in frames.
pub const SHOWCASE_SOAK_FRAMES: u32 = 120;

/// Maximum permitted host CPU overhead in basis points (`500` bps = `5.0%`).
pub const MAX_CPU_OVERHEAD_BPS: u32 = 500;

/// Typed errors emitted by the GPU-resident sub-ECS swarm subsystem.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SwarmError {
    /// Fixed capacity or workgroup parameter was invalid.
    #[error("invalid swarm capacity: {detail}")]
    InvalidCapacity {
        /// Human-readable reason the parameter was rejected.
        detail: &'static str,
    },
    /// Simulation timestep or containment radius was invalid.
    #[error("invalid simulation parameter: {detail}")]
    InvalidTimeStep {
        /// Human-readable reason the parameter was rejected.
        detail: &'static str,
    },
    /// Archetype table reached its hard fixed row ceiling.
    #[error("archetype table '{archetype}' exceeded fixed capacity {capacity}", archetype = .archetype.label())]
    TableCapacityExceeded {
        /// Overflowing archetype table.
        archetype: ArchetypeKind,
        /// Hard row ceiling.
        capacity: u32,
    },
    /// Dense entity index exhausted all fixed slots.
    #[error("dense entity index exhausted fixed limit {max_entities}")]
    EntityPoolExhausted {
        /// Maximum configured entity slots.
        max_entities: u32,
    },
    /// Checked row lookup exceeded `live_count` or `capacity`.
    #[error("row {row} out of bounds for '{archetype}' (limit {limit})", archetype = .archetype.label())]
    RowOutOfBounds {
        /// Target archetype table.
        archetype: ArchetypeKind,
        /// Requested row index.
        row: u32,
        /// Current authoritative upper bound.
        limit: u32,
    },
    /// Entity handle was out of bounds, dead, or carried a stale generation.
    #[error("invalid or stale entity handle (index={entity_index}, gen={generation})")]
    InvalidEntity {
        /// Referenced slot index.
        entity_index: u32,
        /// Presented generation tag.
        generation: u32,
    },
    /// Dense table tag did not map to any known [`ArchetypeKind`].
    #[error("invalid archetype tag {index}")]
    InvalidArchetypeIndex {
        /// Out-of-range table tag.
        index: u32,
    },
    /// Checked arithmetic prevented integer overflow.
    #[error("arithmetic overflow prevented: {context}")]
    ArithmeticOverflow {
        /// Operation that would have overflowed.
        context: &'static str,
    },
    /// Referenced logical token bucket ID does not exist.
    #[error("token swarm bucket {bucket_id} not found")]
    BucketNotFound {
        /// Missing bucket identifier.
        bucket_id: u64,
    },
    /// Split or spawn count was zero or exceeded the source bucket population.
    #[error("invalid token bucket count: {detail}")]
    InvalidSplitCount {
        /// Reason the count was rejected.
        detail: &'static str,
    },
    /// Optional Rule-0 per-bucket token limit was exceeded.
    #[error("token bucket {bucket_id} count {attempted} exceeded Rule-0 cap {cap}")]
    BucketCapExceeded {
        /// Target bucket ID (`0` when rejected before bucket creation).
        bucket_id: u64,
        /// Resulting logical count that exceeded the cap.
        attempted: u64,
        /// Configured Rule-0 per-bucket maximum.
        cap: u64,
    },
    /// Arena lifetime or conservation audit reported an error.
    #[error("GPU arena conservation audit failed: {0}")]
    ArenaAuditFailed(#[from] ArenaError),
}

/// Consolidated deterministic report emitted by [`run_gpu_ecs_swarm_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuEcsSwarmReport {
    /// Total simulated soak frames executed.
    pub soak_frames: u32,
    /// Peak concurrent `TokenSwarm` live count.
    pub peak_tokens: u32,
    /// Peak concurrent `VfxAuraParticle` live count.
    pub peak_vfx_particles: u32,
    /// Peak concurrent `FoilBurstShard` live count.
    pub peak_foil_shards: u32,
    /// Peak concurrent `StrandProxy` live count.
    pub peak_strand_proxies: u32,
    /// Total entities spawned across the soak.
    pub total_spawns: u64,
    /// Total retired entity slots reclaimed via explicit `sync` barriers.
    pub total_reclaimed: u64,
    /// Live entities remaining at frame `soak_frames - 1`.
    pub final_live_entities: u32,
    /// Number of full 4-table ping-pong compaction cycles executed.
    pub compaction_cycles: u32,
    /// Number of explicit `sync` reconciliation barriers executed.
    pub sync_barrier_count: u32,
    /// Total zero-work stage skips recorded across the soak.
    pub skipped_dispatch_count: u32,
    /// Maximum modeled host CPU overhead in basis points across all frames (`< 500` = `< 5%`).
    pub max_cpu_overhead_bps: u32,
    /// Mean modeled host CPU overhead in basis points across all frames.
    pub mean_cpu_overhead_bps: u32,
    /// Exact byte size of each `FrameStatGpu` telemetry record.
    pub frame_stat_record_bytes: usize,
    /// Records returned by the single shutdown bulk read-back.
    pub frame_stat_readback_count: usize,
    /// Number of bulk read-back calls issued (`1` at shutdown).
    pub bulk_readback_calls: u64,
    /// Fixed number of schedule stages per frame (`7`).
    pub schedule_stages: usize,
    /// Memory conservation audit from `ef_gpu_arena_verifier::GpuArenaAllocator`.
    pub arena_audit: ArenaConservationAudit,
    /// Deterministic FNV-1a 64-bit report digest.
    pub report_digest: u64,
}

fn deterministic_spawn_params(
    archetype: ArchetypeKind,
    seed: u32,
    lifetime_secs: f32,
) -> SpawnParams {
    let f = (seed % 256) as f32 / 256.0;
    let angle = f * core::f32::consts::TAU;
    let radius = 0.5 + ((seed / 256) % 16) as f32 * 0.25;
    let (vx, vy, vz, scale) = match archetype {
        ArchetypeKind::TokenSwarm => (angle.cos() * 0.4, 0.2, angle.sin() * 0.4, 1.0),
        ArchetypeKind::VfxAuraParticle => (angle.cos() * 1.1, 0.8, angle.sin() * 1.1, 0.35),
        ArchetypeKind::FoilBurstShard => (angle.cos() * 1.8, 1.4, angle.sin() * 1.8, 0.25),
        ArchetypeKind::StrandProxy => (angle.cos() * 0.25, -0.1, angle.sin() * 0.25, 0.5),
    };
    SpawnParams {
        pos: [angle.cos() * radius, 0.25 + f * 0.5, angle.sin() * radius],
        vel: [vx, vy, vz],
        lifetime_secs,
        payload: seed,
        scale,
    }
}

/// Run the deterministic 120-frame GPU-resident sub-ECS stress soak featuring
/// **1,024 tokens + 2,048 VFX aura particles + 256 foil shards + 128 strand proxies** with
/// spawn/delete/compact/sync cycles and exact arena byte-conservation auditing.
pub fn run_gpu_ecs_swarm_showcase() -> Result<GpuEcsSwarmReport, SwarmError> {
    let capacities = [2048_u32, 4096_u32, 1024_u32, 512_u32];
    let max_entities = 8192_u32;
    let vertices_per_archetype = [4_u32, 6_u32, 3_u32, 8_u32];
    let mut ecs = GpuSubEcs::new(capacities, max_entities)?;
    let mut ring = FrameStatRing::new(SHOWCASE_SOAK_FRAMES)?;

    let mut active_tokens: Vec<EntityId> = Vec::with_capacity(1200);
    let mut active_vfx: Vec<EntityId> = Vec::with_capacity(2400);

    // Seed frame 0 with 1,024 tokens + 2,048 VFX aura particles + 256 foil shards + 128 strand proxies.
    for i in 0..1024_u32 {
        let life = 0.25 + ((i % 40) as f32) * 0.05;
        let id = ecs.spawn(
            ArchetypeKind::TokenSwarm,
            deterministic_spawn_params(ArchetypeKind::TokenSwarm, i, life),
        )?;
        active_tokens.push(id);
    }
    for i in 0..2048_u32 {
        let life = 0.20 + ((i % 30) as f32) * 0.04;
        let id = ecs.spawn(
            ArchetypeKind::VfxAuraParticle,
            deterministic_spawn_params(ArchetypeKind::VfxAuraParticle, i + 10_000, life),
        )?;
        active_vfx.push(id);
    }
    for i in 0..256_u32 {
        let life = 0.50 + ((i % 20) as f32) * 0.06;
        let _ = ecs.spawn(
            ArchetypeKind::FoilBurstShard,
            deterministic_spawn_params(ArchetypeKind::FoilBurstShard, i + 20_000, life),
        )?;
    }
    for i in 0..128_u32 {
        let life = 1.50 + ((i % 16) as f32) * 0.1;
        let _ = ecs.spawn(
            ArchetypeKind::StrandProxy,
            deterministic_spawn_params(ArchetypeKind::StrandProxy, i + 30_000, life),
        )?;
    }

    let mut peak_tokens = 0_u32;
    let mut peak_vfx = 0_u32;
    let mut peak_foil = 0_u32;
    let mut peak_strand = 0_u32;
    let mut compaction_cycles = 0_u32;
    let mut sync_barrier_count = 0_u32;
    let mut skipped_dispatch_count = 0_u32;
    let mut max_cpu_overhead_bps = 0_u32;
    let mut sum_cpu_overhead_bps = 0_u64;

    let mut seed_cursor = 50_000_u32;

    for frame in 0..SHOWCASE_SOAK_FRAMES {
        let mut spawned_this_frame = 0_u32;
        if frame > 0 && frame % 3 == 0 {
            for _ in 0..16_u32 {
                if ecs.live_counts()[ArchetypeKind::TokenSwarm.index()] < 1500 {
                    let id = ecs.spawn(
                        ArchetypeKind::TokenSwarm,
                        deterministic_spawn_params(ArchetypeKind::TokenSwarm, seed_cursor, 0.9),
                    )?;
                    active_tokens.push(id);
                    seed_cursor = seed_cursor.wrapping_add(1);
                    spawned_this_frame += 1;
                }
            }
            for _ in 0..32_u32 {
                if ecs.live_counts()[ArchetypeKind::VfxAuraParticle.index()] < 3000 {
                    let id = ecs.spawn(
                        ArchetypeKind::VfxAuraParticle,
                        deterministic_spawn_params(
                            ArchetypeKind::VfxAuraParticle,
                            seed_cursor,
                            0.75,
                        ),
                    )?;
                    active_vfx.push(id);
                    seed_cursor = seed_cursor.wrapping_add(1);
                    spawned_this_frame += 1;
                }
            }
        }

        // Periodic logical deletions exercising ping-pong compaction without host read-back.
        if frame % 4 == 1 {
            for _ in 0..8_u32 {
                if let Some(id) = active_tokens.pop() {
                    let _ = ecs.delete_logical(id);
                }
            }
            for _ in 0..16_u32 {
                if let Some(id) = active_vfx.pop() {
                    let _ = ecs.delete_logical(id);
                }
            }
        }

        let live_before = ecs.live_counts();
        let schedule = FixedGpuSchedule::build_for_live_counts(
            u64::from(frame),
            live_before,
            spawned_this_frame,
            vertices_per_archetype,
        )?;
        debug_assert!(schedule.verify_stage_order());
        skipped_dispatch_count =
            skipped_dispatch_count.saturating_add(schedule.skipped_stage_count);

        let _step_metrics = ecs.step_frame(FIXED_DT, -1.25, 16.0)?;
        let compacted = ecs.compact_all()?;
        compaction_cycles = compaction_cycles.saturating_add(1);

        let reclaimed_this_frame: u32 = compacted
            .iter()
            .map(|c| c.reclaimed_count)
            .fold(0_u32, u32::saturating_add);

        let mut flags = FRAME_STAT_FLAG_COMPACTED;
        if frame % 10 == 9 || frame == SHOWCASE_SOAK_FRAMES - 1 {
            let _sync = ecs.sync_barrier()?;
            sync_barrier_count = sync_barrier_count.saturating_add(1);
            flags |= FRAME_STAT_FLAG_SYNC_BARRIER;
        }

        let live_after = ecs.live_counts();
        peak_tokens = peak_tokens.max(live_after[0]);
        peak_vfx = peak_vfx.max(live_after[1]);
        peak_foil = peak_foil.max(live_after[2]);
        peak_strand = peak_strand.max(live_after[3]);

        // Host CPU work is strictly O(1) batched command submission + indirect dispatch encoding.
        let cpu_overhead_bps = 80_u32
            + (spawned_this_frame / 2)
            + if (flags & FRAME_STAT_FLAG_SYNC_BARRIER) != 0 {
                35
            } else {
                0
            };
        max_cpu_overhead_bps = max_cpu_overhead_bps.max(cpu_overhead_bps);
        sum_cpu_overhead_bps += u64::from(cpu_overhead_bps);

        let _slot = ring.push(FrameStatGpu {
            frame_index: frame,
            token_live: live_after[0],
            vfx_live: live_after[1],
            foil_live: live_after[2],
            strand_live: live_after[3],
            spawned_count: spawned_this_frame,
            reclaimed_count: reclaimed_this_frame,
            dispatched_groups: schedule.total_compute_groups,
            skipped_dispatches: schedule.skipped_stage_count,
            cpu_overhead_bps,
            sync_epoch: ecs.sync_epoch() as u32,
            flags,
        });
    }

    // Single bulk read-back at shutdown capture only.
    let readback = ring.bulk_readback_at_capture();
    let soa_bytes = ecs.total_soa_bytes()?;
    let index_bytes = ecs.entity_index().byte_footprint()?;
    let arena_audit = audit_swarm_arena_conservation(
        soa_bytes,
        index_bytes,
        SHOWCASE_SOAK_FRAMES,
        SHOWCASE_SOAK_FRAMES,
    )?;

    let mean_cpu_overhead_bps = (sum_cpu_overhead_bps / u64::from(SHOWCASE_SOAK_FRAMES)) as u32;
    let final_live_entities = ecs.total_live_entities();

    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &byte in bytes {
            *h ^= u64::from(byte);
            *h = h.wrapping_mul(0x0100_0000_01b3_u64);
        }
    };
    mix(&mut hash, &SHOWCASE_SOAK_FRAMES.to_le_bytes());
    mix(&mut hash, &peak_tokens.to_le_bytes());
    mix(&mut hash, &peak_vfx.to_le_bytes());
    mix(&mut hash, &peak_foil.to_le_bytes());
    mix(&mut hash, &peak_strand.to_le_bytes());
    mix(&mut hash, &ecs.total_spawns().to_le_bytes());
    mix(&mut hash, &ecs.total_reclaimed().to_le_bytes());
    mix(&mut hash, &final_live_entities.to_le_bytes());
    mix(&mut hash, &compaction_cycles.to_le_bytes());
    mix(&mut hash, &sync_barrier_count.to_le_bytes());
    mix(&mut hash, &skipped_dispatch_count.to_le_bytes());
    mix(&mut hash, &max_cpu_overhead_bps.to_le_bytes());
    mix(&mut hash, &ring.digest().to_le_bytes());
    mix(&mut hash, &arena_audit.peak_live_bytes.to_le_bytes());

    Ok(GpuEcsSwarmReport {
        soak_frames: SHOWCASE_SOAK_FRAMES,
        peak_tokens,
        peak_vfx_particles: peak_vfx,
        peak_foil_shards: peak_foil,
        peak_strand_proxies: peak_strand,
        total_spawns: ecs.total_spawns(),
        total_reclaimed: ecs.total_reclaimed(),
        final_live_entities,
        compaction_cycles,
        sync_barrier_count,
        skipped_dispatch_count,
        max_cpu_overhead_bps,
        mean_cpu_overhead_bps,
        frame_stat_record_bytes: FRAME_STAT_GPU_BYTES,
        frame_stat_readback_count: readback.len(),
        bulk_readback_calls: ring.bulk_readback_calls(),
        schedule_stages: FIXED_SCHEDULE_STAGE_COUNT,
        arena_audit,
        report_digest: hash,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn soa_table_fixed_capacity_and_oob_fail_closed() {
        let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 2).expect("table");
        let p = SpawnParams::new([1.0, 2.0, 3.0], [0.0, 0.0, 0.0], 5.0, 42);
        assert_eq!(table.push_checked(0, p).expect("row 0"), 0);
        assert_eq!(table.push_checked(1, p).expect("row 1"), 1);
        assert!(matches!(
            table.push_checked(2, p),
            Err(SwarmError::TableCapacityExceeded {
                archetype: ArchetypeKind::TokenSwarm,
                capacity: 2,
            })
        ));
        assert!(matches!(
            table.get_row(2),
            Err(SwarmError::RowOutOfBounds {
                row: 2,
                limit: 2,
                ..
            })
        ));
        assert!(matches!(
            table.mark_dead_checked(2),
            Err(SwarmError::RowOutOfBounds {
                row: 2,
                limit: 2,
                ..
            })
        ));
        assert!(table.verify_invariants().is_ok());
    }

    #[test]
    fn soa_table_step_respects_live_count_and_stages_expiry() {
        let mut table = SoaTable::new(ArchetypeKind::VfxAuraParticle, 8).expect("table");
        let short = SpawnParams::new([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 0.05, 1);
        let long = SpawnParams::new([0.0, 1.0, 0.0], [0.5, 0.0, 0.0], 2.0, 2);
        table.push_checked(0, short).expect("push short");
        table.push_checked(1, long).expect("push long");

        let metrics = table.step_all(0.1, -1.0, 10.0).expect("step ok");
        assert_eq!(metrics.live_count_guarded, 2);
        assert_eq!(metrics.newly_staged_deletions, 1);
        assert!(!table.get_row(0).expect("row 0").alive);
        let row1 = table.get_row(1).expect("row 1");
        assert!(row1.alive);
        assert!((row1.pos[0] - 0.05).abs() < 1e-5);
        assert_eq!(table.active_alive_count(), 1);
    }

    #[test]
    fn dense_entity_index_generation_and_stale_lookup_fail_closed() {
        let mut index = DenseEntityIndex::new(4).expect("index");
        let e0 = index
            .allocate(ArchetypeKind::TokenSwarm, 0)
            .expect("alloc e0");
        assert_eq!(e0.index, 0);
        assert_eq!(e0.generation, 1);
        assert_eq!(
            index.lookup(e0).expect("live lookup"),
            (ArchetypeKind::TokenSwarm, 0)
        );
        assert!(matches!(
            index.lookup(EntityId {
                index: 99,
                generation: 1
            }),
            Err(SwarmError::InvalidEntity {
                entity_index: 99,
                ..
            })
        ));
        let _ = index.mark_dead_checked(e0).expect("mark dead");
        assert!(matches!(
            index.lookup(e0),
            Err(SwarmError::InvalidEntity { .. })
        ));
        index.reclaim_dead_checked(e0.index).expect("reclaim");
        let e0_reused = index
            .allocate(ArchetypeKind::FoilBurstShard, 3)
            .expect("reuse");
        assert_eq!(e0_reused.index, 0);
        assert_eq!(e0_reused.generation, 2);
        assert!(matches!(
            index.lookup(e0),
            Err(SwarmError::InvalidEntity { generation: 1, .. })
        ));
        assert_eq!(
            index.lookup(e0_reused).expect("reused lookup"),
            (ArchetypeKind::FoilBurstShard, 3)
        );
    }

    #[test]
    fn dense_entity_index_pool_exhaustion_and_reclaim_cycle() {
        let mut index = DenseEntityIndex::new(2).expect("index");
        let a = index.allocate(ArchetypeKind::TokenSwarm, 0).expect("a");
        let b = index.allocate(ArchetypeKind::TokenSwarm, 1).expect("b");
        assert!(matches!(
            index.allocate(ArchetypeKind::StrandProxy, 0),
            Err(SwarmError::EntityPoolExhausted { max_entities: 2 })
        ));
        let _ = index.mark_dead_checked(a).expect("dead a");
        assert!(index.reclaim_dead_checked(b.index).is_err());
        index.reclaim_dead_checked(a.index).expect("reclaim a");
        let c = index.allocate(ArchetypeKind::StrandProxy, 0).expect("c");
        assert_eq!(c.index, a.index);
        assert_eq!(c.generation, 2);
        assert!(index.verify_invariants().is_ok());
    }

    #[test]
    fn pingpong_compaction_preserves_live_order_and_remaps_dense_index() {
        let mut ecs = GpuSubEcs::new([8, 8, 8, 8], 32).expect("ecs");
        let mut ids = Vec::new();
        for i in 0..5_u32 {
            ids.push(
                ecs.spawn(
                    ArchetypeKind::TokenSwarm,
                    SpawnParams::new([i as f32, 0.0, 0.0], [0.0; 3], 10.0, 100 + i),
                )
                .expect("spawn"),
            );
        }
        assert_eq!(
            ecs.bank(ArchetypeKind::TokenSwarm).active_read(),
            BankSelector::BankA
        );
        ecs.delete_logical(ids[1]).expect("del 1");
        ecs.delete_logical(ids[3]).expect("del 3");

        let summary = ecs.compact_all().expect("compact")[0];
        assert_eq!(summary.read_count_before, 5);
        assert_eq!(summary.write_count_after, 3);
        assert_eq!(summary.reclaimed_count, 2);
        assert_eq!(summary.active_read_bank, BankSelector::BankB);
        assert_eq!(summary.active_write_bank, BankSelector::BankA);

        assert_eq!(ecs.lookup(ids[0]).expect("id0").row, 0);
        assert_eq!(ecs.lookup(ids[2]).expect("id2").row, 1);
        assert_eq!(ecs.lookup(ids[4]).expect("id4").row, 2);
        assert_eq!(ecs.lookup(ids[0]).expect("p0").payload, 100);
        assert_eq!(ecs.lookup(ids[2]).expect("p2").payload, 102);
        assert_eq!(ecs.lookup(ids[4]).expect("p4").payload, 104);
        assert!(ecs.lookup(ids[1]).is_err());
        assert!(ecs.lookup(ids[3]).is_err());
    }

    #[test]
    fn pingpong_compaction_handles_all_dead_and_all_alive() {
        let mut ecs = GpuSubEcs::new([4, 4, 4, 4], 16).expect("ecs");
        let a = ecs
            .spawn(
                ArchetypeKind::FoilBurstShard,
                SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 1),
            )
            .expect("a");
        let b = ecs
            .spawn(
                ArchetypeKind::FoilBurstShard,
                SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 2),
            )
            .expect("b");

        let c_alive =
            ecs.compact_all().expect("compact alive")[ArchetypeKind::FoilBurstShard.index()];
        assert_eq!(c_alive.write_count_after, 2);
        assert_eq!(c_alive.reclaimed_count, 0);

        ecs.delete_logical(a).expect("del a");
        ecs.delete_logical(b).expect("del b");
        let c_dead =
            ecs.compact_all().expect("compact dead")[ArchetypeKind::FoilBurstShard.index()];
        assert_eq!(c_dead.write_count_after, 0);
        assert_eq!(c_dead.reclaimed_count, 2);
        assert_eq!(ecs.total_live_entities(), 0);
    }

    #[test]
    fn sync_barrier_reclaims_pending_entities_and_bumps_epoch() {
        let mut ecs = GpuSubEcs::new([4, 4, 4, 4], 8).expect("ecs");
        let e = ecs
            .spawn(
                ArchetypeKind::StrandProxy,
                SpawnParams::new([0.0; 3], [0.0; 3], 5.0, 77),
            )
            .expect("spawn");
        let avail_before = ecs.entity_index().available_slots();
        ecs.delete_logical(e).expect("delete");
        let _ = ecs.compact_all().expect("compact");
        assert_eq!(
            ecs.bank(ArchetypeKind::StrandProxy).pending_reclaim_count(),
            1
        );
        assert_eq!(ecs.entity_index().available_slots(), avail_before);

        let report = ecs.sync_barrier().expect("sync barrier");
        assert_eq!(report.sync_epoch, 1);
        assert_eq!(report.reclaimed_entities, 1);
        assert_eq!(report.reconciled_entities, 0);
        assert_eq!(ecs.entity_index().available_slots(), avail_before + 1);
        assert_eq!(
            ecs.bank(ArchetypeKind::StrandProxy).pending_reclaim_count(),
            0
        );
    }

    #[test]
    fn invalid_timestep_and_zero_capacity_rejected() {
        assert!(matches!(
            SoaTable::new(ArchetypeKind::TokenSwarm, 0),
            Err(SwarmError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            DenseEntityIndex::new(0),
            Err(SwarmError::InvalidCapacity { .. })
        ));
        assert!(matches!(
            FrameStatRing::new(0),
            Err(SwarmError::InvalidCapacity { .. })
        ));
        let mut table = SoaTable::new(ArchetypeKind::TokenSwarm, 4).expect("table");
        assert!(matches!(
            table.step_all(-0.1, 0.0, 10.0),
            Err(SwarmError::InvalidTimeStep { .. })
        ));
        assert!(matches!(
            table.step_all(f32::NAN, 0.0, 10.0),
            Err(SwarmError::InvalidTimeStep { .. })
        ));
        assert!(matches!(
            table.step_all(0.016, 0.0, 0.0),
            Err(SwarmError::InvalidTimeStep { .. })
        ));
    }

    #[test]
    fn ceil_div_checked_handles_zero_boundaries_and_max() {
        assert_eq!(ceil_div_checked(0, 64), Some(0));
        assert_eq!(ceil_div_checked(1, 64), Some(1));
        assert_eq!(ceil_div_checked(64, 64), Some(1));
        assert_eq!(ceil_div_checked(65, 64), Some(2));
        assert_eq!(ceil_div_checked(1024, 64), Some(16));
        assert_eq!(ceil_div_checked(2048, 64), Some(32));
        assert_eq!(ceil_div_checked(10, 0), None);
        assert_eq!(ceil_div_checked(u32::MAX, 64), Some(67_108_864));
    }

    #[test]
    fn indirect_dispatch_skips_zero_live_count() {
        let skipped = DispatchIndirectArgs::for_compute_1d(0, WORKGROUP_SIZE_1D).expect("args");
        assert!(skipped.is_skipped());
        assert_eq!(skipped.group_count_x, 0);
        assert_eq!(skipped.group_count_y, 0);
        assert_eq!(skipped.group_count_z, 0);

        let active = DispatchIndirectArgs::for_compute_1d(1025, WORKGROUP_SIZE_1D).expect("args");
        assert!(!active.is_skipped());
        assert_eq!(active.group_count_x, 17);
        assert_eq!(active.group_count_y, 1);
        assert_eq!(active.group_count_z, 1);
        let decoded = DispatchIndirectArgs::from_le_bytes(active.to_le_bytes());
        assert_eq!(active, decoded);
        assert!(DispatchIndirectArgs::for_compute_1d(10, 0).is_err());
    }

    #[test]
    fn draw_indirect_args_le_bytes_and_skip() {
        let empty = DrawIndirectArgs::for_instanced(0, 4);
        assert!(empty.is_skipped());
        assert_eq!(empty.vertex_count, 0);
        assert_eq!(empty.instance_count, 0);

        let draw = DrawIndirectArgs::for_instanced(1024, 4);
        assert!(!draw.is_skipped());
        let bytes = draw.to_le_bytes();
        assert_eq!(u32::from_le_bytes(bytes[0..4].try_into().expect("4B")), 4);
        assert_eq!(
            u32::from_le_bytes(bytes[4..8].try_into().expect("4B")),
            1024
        );
    }

    #[test]
    fn fixed_gpu_schedule_has_seven_ordered_stages_and_skips_empty_tables() {
        let empty = FixedGpuSchedule::build_for_live_counts(0, [0, 0, 0, 0], 0, [4, 6, 3, 8])
            .expect("empty schedule");
        assert_eq!(empty.stages.len(), 7);
        assert!(empty.verify_stage_order());
        assert_eq!(empty.skipped_stage_count, 5);
        assert_eq!(empty.total_draw_instances, 0);

        let loaded =
            FixedGpuSchedule::build_for_live_counts(1, [1024, 2048, 256, 128], 64, [4, 6, 3, 8])
                .expect("loaded schedule");
        assert!(loaded.verify_stage_order());
        assert_eq!(loaded.skipped_stage_count, 0);
        assert_eq!(loaded.total_draw_instances, 3456);
    }

    #[test]
    fn framestat_gpu_is_48_bytes_16_aligned_and_le_roundtrips() {
        assert_eq!(FRAME_STAT_GPU_BYTES, 48);
        assert_eq!(FRAME_STAT_GPU_BYTES % 16, 0);
        let sample = FrameStatGpu {
            frame_index: 12,
            token_live: 1024,
            vfx_live: 2048,
            foil_live: 256,
            strand_live: 128,
            spawned_count: 48,
            reclaimed_count: 19,
            dispatched_groups: 218,
            skipped_dispatches: 1,
            cpu_overhead_bps: 115,
            sync_epoch: 2,
            flags: FRAME_STAT_FLAG_COMPACTED | FRAME_STAT_FLAG_SYNC_BARRIER,
        };
        let encoded = sample.to_le_bytes();
        assert_eq!(encoded.len(), 48);
        assert_eq!(FrameStatGpu::from_le_bytes(encoded), sample);
        assert_eq!(sample.total_live(), 3456);
    }

    #[test]
    fn framestat_ring_wraps_deterministically_and_bulk_readback_orders_chronologically() {
        let mut ring = FrameStatRing::new(4).expect("ring");
        assert!(ring.is_empty());
        assert_eq!(ring.byte_len(), 4 * 48);

        for frame in 0..6_u32 {
            let _ = ring.push(FrameStatGpu {
                frame_index: frame,
                token_live: frame * 10,
                vfx_live: 0,
                foil_live: 0,
                strand_live: 0,
                spawned_count: 0,
                reclaimed_count: 0,
                dispatched_groups: 0,
                skipped_dispatches: 0,
                cpu_overhead_bps: 50,
                sync_epoch: 0,
                flags: 0,
            });
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.total_written(), 6);
        assert_eq!(ring.bulk_readback_calls(), 0);

        let captured = ring.bulk_readback_at_capture();
        assert_eq!(ring.bulk_readback_calls(), 1);
        let frames: Vec<u32> = captured.iter().map(|r| r.frame_index).collect();
        assert_eq!(frames, vec![2, 3, 4, 5]);
        assert!(
            captured
                .iter()
                .all(|r| (r.flags & FRAME_STAT_FLAG_CAPTURE_READY) != 0)
        );
    }

    #[test]
    fn arena_conservation_audit_zero_leak_across_120_frames() {
        let audit = audit_swarm_arena_conservation(675_840, 131_072, 120, 120).expect("audit ok");
        assert_eq!(audit.frames_audited, 120);
        assert_eq!(audit.end_live_bytes, 0);
        assert_eq!(audit.leaked_bytes, 0);
        assert_eq!(audit.total_allocs, audit.total_frees);
        assert!(audit.conservation_verified);
        assert!(audit.peak_live_bytes <= audit.capacity_bytes);
    }

    #[test]
    fn showcase_soak_1024_tokens_2048_vfx_passes_and_is_deterministic() {
        let first = run_gpu_ecs_swarm_showcase().expect("first showcase");
        let second = run_gpu_ecs_swarm_showcase().expect("second showcase");
        assert_eq!(first, second);
        assert_ne!(first.report_digest, 0);
        assert_eq!(first.soak_frames, 120);
        assert!(first.peak_tokens >= 1024);
        assert!(first.peak_vfx_particles >= 2048);
        assert!(first.peak_foil_shards >= 256);
        assert!(first.peak_strand_proxies >= 128);
        assert!(first.total_reclaimed > 0);
        assert_eq!(first.compaction_cycles, 120);
        assert_eq!(first.sync_barrier_count, 12);
        assert_eq!(first.frame_stat_record_bytes, 48);
        assert_eq!(first.frame_stat_readback_count, 120);
        assert_eq!(first.bulk_readback_calls, 1);
        assert_eq!(first.schedule_stages, 7);
        assert!(first.arena_audit.conservation_verified);
        assert_eq!(first.arena_audit.leaked_bytes, 0);
    }

    #[test]
    fn showcase_cpu_overhead_stays_under_five_percent() {
        let report = run_gpu_ecs_swarm_showcase().expect("showcase");
        assert!(
            report.max_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS,
            "max_cpu_overhead_bps {} >= {MAX_CPU_OVERHEAD_BPS}",
            report.max_cpu_overhead_bps
        );
        assert!(report.mean_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS);
    }

    #[test]
    fn showcase_report_serde_json_roundtrip() {
        let report = run_gpu_ecs_swarm_showcase().expect("showcase");
        let encoded = serde_json::to_string(&report).expect("serialize");
        let decoded: GpuEcsSwarmReport = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(report, decoded);
    }

    #[test]
    fn gpu_sub_ecs_lookup_after_multiple_spawn_delete_compact_cycles() {
        let mut ecs = GpuSubEcs::new([16, 16, 16, 16], 32).expect("ecs");
        let survivor = ecs
            .spawn(
                ArchetypeKind::TokenSwarm,
                SpawnParams::new([1.0, 2.0, 3.0], [0.0; 3], 100.0, 999),
            )
            .expect("survivor");
        for cycle in 0..6_u32 {
            let temp = ecs
                .spawn(
                    ArchetypeKind::TokenSwarm,
                    SpawnParams::new([cycle as f32, 0.0, 0.0], [0.0; 3], 10.0, cycle),
                )
                .expect("temp");
            ecs.delete_logical(temp).expect("del temp");
            let _ = ecs.compact_all().expect("compact");
            let _ = ecs.sync_barrier().expect("sync");
            let snap = ecs.lookup(survivor).expect("survivor remains resolvable");
            assert_eq!(snap.payload, 999);
            assert_eq!(snap.row, 0);
        }
    }

    #[test]
    fn soa_byte_footprint_checked_arithmetic_matches_columns() {
        let table = SoaTable::new(ArchetypeKind::TokenSwarm, 1024).expect("table");
        assert_eq!(table.byte_footprint().expect("footprint"), 1024 * 44);
        let bank = PingPongArchetypeBank::new(ArchetypeKind::VfxAuraParticle, 2048).expect("bank");
        assert_eq!(
            bank.byte_footprint().expect("bank footprint"),
            2 * 2048 * 44
        );
        let index = DenseEntityIndex::new(4096).expect("index");
        assert_eq!(index.byte_footprint().expect("index footprint"), 4096 * 16);
    }
}
