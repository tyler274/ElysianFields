//! `AsyncComputeTaskPool` parallel swarm batching and GPU compute telemetry hooks
//! for `ef-bevy-renderer`.
//!
//! Partitions [`SwarmInstanceGpu`] arrays into fixed-size deterministic batches,
//! dispatches validation + byte-digesting across Bevy's [`AsyncComputeTaskPool`]
//! when initialized (falling back cleanly to inline single-threaded execution in
//! minimal headless CI apps or single-threaded `wasm32-unknown-unknown`), and
//! records consolidated telemetry in [`SwarmComputeTelemetry`].

use bevy::prelude::{Res, ResMut, Resource};
use bevy::tasks::AsyncComputeTaskPool;
use ef_gpu_ecs_swarms::{
    GpuSwarmDispatchPlan, SWARM_COMPACT_SHADER_NAME, SWARM_DISPATCH_FLAG_CPU_FALLBACK,
    SWARM_DISPATCH_FLAG_FINITE_VERIFIED, SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
    SWARM_INSTANCE_GPU_BYTES, SWARM_STEP_SHADER_NAME, SwarmComputeNodeLabel, SwarmFrameStatGpu,
    SwarmInstanceGpu, WORKGROUP_SIZE_1D, ceil_div_checked,
};
use serde::{Deserialize, Serialize};

use crate::RendererTelemetry;

/// Default batch size used when partitioning swarm instances across `AsyncComputeTaskPool`.
pub const DEFAULT_SWARM_BATCH_SIZE: usize = 2048;

/// Deterministic summary produced for one swarm instance batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmBatchSummary {
    /// Zero-based chunk index inside the parent dispatch.
    pub batch_index: usize,
    /// Total instances examined in this chunk.
    pub instance_count: usize,
    /// Count of instances carrying `alive_flag != 0`.
    pub alive_count: usize,
    /// Count of instances rejected for non-finite (`NaN`/`Inf`) float lanes.
    pub non_finite_count: usize,
    /// Packed byte length of this batch (`instance_count * 48`).
    pub packed_bytes: usize,
    /// Deterministic FNV-1a 64-bit digest over packed little-endian bytes.
    pub batch_digest: u64,
}

/// Consolidated result of parallel or inline swarm batching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmBatchResult {
    /// Total input instances processed.
    pub total_instances: usize,
    /// Total instances with `alive_flag != 0`.
    pub alive_instances: usize,
    /// Total non-finite (`NaN`/`Inf`) instances detected.
    pub non_finite_instances: usize,
    /// Exact packed payload byte length (`total_instances * 48`).
    pub packed_bytes: usize,
    /// Number of batches executed.
    pub batch_count: usize,
    /// Indirect compute workgroups required (`ceil(total_instances / 64)`).
    pub compute_workgroups_x: u32,
    /// `true` when dispatched through an initialized Bevy `AsyncComputeTaskPool`.
    pub used_async_pool: bool,
    /// Per-batch summaries in deterministic ascending `batch_index` order.
    pub batches: Vec<SwarmBatchSummary>,
    /// Order-sensitive combined FNV-1a 64-bit digest across all batches.
    pub combined_digest: u64,
}

/// Live Bevy resource capturing GPU compute dispatch and `AsyncComputeTaskPool` telemetry.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmComputeTelemetry {
    /// Whether `SwarmComputeNodeLabel` compute nodes were registered inside `RenderApp`.
    pub render_app_compute_registered: bool,
    /// Whether headless CPU fallback is active (`!render_app_compute_registered`).
    pub render_app_fallback_active: bool,
    /// Ordered shader stems referenced by registered compute nodes.
    pub registered_shaders: Vec<String>,
    /// Total `AsyncComputeTaskPool` or inline batch runs recorded.
    pub compute_runs: u64,
    /// Total individual chunks processed across all runs.
    pub compute_batches_dispatched: u64,
    /// Total zero-work batches skipped (`total_instances == 0`).
    pub skipped_zero_work_batches: u64,
    /// Cumulative instances packed across all runs.
    pub total_instances_packed: u64,
    /// Cumulative compute workgroups dispatched across all runs.
    pub total_workgroups_dispatched: u64,
    /// Cumulative non-finite (`NaN`/`Inf`) rejections observed.
    pub nan_or_inf_rejected: u64,
    /// Count of runs where exact token/instance count conservation passed.
    pub conservations_verified: u64,
    /// Whether the most recent batch run executed on an initialized `AsyncComputeTaskPool`.
    pub last_used_async_pool: bool,
    /// Most recent FNV-1a 64-bit combined batch digest.
    pub last_batch_digest: u64,
    /// Most recent 64-byte dispatch header.
    pub last_dispatch_plan: Option<GpuSwarmDispatchPlan>,
    /// Most recent 48-byte swarm frame telemetry record.
    pub last_frame_stat: Option<SwarmFrameStatGpu>,
}

impl Default for SwarmComputeTelemetry {
    fn default() -> Self {
        Self {
            render_app_compute_registered: false,
            render_app_fallback_active: true,
            registered_shaders: vec![
                SWARM_STEP_SHADER_NAME.to_owned(),
                SWARM_COMPACT_SHADER_NAME.to_owned(),
            ],
            compute_runs: 0,
            compute_batches_dispatched: 0,
            skipped_zero_work_batches: 0,
            total_instances_packed: 0,
            total_workgroups_dispatched: 0,
            nan_or_inf_rejected: 0,
            conservations_verified: 0,
            last_used_async_pool: false,
            last_batch_digest: 0,
            last_dispatch_plan: None,
            last_frame_stat: None,
        }
    }
}

impl SwarmComputeTelemetry {
    /// Record the outcome of one [`batch_process_swarm_instances`] invocation.
    pub fn record_batch_result(
        &mut self,
        result: &SwarmBatchResult,
        frame_index: u32,
        vertices_per_instance: u32,
    ) {
        self.compute_runs = self.compute_runs.saturating_add(1);
        self.compute_batches_dispatched = self
            .compute_batches_dispatched
            .saturating_add(result.batch_count as u64);
        if result.total_instances == 0 {
            self.skipped_zero_work_batches = self.skipped_zero_work_batches.saturating_add(1);
        }
        self.total_instances_packed = self
            .total_instances_packed
            .saturating_add(result.total_instances as u64);
        self.total_workgroups_dispatched = self
            .total_workgroups_dispatched
            .saturating_add(u64::from(result.compute_workgroups_x));
        self.nan_or_inf_rejected = self
            .nan_or_inf_rejected
            .saturating_add(result.non_finite_instances as u64);
        let summed: usize = result.batches.iter().map(|b| b.instance_count).sum();
        if summed == result.total_instances && result.non_finite_instances == 0 {
            self.conservations_verified = self.conservations_verified.saturating_add(1);
        }
        self.last_used_async_pool = result.used_async_pool;
        self.last_batch_digest = result.combined_digest;

        let mut flags = if self.render_app_compute_registered {
            SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE
        } else {
            SWARM_DISPATCH_FLAG_CPU_FALLBACK
        };
        if result.non_finite_instances == 0 {
            flags |= SWARM_DISPATCH_FLAG_FINITE_VERIFIED;
        }
        if let Ok(plan) = GpuSwarmDispatchPlan::from_live_counts(
            frame_index,
            [result.total_instances as u32, 0, 0, 0],
            vertices_per_instance,
            0,
            0,
            flags,
        ) {
            self.last_frame_stat = Some(SwarmFrameStatGpu {
                frame_index,
                token_live: result.alive_instances as u32,
                vfx_live: 0,
                foil_live: 0,
                strand_live: 0,
                spawned_count: result.total_instances as u32,
                reclaimed_count: result
                    .total_instances
                    .saturating_sub(result.alive_instances) as u32,
                dispatched_groups: plan.step_groups_x.saturating_add(plan.compact_groups_x),
                skipped_dispatches: plan.skipped_stages,
                cpu_overhead_bps: 0,
                sync_epoch: 0,
                flags: plan.flags,
            });
            self.last_dispatch_plan = Some(plan);
        }
    }
}

/// Process a single chunk of [`SwarmInstanceGpu`] deterministically.
fn process_chunk(batch_index: usize, chunk: &[SwarmInstanceGpu]) -> SwarmBatchSummary {
    let mut alive_count = 0_usize;
    let mut non_finite_count = 0_usize;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;

    for &inst in chunk {
        if inst.alive_flag != 0 {
            alive_count = alive_count.saturating_add(1);
        }
        if !inst.is_finite() {
            non_finite_count = non_finite_count.saturating_add(1);
        }
        for byte in inst.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
        }
    }

    SwarmBatchSummary {
        batch_index,
        instance_count: chunk.len(),
        alive_count,
        non_finite_count,
        packed_bytes: chunk.len().saturating_mul(SWARM_INSTANCE_GPU_BYTES),
        batch_digest: hash,
    }
}

/// Validate, count, and digest `instances` in fixed-size batches across Bevy's
/// [`AsyncComputeTaskPool`] when available, or inline in deterministic order
/// when the task pool is uninitialized (e.g. minimal headless CI tests / `wasm32`).
#[must_use]
pub fn batch_process_swarm_instances(
    instances: &[SwarmInstanceGpu],
    batch_size: usize,
) -> SwarmBatchResult {
    let safe_batch = batch_size.max(1);
    if instances.is_empty() {
        return SwarmBatchResult {
            total_instances: 0,
            alive_instances: 0,
            non_finite_instances: 0,
            packed_bytes: 0,
            batch_count: 0,
            compute_workgroups_x: 0,
            used_async_pool: false,
            batches: Vec::new(),
            combined_digest: 0xcbf2_9ce4_8422_2325_u64,
        };
    }

    let chunks: Vec<&[SwarmInstanceGpu]> = instances.chunks(safe_batch).collect();
    let (mut batches, used_async_pool) = match AsyncComputeTaskPool::try_get() {
        Some(pool) => {
            let results = pool.scope(|scope| {
                for (batch_index, chunk) in chunks.iter().enumerate() {
                    scope.spawn(async move { process_chunk(batch_index, chunk) });
                }
            });
            (results, true)
        }
        None => {
            let results = chunks
                .iter()
                .enumerate()
                .map(|(batch_index, chunk)| process_chunk(batch_index, chunk))
                .collect();
            (results, false)
        }
    };

    // Ensure deterministic batch order regardless of task completion order.
    batches.sort_by_key(|b| b.batch_index);

    let mut alive_instances = 0_usize;
    let mut non_finite_instances = 0_usize;
    let mut packed_bytes = 0_usize;
    let mut combined_digest = 0xcbf2_9ce4_8422_2325_u64;

    for summary in &batches {
        alive_instances = alive_instances.saturating_add(summary.alive_count);
        non_finite_instances = non_finite_instances.saturating_add(summary.non_finite_count);
        packed_bytes = packed_bytes.saturating_add(summary.packed_bytes);
        for byte in summary.batch_digest.to_le_bytes() {
            combined_digest ^= u64::from(byte);
            combined_digest = combined_digest.wrapping_mul(0x0100_0000_01b3_u64);
        }
    }

    let compute_workgroups_x =
        ceil_div_checked(instances.len() as u32, WORKGROUP_SIZE_1D).unwrap_or(0);

    SwarmBatchResult {
        total_instances: instances.len(),
        alive_instances,
        non_finite_instances,
        packed_bytes,
        batch_count: batches.len(),
        compute_workgroups_x,
        used_async_pool,
        batches,
        combined_digest,
    }
}

/// Optional main-world system syncing `RendererTelemetry` registration status
/// into [`SwarmComputeTelemetry`].
pub fn sync_swarm_compute_telemetry_system(
    renderer_telemetry: Res<RendererTelemetry>,
    mut swarm_telemetry: ResMut<SwarmComputeTelemetry>,
) {
    swarm_telemetry.render_app_compute_registered = renderer_telemetry.render_graph_registered;
    swarm_telemetry.render_app_fallback_active = !renderer_telemetry.render_graph_registered;
}

/// Canonical ordered swarm compute labels wired after `EfVfxTabletopNode` when `RenderApp` exists.
pub const SWARM_RENDER_GRAPH_LABELS: [SwarmComputeNodeLabel; 3] = SwarmComputeNodeLabel::ALL;
