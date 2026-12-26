//! Indirect compute/draw dispatch argument builder and 7-stage fixed GPU schedule descriptor.
//!
//! Uses `workgroup_size = 64` with overflow-free `ceil_div_checked` arithmetic and marks
//! zero-population stages as skipped so empty archetype tables consume zero GPU workgroups.

use serde::{Deserialize, Serialize};

use crate::SwarmError;
use crate::soa_tables::ARCHETYPE_COUNT;

/// Canonical 1D compute workgroup size shared with the portable swarm WGSL shaders.
pub const WORKGROUP_SIZE_1D: u32 = 64;

/// Number of fixed stages in the GPU-resident sub-ECS frame schedule.
pub const FIXED_SCHEDULE_STAGE_COUNT: usize = 7;

/// Overflow-free integer ceiling division `ceil(count / workgroup_size)`.
/// Returns `None` when `workgroup_size == 0`, and `Some(0)` when `count == 0`.
#[must_use]
pub const fn ceil_div_checked(count: u32, workgroup_size: u32) -> Option<u32> {
    if workgroup_size == 0 {
        return None;
    }
    if count == 0 {
        return Some(0);
    }
    Some(((count - 1) / workgroup_size) + 1)
}

/// Indirect compute dispatch argument block (`dispatchWorkgroupsIndirect` layout + live count).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchIndirectArgs {
    /// Workgroup dispatch count along X.
    pub group_count_x: u32,
    /// Workgroup dispatch count along Y.
    pub group_count_y: u32,
    /// Workgroup dispatch count along Z.
    pub group_count_z: u32,
    /// Device-side live element count backing this dispatch.
    pub live_count: u32,
}

impl DispatchIndirectArgs {
    /// Build 1D indirect compute args with zero-work skip when `live_count == 0`.
    pub fn for_compute_1d(live_count: u32, workgroup_size: u32) -> Result<Self, SwarmError> {
        let groups_x =
            ceil_div_checked(live_count, workgroup_size).ok_or(SwarmError::InvalidCapacity {
                detail: "workgroup_size must be strictly positive",
            })?;
        Ok(Self {
            group_count_x: groups_x,
            group_count_y: if groups_x == 0 { 0 } else { 1 },
            group_count_z: if groups_x == 0 { 0 } else { 1 },
            live_count,
        })
    }

    /// Return `true` when this dispatch can be skipped with zero GPU work.
    #[must_use]
    pub const fn is_skipped(self) -> bool {
        self.live_count == 0 || self.group_count_x == 0
    }

    /// Serialize to deterministic little-endian 16-byte record.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; 16] {
        let mut out = [0_u8; 16];
        out[0..4].copy_from_slice(&self.group_count_x.to_le_bytes());
        out[4..8].copy_from_slice(&self.group_count_y.to_le_bytes());
        out[8..12].copy_from_slice(&self.group_count_z.to_le_bytes());
        out[12..16].copy_from_slice(&self.live_count.to_le_bytes());
        out
    }

    /// Deserialize from deterministic little-endian 16-byte record.
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; 16]) -> Self {
        let read = |start: usize| -> u32 {
            u32::from_le_bytes([
                bytes[start],
                bytes[start + 1],
                bytes[start + 2],
                bytes[start + 3],
            ])
        };
        Self {
            group_count_x: read(0),
            group_count_y: read(4),
            group_count_z: read(8),
            live_count: read(12),
        }
    }
}

/// Indirect instanced draw argument block (`drawIndirect` 16-byte layout).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawIndirectArgs {
    /// Vertices emitted per instance.
    pub vertex_count: u32,
    /// Surviving instanced entities to render.
    pub instance_count: u32,
    /// First vertex offset.
    pub first_vertex: u32,
    /// First instance offset.
    pub first_instance: u32,
}

impl DrawIndirectArgs {
    /// Build instanced indirect draw args, zeroing `vertex_count` when `live_instances == 0`.
    #[must_use]
    pub const fn for_instanced(live_instances: u32, vertices_per_instance: u32) -> Self {
        if live_instances == 0 || vertices_per_instance == 0 {
            Self {
                vertex_count: 0,
                instance_count: 0,
                first_vertex: 0,
                first_instance: 0,
            }
        } else {
            Self {
                vertex_count: vertices_per_instance,
                instance_count: live_instances,
                first_vertex: 0,
                first_instance: 0,
            }
        }
    }

    /// Return `true` when this draw produces zero geometry.
    #[must_use]
    pub const fn is_skipped(self) -> bool {
        self.instance_count == 0 || self.vertex_count == 0
    }

    /// Serialize to deterministic little-endian 16-byte record.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; 16] {
        let mut out = [0_u8; 16];
        out[0..4].copy_from_slice(&self.vertex_count.to_le_bytes());
        out[4..8].copy_from_slice(&self.instance_count.to_le_bytes());
        out[8..12].copy_from_slice(&self.first_vertex.to_le_bytes());
        out[12..16].copy_from_slice(&self.first_instance.to_le_bytes());
        out
    }
}

/// Ordered 7-stage fixed GPU execution schedule for the sub-ECS frame loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ScheduleStageKind {
    /// Stage 0: Upload batched spawn/delete command descriptors into staging ring.
    UploadCommands,
    /// Stage 1: Execute `cs_gpu_ecs_swarm_step` over active read SoA tables.
    StepSimulation,
    /// Stage 2: Mark expired and commanded rows logically dead in place.
    StageDeletions,
    /// Stage 3: Execute `cs_gpu_ecs_pingpong_compact` read-to-write compaction and index remap.
    CompactPingPong,
    /// Stage 4: Derive indirect compute/draw argument counts from device-side live counters.
    BuildIndirectArgs,
    /// Stage 5: Submit instanced indirect draws for visible live entities.
    InstancedRender,
    /// Stage 6: Append fixed 48-byte telemetry record and run conditional `sync` barrier.
    TelemetrySyncBarrier,
}

impl ScheduleStageKind {
    /// All 7 fixed schedule stages in exact execution order.
    pub const ALL: [Self; FIXED_SCHEDULE_STAGE_COUNT] = [
        Self::UploadCommands,
        Self::StepSimulation,
        Self::StageDeletions,
        Self::CompactPingPong,
        Self::BuildIndirectArgs,
        Self::InstancedRender,
        Self::TelemetrySyncBarrier,
    ];

    /// Zero-based stage order index (`0..7`).
    #[must_use]
    pub const fn order_index(self) -> u8 {
        match self {
            Self::UploadCommands => 0,
            Self::StepSimulation => 1,
            Self::StageDeletions => 2,
            Self::CompactPingPong => 3,
            Self::BuildIndirectArgs => 4,
            Self::InstancedRender => 5,
            Self::TelemetrySyncBarrier => 6,
        }
    }

    /// Stable lowercase identifier.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UploadCommands => "upload_commands",
            Self::StepSimulation => "step_simulation",
            Self::StageDeletions => "stage_deletions",
            Self::CompactPingPong => "compact_pingpong",
            Self::BuildIndirectArgs => "build_indirect_args",
            Self::InstancedRender => "instanced_render",
            Self::TelemetrySyncBarrier => "telemetry_sync_barrier",
        }
    }

    /// Per-frame stages never require host read-back; telemetry is bulk-captured only at shutdown.
    #[must_use]
    pub const fn requires_host_readback(self) -> bool {
        false
    }
}

/// Dispatch/draw descriptor for one stage in [`FixedGpuSchedule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageDispatchDescriptor {
    /// Stage identity.
    pub stage: ScheduleStageKind,
    /// Indirect compute dispatch arguments.
    pub compute_args: DispatchIndirectArgs,
    /// Optional instanced indirect draw arguments (populated for `InstancedRender`).
    pub draw_args: Option<DrawIndirectArgs>,
    /// `true` when zero work is scheduled and the pass is skipped.
    pub skipped: bool,
}

/// Complete 7-stage fixed GPU schedule synthesized from device-side live counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedGpuSchedule {
    /// Frame index owning this schedule.
    pub frame_index: u64,
    /// Ordered descriptors for all 7 fixed stages.
    pub stages: [StageDispatchDescriptor; FIXED_SCHEDULE_STAGE_COUNT],
    /// Count of stages skipped because live/command count was zero.
    pub skipped_stage_count: u32,
    /// Sum of compute workgroups across all non-skipped stages.
    pub total_compute_groups: u32,
    /// Total instanced draw count scheduled in `InstancedRender`.
    pub total_draw_instances: u32,
}

impl FixedGpuSchedule {
    /// Build a 7-stage schedule from per-archetype live counts and queued command count.
    pub fn build_for_live_counts(
        frame_index: u64,
        live_counts: [u32; ARCHETYPE_COUNT],
        pending_commands: u32,
        vertices_per_archetype: [u32; ARCHETYPE_COUNT],
    ) -> Result<Self, SwarmError> {
        let mut total_live = 0_u32;
        let mut total_vertices_weighted = 0_u64;
        for i in 0..ARCHETYPE_COUNT {
            total_live =
                total_live
                    .checked_add(live_counts[i])
                    .ok_or(SwarmError::ArithmeticOverflow {
                        context: "schedule total live entity sum",
                    })?;
            total_vertices_weighted = total_vertices_weighted
                .checked_add(u64::from(live_counts[i]) * u64::from(vertices_per_archetype[i]))
                .ok_or(SwarmError::ArithmeticOverflow {
                    context: "schedule total instanced vertex sum",
                })?;
        }

        let avg_verts = if total_live == 0 {
            0
        } else {
            (total_vertices_weighted / u64::from(total_live)).min(u64::from(u32::MAX)) as u32
        };

        let upload_args =
            DispatchIndirectArgs::for_compute_1d(pending_commands, WORKGROUP_SIZE_1D)?;
        let step_args = DispatchIndirectArgs::for_compute_1d(total_live, WORKGROUP_SIZE_1D)?;
        let stage_del_args = DispatchIndirectArgs::for_compute_1d(total_live, WORKGROUP_SIZE_1D)?;
        let compact_args = DispatchIndirectArgs::for_compute_1d(total_live, WORKGROUP_SIZE_1D)?;
        let build_args =
            DispatchIndirectArgs::for_compute_1d(ARCHETYPE_COUNT as u32, WORKGROUP_SIZE_1D)?;
        let render_compute = DispatchIndirectArgs::for_compute_1d(total_live, WORKGROUP_SIZE_1D)?;
        let render_draw = DrawIndirectArgs::for_instanced(total_live, avg_verts);
        let telemetry_args = DispatchIndirectArgs::for_compute_1d(1, WORKGROUP_SIZE_1D)?;

        let stages = [
            StageDispatchDescriptor {
                stage: ScheduleStageKind::UploadCommands,
                compute_args: upload_args,
                draw_args: None,
                skipped: upload_args.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::StepSimulation,
                compute_args: step_args,
                draw_args: None,
                skipped: step_args.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::StageDeletions,
                compute_args: stage_del_args,
                draw_args: None,
                skipped: stage_del_args.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::CompactPingPong,
                compute_args: compact_args,
                draw_args: None,
                skipped: compact_args.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::BuildIndirectArgs,
                compute_args: build_args,
                draw_args: None,
                skipped: build_args.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::InstancedRender,
                compute_args: render_compute,
                draw_args: Some(render_draw),
                skipped: render_draw.is_skipped(),
            },
            StageDispatchDescriptor {
                stage: ScheduleStageKind::TelemetrySyncBarrier,
                compute_args: telemetry_args,
                draw_args: None,
                skipped: false,
            },
        ];

        let mut skipped_stage_count = 0_u32;
        let mut total_compute_groups = 0_u32;
        for s in &stages {
            if s.skipped {
                skipped_stage_count = skipped_stage_count.saturating_add(1);
            } else {
                total_compute_groups =
                    total_compute_groups.saturating_add(s.compute_args.group_count_x);
            }
        }

        Ok(Self {
            frame_index,
            stages,
            skipped_stage_count,
            total_compute_groups,
            total_draw_instances: render_draw.instance_count,
        })
    }

    /// Verify all 7 stages appear in canonical monotonic order with zero per-frame read-back.
    #[must_use]
    pub fn verify_stage_order(&self) -> bool {
        self.stages.iter().enumerate().all(|(idx, s)| {
            usize::from(s.stage.order_index()) == idx && !s.stage.requires_host_readback()
        })
    }
}
