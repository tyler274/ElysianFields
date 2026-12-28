//! Bevy `0.20.1` `RenderApp` GPU compute bridge for `ef-gpu-ecs-swarms`.
//!
//! Provides `#[repr(C, align(16))]` GPU-aligned extraction/dispatch structs
//! ([`SwarmInstanceGpu`], [`SwarmFrameStatGpu`], [`GpuSwarmDispatchPlan`]),
//! schedule-based `RenderGraph` compute labels ([`SwarmComputeNodeLabel`]),
//! deterministic SoA pack/extract helpers, and the opt-in [`EfGpuSwarmRenderPlugin`]
//! (`--features bevy-plugin`) that guards `app.get_sub_app_mut(RenderApp)` so
//! headless CI/test apps fall back cleanly to the CPU SoA step with zero panics.

use serde::{Deserialize, Serialize};

use crate::SwarmError;
use crate::framestat::{FRAME_STAT_GPU_BYTES, FrameStatGpu};
use crate::indirect::{WORKGROUP_SIZE_1D, ceil_div_checked};
use crate::pingpong::GpuSubEcs;
use crate::soa_tables::{ARCHETYPE_COUNT, ArchetypeKind, SoaTable};

/// Canonical WGSL shader name for the simulation step compute pass.
pub const SWARM_STEP_SHADER_NAME: &str = "gpu_ecs_swarm_step";

/// Canonical WGSL compute entry point for [`SWARM_STEP_SHADER_NAME`].
pub const SWARM_STEP_ENTRY_POINT: &str = "cs_gpu_ecs_swarm_step";

/// Canonical WGSL shader name for the ping-pong compaction compute pass.
pub const SWARM_COMPACT_SHADER_NAME: &str = "gpu_ecs_pingpong_compact";

/// Canonical WGSL compute entry point for [`SWARM_COMPACT_SHADER_NAME`].
pub const SWARM_COMPACT_ENTRY_POINT: &str = "cs_gpu_ecs_pingpong_compact";

/// Exact packed byte size of [`SwarmInstanceGpu`] (matches WGSL `SwarmParticleGpu`).
pub const SWARM_INSTANCE_GPU_BYTES: usize = 48;

/// Exact packed byte size of [`SwarmFrameStatGpu`] (matches [`FRAME_STAT_GPU_BYTES`]).
pub const SWARM_FRAME_STAT_GPU_BYTES: usize = FRAME_STAT_GPU_BYTES;

/// Exact packed byte size of [`GpuSwarmDispatchPlan`].
pub const GPU_SWARM_DISPATCH_PLAN_BYTES: usize = 64;

/// Dispatch flag indicating CPU SoA fallback execution (no live `RenderApp`).
pub const SWARM_DISPATCH_FLAG_CPU_FALLBACK: u32 = 1 << 0;

/// Dispatch flag indicating `RenderApp` GPU compute nodes are registered.
pub const SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE: u32 = 1 << 1;

/// Dispatch flag indicating zero-work frame skip (no live instances).
pub const SWARM_DISPATCH_FLAG_ZERO_WORK_SKIP: u32 = 1 << 2;

/// Dispatch flag indicating all packed float lanes passed finite (`!NaN && !Inf`) validation.
pub const SWARM_DISPATCH_FLAG_FINITE_VERIFIED: u32 = 1 << 3;

/// Ordered Bevy `0.20.1` `RenderGraph` compute/draw node labels for the swarm pipeline.
///
/// Bevy `0.20.1` replaced legacy `RenderLabel` nodes with schedule-based `SystemSet`
/// ordering inside `bevy::render::renderer::RenderGraph` (`RenderGraphSystems::Render`).
#[cfg_attr(feature = "bevy-plugin", derive(bevy::ecs::schedule::SystemSet))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum SwarmComputeNodeLabel {
    /// Simulation step compute pass referencing `gpu_ecs_swarm_step`.
    SwarmStep,
    /// Ping-pong compaction compute pass referencing `gpu_ecs_pingpong_compact`.
    PingPongCompact,
    /// Indirect instanced draw submission following compaction.
    InstancedDraw,
}

impl SwarmComputeNodeLabel {
    /// Canonical execution order inside `RenderGraphSystems::Render`.
    pub const ALL: [Self; 3] = [Self::SwarmStep, Self::PingPongCompact, Self::InstancedDraw];

    /// Stable snake_case identifier for diagnostics and trace logs.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SwarmStep => "swarm_step_compute",
            Self::PingPongCompact => "swarm_pingpong_compact",
            Self::InstancedDraw => "swarm_instanced_draw",
        }
    }

    /// WGSL shader stem (or draw stage name) bound by this node.
    #[must_use]
    pub const fn shader_name(self) -> &'static str {
        match self {
            Self::SwarmStep => SWARM_STEP_SHADER_NAME,
            Self::PingPongCompact => SWARM_COMPACT_SHADER_NAME,
            Self::InstancedDraw => "swarm_instanced_draw",
        }
    }

    /// Shader entry point (or indirect draw call label) executed by this node.
    #[must_use]
    pub const fn entry_point(self) -> &'static str {
        match self {
            Self::SwarmStep => SWARM_STEP_ENTRY_POINT,
            Self::PingPongCompact => SWARM_COMPACT_ENTRY_POINT,
            Self::InstancedDraw => "draw_indirect",
        }
    }
}

/// 48-byte, 16-byte-aligned GPU instance record matching WGSL `SwarmParticleGpu`
/// across `gpu_ecs_swarm_step.wgsl` and `gpu_ecs_pingpong_compact.wgsl`.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct SwarmInstanceGpu {
    /// World-space position `[x, y, z]` and remaining lifetime `w` in seconds.
    pub pos_life: [f32; 4],
    /// World-space velocity `[vx, vy, vz]` and uniform instance scale `w`.
    pub vel_scale: [f32; 4],
    /// Dense entity slot index inside `DenseEntityIndex`.
    pub entity_id: u32,
    /// `1` when live, `0` when logically deleted and pending compaction.
    pub alive_flag: u32,
    /// Archetype-specific packed payload.
    pub payload: u32,
    /// Dense archetype discriminant (`0..4`).
    pub archetype_id: u32,
}

const _: () = assert!(core::mem::size_of::<SwarmInstanceGpu>() == SWARM_INSTANCE_GPU_BYTES);
const _: () = assert!(core::mem::size_of::<SwarmInstanceGpu>().is_multiple_of(16));
const _: () = assert!(core::mem::align_of::<SwarmInstanceGpu>() == 16);

impl SwarmInstanceGpu {
    /// Return `true` when every floating-point lane in `pos_life` and `vel_scale` is finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.pos_life.iter().all(|v| v.is_finite()) && self.vel_scale.iter().all(|v| v.is_finite())
    }

    /// Encode this record as deterministic little-endian bytes (`48` bytes).
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; SWARM_INSTANCE_GPU_BYTES] {
        let mut out = [0_u8; SWARM_INSTANCE_GPU_BYTES];
        for (i, v) in self.pos_life.iter().enumerate() {
            let start = i * 4;
            out[start..start + 4].copy_from_slice(&v.to_bits().to_le_bytes());
        }
        for (i, v) in self.vel_scale.iter().enumerate() {
            let start = 16 + i * 4;
            out[start..start + 4].copy_from_slice(&v.to_bits().to_le_bytes());
        }
        out[32..36].copy_from_slice(&self.entity_id.to_le_bytes());
        out[36..40].copy_from_slice(&self.alive_flag.to_le_bytes());
        out[40..44].copy_from_slice(&self.payload.to_le_bytes());
        out[44..48].copy_from_slice(&self.archetype_id.to_le_bytes());
        out
    }

    /// Decode a deterministic 48-byte little-endian payload into [`SwarmInstanceGpu`].
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; SWARM_INSTANCE_GPU_BYTES]) -> Self {
        let read_u32 = |offset: usize| -> u32 {
            u32::from_le_bytes([
                bytes[offset],
                bytes[offset + 1],
                bytes[offset + 2],
                bytes[offset + 3],
            ])
        };
        let read_f32 = |offset: usize| -> f32 { f32::from_bits(read_u32(offset)) };
        Self {
            pos_life: [read_f32(0), read_f32(4), read_f32(8), read_f32(12)],
            vel_scale: [read_f32(16), read_f32(20), read_f32(24), read_f32(28)],
            entity_id: read_u32(32),
            alive_flag: read_u32(36),
            payload: read_u32(40),
            archetype_id: read_u32(44),
        }
    }
}

/// 48-byte, 16-byte-aligned GPU telemetry record extracted into `RenderApp`.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmFrameStatGpu {
    /// Simulation frame index.
    pub frame_index: u32,
    /// Live `TokenSwarm` count after compaction.
    pub token_live: u32,
    /// Live `VfxAuraParticle` count after compaction.
    pub vfx_live: u32,
    /// Live `FoilBurstShard` count after compaction.
    pub foil_live: u32,
    /// Live `StrandProxy` count after compaction.
    pub strand_live: u32,
    /// Entities spawned during this frame.
    pub spawned_count: u32,
    /// Entities reclaimed during compaction.
    pub reclaimed_count: u32,
    /// Compute workgroups dispatched across active passes.
    pub dispatched_groups: u32,
    /// Zero-work stages skipped.
    pub skipped_dispatches: u32,
    /// Host CPU overhead in basis points (`500` bps = `5.0%`).
    pub cpu_overhead_bps: u32,
    /// Sync barrier epoch counter.
    pub sync_epoch: u32,
    /// Bitfield flags (`FRAME_STAT_FLAG_*`).
    pub flags: u32,
}

const _: () = assert!(core::mem::size_of::<SwarmFrameStatGpu>() == SWARM_FRAME_STAT_GPU_BYTES);
const _: () = assert!(core::mem::size_of::<SwarmFrameStatGpu>().is_multiple_of(16));
const _: () = assert!(core::mem::align_of::<SwarmFrameStatGpu>() == 16);

impl SwarmFrameStatGpu {
    /// Sum of live entities across all 4 archetype counters.
    #[must_use]
    pub const fn total_live(self) -> u64 {
        (self.token_live as u64)
            + (self.vfx_live as u64)
            + (self.foil_live as u64)
            + (self.strand_live as u64)
    }

    /// Encode this record as exact 48-byte deterministic little-endian payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; SWARM_FRAME_STAT_GPU_BYTES] {
        FrameStatGpu::from(self).to_le_bytes()
    }

    /// Decode an exact 48-byte little-endian payload back into [`SwarmFrameStatGpu`].
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; SWARM_FRAME_STAT_GPU_BYTES]) -> Self {
        Self::from(FrameStatGpu::from_le_bytes(bytes))
    }
}

impl From<FrameStatGpu> for SwarmFrameStatGpu {
    fn from(src: FrameStatGpu) -> Self {
        Self {
            frame_index: src.frame_index,
            token_live: src.token_live,
            vfx_live: src.vfx_live,
            foil_live: src.foil_live,
            strand_live: src.strand_live,
            spawned_count: src.spawned_count,
            reclaimed_count: src.reclaimed_count,
            dispatched_groups: src.dispatched_groups,
            skipped_dispatches: src.skipped_dispatches,
            cpu_overhead_bps: src.cpu_overhead_bps,
            sync_epoch: src.sync_epoch,
            flags: src.flags,
        }
    }
}

impl From<SwarmFrameStatGpu> for FrameStatGpu {
    fn from(src: SwarmFrameStatGpu) -> Self {
        Self {
            frame_index: src.frame_index,
            token_live: src.token_live,
            vfx_live: src.vfx_live,
            foil_live: src.foil_live,
            strand_live: src.strand_live,
            spawned_count: src.spawned_count,
            reclaimed_count: src.reclaimed_count,
            dispatched_groups: src.dispatched_groups,
            skipped_dispatches: src.skipped_dispatches,
            cpu_overhead_bps: src.cpu_overhead_bps,
            sync_epoch: src.sync_epoch,
            flags: src.flags,
        }
    }
}

/// 64-byte, 16-byte-aligned GPU compute & indirect draw dispatch header.
#[repr(C, align(16))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuSwarmDispatchPlan {
    /// Monotonic simulation frame index.
    pub frame_index: u32,
    /// Total live instances extracted across all 4 archetype tables.
    pub total_live_instances: u32,
    /// 1D compute workgroup size shared with WGSL shaders (`64`).
    pub workgroup_size: u32,
    /// Indirect X workgroup count for `cs_gpu_ecs_swarm_step`.
    pub step_groups_x: u32,
    /// Indirect X workgroup count for `cs_gpu_ecs_pingpong_compact`.
    pub compact_groups_x: u32,
    /// Indirect instanced draw vertex count per instance.
    pub draw_vertex_count: u32,
    /// Indirect instanced draw instance count.
    pub draw_instance_count: u32,
    /// Number of zero-work stages skipped this frame.
    pub skipped_stages: u32,
    /// Live `TokenSwarm` count.
    pub token_live: u32,
    /// Live `VfxAuraParticle` count.
    pub vfx_live: u32,
    /// Live `FoilBurstShard` count.
    pub foil_live: u32,
    /// Live `StrandProxy` count.
    pub strand_live: u32,
    /// Active ping-pong read bank index (`0` = BankA, `1` = BankB).
    pub read_bank_index: u32,
    /// Current sync barrier epoch.
    pub sync_epoch: u32,
    /// Dispatch bitfield flags (`SWARM_DISPATCH_FLAG_*`).
    pub flags: u32,
    /// Explicit alignment padding lane (always `0`).
    pub reserved: u32,
}

const _: () =
    assert!(core::mem::size_of::<GpuSwarmDispatchPlan>() == GPU_SWARM_DISPATCH_PLAN_BYTES);
const _: () = assert!(core::mem::size_of::<GpuSwarmDispatchPlan>().is_multiple_of(16));
const _: () = assert!(core::mem::align_of::<GpuSwarmDispatchPlan>() == 16);

impl GpuSwarmDispatchPlan {
    /// Build a dispatch plan directly from per-archetype live counts using overflow-free
    /// `ceil_div_checked` workgroup sizing and zero-work skip flags.
    pub fn from_live_counts(
        frame_index: u32,
        live_counts: [u32; ARCHETYPE_COUNT],
        vertices_per_instance: u32,
        read_bank_index: u32,
        sync_epoch: u32,
        base_flags: u32,
    ) -> Result<Self, SwarmError> {
        let mut total_live = 0_u32;
        for count in live_counts {
            total_live = total_live
                .checked_add(count)
                .ok_or(SwarmError::ArithmeticOverflow {
                    context: "GpuSwarmDispatchPlan total live count",
                })?;
        }
        let groups_x =
            ceil_div_checked(total_live, WORKGROUP_SIZE_1D).ok_or(SwarmError::InvalidCapacity {
                detail: "WORKGROUP_SIZE_1D must be strictly positive",
            })?;
        let (draw_vertex_count, draw_instance_count, skipped_stages, flags) = if total_live == 0 {
            (0, 0, 3, base_flags | SWARM_DISPATCH_FLAG_ZERO_WORK_SKIP)
        } else {
            (vertices_per_instance, total_live, 0, base_flags)
        };
        Ok(Self {
            frame_index,
            total_live_instances: total_live,
            workgroup_size: WORKGROUP_SIZE_1D,
            step_groups_x: groups_x,
            compact_groups_x: groups_x,
            draw_vertex_count,
            draw_instance_count,
            skipped_stages,
            token_live: live_counts[0],
            vfx_live: live_counts[1],
            foil_live: live_counts[2],
            strand_live: live_counts[3],
            read_bank_index,
            sync_epoch,
            flags,
            reserved: 0,
        })
    }

    /// Construct a dispatch plan reflecting the active banks and epoch of `ecs`.
    pub fn from_ecs(
        ecs: &GpuSubEcs,
        vertices_per_instance: u32,
        base_flags: u32,
    ) -> Result<Self, SwarmError> {
        let read_bank_index = ecs.bank(ArchetypeKind::TokenSwarm).active_read().index() as u32;
        Self::from_live_counts(
            ecs.frame_index() as u32,
            ecs.live_counts(),
            vertices_per_instance,
            read_bank_index,
            ecs.sync_epoch() as u32,
            base_flags,
        )
    }

    /// Sum of live archetype counts stored inside this plan.
    #[must_use]
    pub const fn archetype_sum(self) -> u64 {
        (self.token_live as u64)
            + (self.vfx_live as u64)
            + (self.foil_live as u64)
            + (self.strand_live as u64)
    }

    /// Return `true` when zero live instances require GPU compute or draw work.
    #[must_use]
    pub const fn is_skipped(self) -> bool {
        self.total_live_instances == 0 || self.step_groups_x == 0
    }

    /// Encode this header as exact 64-byte deterministic little-endian payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; GPU_SWARM_DISPATCH_PLAN_BYTES] {
        let lanes = [
            self.frame_index,
            self.total_live_instances,
            self.workgroup_size,
            self.step_groups_x,
            self.compact_groups_x,
            self.draw_vertex_count,
            self.draw_instance_count,
            self.skipped_stages,
            self.token_live,
            self.vfx_live,
            self.foil_live,
            self.strand_live,
            self.read_bank_index,
            self.sync_epoch,
            self.flags,
            self.reserved,
        ];
        let mut out = [0_u8; GPU_SWARM_DISPATCH_PLAN_BYTES];
        for (i, lane) in lanes.iter().enumerate() {
            let start = i * 4;
            out[start..start + 4].copy_from_slice(&lane.to_le_bytes());
        }
        out
    }

    /// Decode a 64-byte little-endian payload back into [`GpuSwarmDispatchPlan`].
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; GPU_SWARM_DISPATCH_PLAN_BYTES]) -> Self {
        let read = |i: usize| -> u32 {
            let o = i * 4;
            u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
        };
        Self {
            frame_index: read(0),
            total_live_instances: read(1),
            workgroup_size: read(2),
            step_groups_x: read(3),
            compact_groups_x: read(4),
            draw_vertex_count: read(5),
            draw_instance_count: read(6),
            skipped_stages: read(7),
            token_live: read(8),
            vfx_live: read(9),
            foil_live: read(10),
            strand_live: read(11),
            read_bank_index: read(12),
            sync_epoch: read(13),
            flags: read(14),
            reserved: read(15),
        }
    }
}

impl SoaTable {
    /// Pack all rows in `0..self.live_count()` into `out` as 48-byte, 16-byte-aligned
    /// [`SwarmInstanceGpu`] records, rejecting any non-finite (`NaN`/`Inf`) lane.
    pub fn pack_instances_into(
        &self,
        out: &mut Vec<SwarmInstanceGpu>,
    ) -> Result<usize, SwarmError> {
        let live = self.live_count() as usize;
        let arch_id = self.archetype().index() as u32;
        out.reserve(live);
        for row in 0..live {
            let inst = SwarmInstanceGpu {
                pos_life: [
                    self.pos_x[row],
                    self.pos_y[row],
                    self.pos_z[row],
                    self.life_remaining[row],
                ],
                vel_scale: [
                    self.vel_x[row],
                    self.vel_y[row],
                    self.vel_z[row],
                    self.scale[row],
                ],
                entity_id: self.entity_id[row],
                alive_flag: self.alive_flag[row],
                payload: self.payload[row],
                archetype_id: arch_id,
            };
            if !inst.is_finite() {
                return Err(SwarmError::InvalidTimeStep {
                    detail: "non-finite float lane encountered while packing SwarmInstanceGpu",
                });
            }
            out.push(inst);
        }
        Ok(live)
    }
}

impl GpuSubEcs {
    /// Extract all 4 active read SoA banks into `out` as packed [`SwarmInstanceGpu`]
    /// records and return the matching [`GpuSwarmDispatchPlan`].
    pub fn extract_packed_instances(
        &self,
        out: &mut Vec<SwarmInstanceGpu>,
        vertices_per_instance: u32,
        base_flags: u32,
    ) -> Result<GpuSwarmDispatchPlan, SwarmError> {
        out.clear();
        let mut total_packed = 0_usize;
        for archetype in ArchetypeKind::ALL {
            let count = self.bank(archetype).read_table().pack_instances_into(out)?;
            total_packed = total_packed.saturating_add(count);
        }
        let mut plan = GpuSwarmDispatchPlan::from_ecs(
            self,
            vertices_per_instance,
            base_flags | SWARM_DISPATCH_FLAG_FINITE_VERIFIED,
        )?;
        if total_packed != plan.total_live_instances as usize {
            return Err(SwarmError::ArithmeticOverflow {
                context: "extracted instance count diverged from live_counts",
            });
        }
        plan.total_live_instances = total_packed as u32;
        Ok(plan)
    }
}

#[cfg(feature = "bevy-plugin")]
pub use plugin_impl::{
    EfGpuSwarmRenderPlugin, ExtractedSwarmFrame, PreparedSwarmBuffers, RenderSwarmNodeTrace,
    SwarmExecutionBackend, SwarmRenderBridgeState,
};

#[cfg(feature = "bevy-plugin")]
mod plugin_impl {
    use bevy::app::{App, Plugin, Update};
    use bevy::ecs::resource::Resource;
    use bevy::ecs::schedule::{IntoScheduleConfigs, Schedules};
    use bevy::ecs::system::{Res, ResMut};
    use bevy::render::renderer::{RenderGraph, RenderGraphSystems};
    use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
    use serde::{Deserialize, Serialize};

    use super::{
        GPU_SWARM_DISPATCH_PLAN_BYTES, GpuSwarmDispatchPlan, SWARM_COMPACT_SHADER_NAME,
        SWARM_DISPATCH_FLAG_CPU_FALLBACK, SWARM_DISPATCH_FLAG_FINITE_VERIFIED,
        SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE, SWARM_FRAME_STAT_GPU_BYTES, SWARM_STEP_SHADER_NAME,
        SwarmComputeNodeLabel, SwarmFrameStatGpu, SwarmInstanceGpu,
    };
    use crate::SwarmError;
    use crate::bevy_plugin::{EfGpuTokenSwarmPlugin, GpuSubEcsResource, SwarmPluginSystemSet};
    use crate::framestat::FrameStatGpu;

    /// Active execution backend selected by [`EfGpuSwarmRenderPlugin`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    pub enum SwarmExecutionBackend {
        /// Headless CI/test mode without `RenderApp`; CPU SoA step remains authoritative.
        CpuSoaFallback,
        /// Live Bevy `0.20.1` `RenderApp` with Extract -> Prepare -> RenderGraph compute nodes.
        RenderAppCompute,
    }

    /// Main-world bridge state tracking fallback status and registered compute metadata.
    #[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct SwarmRenderBridgeState {
        /// Active execution backend (`RenderAppCompute` or `CpuSoaFallback`).
        pub backend: SwarmExecutionBackend,
        /// `true` when `RenderApp` was present and `SwarmComputeNodeLabel` sets were registered.
        pub render_graph_registered: bool,
        /// `true` when running headless CPU SoA fallback without `RenderApp`.
        pub fallback_active: bool,
        /// Ordered compute/draw labels registered in `RenderGraph`.
        pub registered_nodes: Vec<SwarmComputeNodeLabel>,
        /// Canonical WGSL shader names bound by the registered compute nodes.
        pub registered_shaders: Vec<String>,
        /// Number of CPU fallback sync ticks completed on the main world.
        pub cpu_fallback_ticks: u64,
        /// Most recent dispatch header derived from `GpuSubEcs`.
        pub last_dispatch_plan: Option<GpuSwarmDispatchPlan>,
        /// Most recent 48-byte frame stat snapshot.
        pub last_frame_stat: Option<SwarmFrameStatGpu>,
        /// Last error encountered if an invariant failed closed.
        pub last_error: Option<String>,
    }

    impl Default for SwarmRenderBridgeState {
        fn default() -> Self {
            Self {
                backend: SwarmExecutionBackend::CpuSoaFallback,
                render_graph_registered: false,
                fallback_active: true,
                registered_nodes: Vec::new(),
                registered_shaders: Vec::new(),
                cpu_fallback_ticks: 0,
                last_dispatch_plan: None,
                last_frame_stat: None,
                last_error: None,
            }
        }
    }

    /// Render-world resource populated by `ExtractSchedule` from the main-world `GpuSubEcs`.
    #[derive(Resource, Debug, Clone, Default, PartialEq)]
    pub struct ExtractedSwarmFrame {
        /// Reusable packed GPU instance buffer cleared in place each extract frame.
        pub instances: Vec<SwarmInstanceGpu>,
        /// Extracted 64-byte dispatch plan header.
        pub dispatch_plan: GpuSwarmDispatchPlan,
        /// Extracted 48-byte telemetry snapshot.
        pub frame_stat: SwarmFrameStatGpu,
        /// Source simulation frame index.
        pub source_frame: u64,
        /// Total extract executions completed inside `ExtractSchedule`.
        pub extract_ticks: u64,
        /// Last extraction error if validation failed closed.
        pub last_error: Option<SwarmError>,
    }

    /// Render-world resource holding byte-packed buffers prepared in `RenderSystems::Prepare`.
    #[derive(Resource, Debug, Clone, PartialEq, Eq)]
    pub struct PreparedSwarmBuffers {
        /// Byte size of packed `SwarmInstanceGpu` payload (`instances.len() * 48`).
        pub instance_bytes_len: usize,
        /// Exact 64-byte little-endian `GpuSwarmDispatchPlan` upload payload.
        pub dispatch_plan_bytes: [u8; GPU_SWARM_DISPATCH_PLAN_BYTES],
        /// Exact 48-byte little-endian `SwarmFrameStatGpu` upload payload.
        pub frame_stat_bytes: [u8; SWARM_FRAME_STAT_GPU_BYTES],
        /// Indirect X workgroup count for `gpu_ecs_swarm_step`.
        pub step_groups_x: u32,
        /// Indirect X workgroup count for `gpu_ecs_pingpong_compact`.
        pub compact_groups_x: u32,
        /// Bound simulation step shader name.
        pub step_shader: &'static str,
        /// Bound ping-pong compaction shader name.
        pub compact_shader: &'static str,
        /// Prepared simulation frame index.
        pub prepared_frame: u64,
        /// Total prepare executions completed inside `RenderSystems::Prepare`.
        pub prepare_ticks: u64,
    }

    impl Default for PreparedSwarmBuffers {
        fn default() -> Self {
            Self {
                instance_bytes_len: 0,
                dispatch_plan_bytes: [0_u8; GPU_SWARM_DISPATCH_PLAN_BYTES],
                frame_stat_bytes: [0_u8; SWARM_FRAME_STAT_GPU_BYTES],
                step_groups_x: 0,
                compact_groups_x: 0,
                step_shader: SWARM_STEP_SHADER_NAME,
                compact_shader: SWARM_COMPACT_SHADER_NAME,
                prepared_frame: 0,
                prepare_ticks: 0,
            }
        }
    }

    /// Render-world execution trace recorded by the 3 `SwarmComputeNodeLabel` nodes.
    #[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
    pub struct RenderSwarmNodeTrace {
        /// Execution order observed in the most recent `RenderGraph` run.
        pub last_order: Vec<SwarmComputeNodeLabel>,
        /// Shader names dispatched in the most recent `RenderGraph` run.
        pub last_shaders: Vec<&'static str>,
        /// Total executions of `SwarmComputeNodeLabel::SwarmStep`.
        pub step_ticks: u64,
        /// Total executions of `SwarmComputeNodeLabel::PingPongCompact`.
        pub compact_ticks: u64,
        /// Total executions of `SwarmComputeNodeLabel::InstancedDraw`.
        pub draw_ticks: u64,
        /// Total compute workgroups scheduled for `gpu_ecs_swarm_step`.
        pub last_step_groups_x: u32,
        /// Total compute workgroups scheduled for `gpu_ecs_pingpong_compact`.
        pub last_compact_groups_x: u32,
    }

    /// Opt-in Bevy `0.20.1` plugin wiring `ef-gpu-ecs-swarms` into `RenderApp`.
    ///
    /// Safely guards `app.get_sub_app_mut(RenderApp)` so headless CI/test apps without
    /// a `RenderApp` sub-app fall back cleanly to the CPU SoA step with zero panics.
    #[derive(Debug, Clone, Copy)]
    pub struct EfGpuSwarmRenderPlugin {
        /// Vertex count per instanced token proxy emitted in `DrawIndirectArgs`.
        pub vertices_per_instance: u32,
    }

    impl Default for EfGpuSwarmRenderPlugin {
        fn default() -> Self {
            Self {
                vertices_per_instance: 4,
            }
        }
    }

    impl EfGpuSwarmRenderPlugin {
        /// Construct a render bridge plugin with explicit vertex count per instance.
        #[must_use]
        pub const fn with_vertices_per_instance(vertices_per_instance: u32) -> Self {
            Self {
                vertices_per_instance,
            }
        }
    }

    #[derive(Resource, Debug, Clone, Copy)]
    struct SwarmRenderVerticesConfig(u32);

    impl Plugin for EfGpuSwarmRenderPlugin {
        fn build(&self, app: &mut App) {
            if !app.world().contains_resource::<GpuSubEcsResource>()
                && !app.is_plugin_added::<EfGpuTokenSwarmPlugin>()
            {
                app.add_plugins(EfGpuTokenSwarmPlugin::default());
            }

            let vertices_cfg = SwarmRenderVerticesConfig(self.vertices_per_instance.max(1));
            app.insert_resource(vertices_cfg);

            let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
                app.insert_resource(SwarmRenderBridgeState {
                    backend: SwarmExecutionBackend::CpuSoaFallback,
                    render_graph_registered: false,
                    fallback_active: true,
                    registered_nodes: Vec::new(),
                    registered_shaders: Vec::new(),
                    cpu_fallback_ticks: 0,
                    last_dispatch_plan: None,
                    last_frame_stat: None,
                    last_error: None,
                });
                app.add_systems(
                    Update,
                    cpu_soa_fallback_sync_system.after(SwarmPluginSystemSet::StepGpuSwarm),
                );
                return;
            };

            let registered_nodes = SwarmComputeNodeLabel::ALL.to_vec();
            let registered_shaders = vec![
                SWARM_STEP_SHADER_NAME.to_owned(),
                SWARM_COMPACT_SHADER_NAME.to_owned(),
            ];

            render_app
                .insert_resource(vertices_cfg)
                .init_resource::<ExtractedSwarmFrame>()
                .init_resource::<PreparedSwarmBuffers>()
                .init_resource::<RenderSwarmNodeTrace>()
                .add_systems(ExtractSchedule, extract_swarm_frame_to_render_world)
                .add_systems(
                    Render,
                    prepare_swarm_gpu_buffers.in_set(RenderSystems::Prepare),
                );

            render_app.init_schedule(RenderGraph);
            let mut schedules = render_app.world_mut().resource_mut::<Schedules>();
            if let Some(schedule) = schedules.get_mut(RenderGraph) {
                schedule.configure_sets(
                    (
                        SwarmComputeNodeLabel::SwarmStep,
                        SwarmComputeNodeLabel::PingPongCompact,
                        SwarmComputeNodeLabel::InstancedDraw,
                    )
                        .chain()
                        .in_set(RenderGraphSystems::Render),
                );
            }
            render_app.add_systems(
                RenderGraph,
                (
                    swarm_step_compute_node.in_set(SwarmComputeNodeLabel::SwarmStep),
                    swarm_pingpong_compact_node.in_set(SwarmComputeNodeLabel::PingPongCompact),
                    swarm_instanced_draw_node.in_set(SwarmComputeNodeLabel::InstancedDraw),
                ),
            );

            app.insert_resource(SwarmRenderBridgeState {
                backend: SwarmExecutionBackend::RenderAppCompute,
                render_graph_registered: true,
                fallback_active: false,
                registered_nodes,
                registered_shaders,
                cpu_fallback_ticks: 0,
                last_dispatch_plan: None,
                last_frame_stat: None,
                last_error: None,
            });
            app.add_systems(
                Update,
                main_world_dispatch_snapshot_system.after(SwarmPluginSystemSet::StepGpuSwarm),
            );
        }
    }

    fn latest_frame_stat(gpu: &GpuSubEcsResource, plan: GpuSwarmDispatchPlan) -> SwarmFrameStatGpu {
        let mut ring_copy = gpu.ring.clone();
        if let Some(last) = ring_copy.bulk_readback_at_capture().pop() {
            return SwarmFrameStatGpu::from(last);
        }
        SwarmFrameStatGpu::from(FrameStatGpu {
            frame_index: plan.frame_index,
            token_live: plan.token_live,
            vfx_live: plan.vfx_live,
            foil_live: plan.foil_live,
            strand_live: plan.strand_live,
            spawned_count: 0,
            reclaimed_count: 0,
            dispatched_groups: plan.step_groups_x.saturating_add(plan.compact_groups_x),
            skipped_dispatches: plan.skipped_stages,
            cpu_overhead_bps: gpu.last_cpu_overhead_bps,
            sync_epoch: plan.sync_epoch,
            flags: plan.flags,
        })
    }

    fn cpu_soa_fallback_sync_system(
        vertices_cfg: Res<SwarmRenderVerticesConfig>,
        gpu: Option<Res<GpuSubEcsResource>>,
        mut state: ResMut<SwarmRenderBridgeState>,
    ) {
        let Some(gpu) = gpu else {
            return;
        };
        let mut scratch = Vec::with_capacity(gpu.ecs.total_live_entities() as usize);
        match gpu.ecs.extract_packed_instances(
            &mut scratch,
            vertices_cfg.0,
            SWARM_DISPATCH_FLAG_CPU_FALLBACK,
        ) {
            Ok(plan) => {
                state.last_frame_stat = Some(latest_frame_stat(&gpu, plan));
                state.last_dispatch_plan = Some(plan);
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
        state.cpu_fallback_ticks = state.cpu_fallback_ticks.saturating_add(1);
    }

    fn main_world_dispatch_snapshot_system(
        vertices_cfg: Res<SwarmRenderVerticesConfig>,
        gpu: Option<Res<GpuSubEcsResource>>,
        mut state: ResMut<SwarmRenderBridgeState>,
    ) {
        let Some(gpu) = gpu else {
            return;
        };
        match GpuSwarmDispatchPlan::from_ecs(
            &gpu.ecs,
            vertices_cfg.0,
            SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE | SWARM_DISPATCH_FLAG_FINITE_VERIFIED,
        ) {
            Ok(plan) => {
                state.last_frame_stat = Some(latest_frame_stat(&gpu, plan));
                state.last_dispatch_plan = Some(plan);
                state.last_error = None;
            }
            Err(err) => {
                state.last_error = Some(err.to_string());
            }
        }
    }

    fn extract_swarm_frame_to_render_world(
        vertices_cfg: Res<SwarmRenderVerticesConfig>,
        gpu: Extract<Option<Res<GpuSubEcsResource>>>,
        mut extracted: ResMut<ExtractedSwarmFrame>,
    ) {
        let Some(gpu) = gpu.as_ref() else {
            extracted.instances.clear();
            extracted.dispatch_plan = GpuSwarmDispatchPlan::default();
            extracted.extract_ticks = extracted.extract_ticks.saturating_add(1);
            return;
        };
        match gpu.ecs.extract_packed_instances(
            &mut extracted.instances,
            vertices_cfg.0,
            SWARM_DISPATCH_FLAG_RENDER_APP_ACTIVE,
        ) {
            Ok(plan) => {
                extracted.frame_stat = latest_frame_stat(gpu, plan);
                extracted.dispatch_plan = plan;
                extracted.source_frame = u64::from(gpu.frames_stepped);
                extracted.last_error = None;
            }
            Err(err) => {
                extracted.instances.clear();
                extracted.last_error = Some(err);
            }
        }
        extracted.extract_ticks = extracted.extract_ticks.saturating_add(1);
    }

    fn prepare_swarm_gpu_buffers(
        extracted: Res<ExtractedSwarmFrame>,
        mut prepared: ResMut<PreparedSwarmBuffers>,
    ) {
        prepared.instance_bytes_len = extracted
            .instances
            .len()
            .saturating_mul(core::mem::size_of::<SwarmInstanceGpu>());
        prepared.dispatch_plan_bytes = extracted.dispatch_plan.to_le_bytes();
        prepared.frame_stat_bytes = extracted.frame_stat.to_le_bytes();
        prepared.step_groups_x = extracted.dispatch_plan.step_groups_x;
        prepared.compact_groups_x = extracted.dispatch_plan.compact_groups_x;
        prepared.step_shader = SWARM_STEP_SHADER_NAME;
        prepared.compact_shader = SWARM_COMPACT_SHADER_NAME;
        prepared.prepared_frame = extracted.source_frame;
        prepared.prepare_ticks = prepared.prepare_ticks.saturating_add(1);
    }

    fn swarm_step_compute_node(
        prepared: Res<PreparedSwarmBuffers>,
        mut trace: ResMut<RenderSwarmNodeTrace>,
    ) {
        trace.last_order.clear();
        trace.last_shaders.clear();
        trace.last_order.push(SwarmComputeNodeLabel::SwarmStep);
        trace.last_shaders.push(prepared.step_shader);
        trace.last_step_groups_x = prepared.step_groups_x;
        trace.step_ticks = trace.step_ticks.saturating_add(1);
    }

    fn swarm_pingpong_compact_node(
        prepared: Res<PreparedSwarmBuffers>,
        mut trace: ResMut<RenderSwarmNodeTrace>,
    ) {
        trace
            .last_order
            .push(SwarmComputeNodeLabel::PingPongCompact);
        trace.last_shaders.push(prepared.compact_shader);
        trace.last_compact_groups_x = prepared.compact_groups_x;
        trace.compact_ticks = trace.compact_ticks.saturating_add(1);
    }

    fn swarm_instanced_draw_node(mut trace: ResMut<RenderSwarmNodeTrace>) {
        trace.last_order.push(SwarmComputeNodeLabel::InstancedDraw);
        trace
            .last_shaders
            .push(SwarmComputeNodeLabel::InstancedDraw.shader_name());
        trace.draw_ticks = trace.draw_ticks.saturating_add(1);
    }
}
