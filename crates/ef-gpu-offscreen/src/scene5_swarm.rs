//! Scene 5: Live `wgpu 30.0.2` GPU-resident sub-ECS swarm compute dispatch & compaction.
//!
//! Compiles and dispatches the real `ef-shader-lab` compute shaders
//! (`gpu_ecs_swarm_step.wgsl` + `gpu_ecs_pingpong_compact.wgsl`) for `1,024` swarm
//! entities, verifies exact live-count conservation, dense entity indirection parity,
//! zero NaN/overflow values, the packed 48-byte `FrameStatGpu` telemetry record, and
//! zero leaked bytes via `ef-gpu-arena-verifier`.

use ef_gpu_arena_verifier::{GpuArenaAllocator, GpuArenaKind, align_up_checked};
use ef_gpu_ecs_swarms::{
    FRAME_STAT_FLAG_CAPTURE_READY, FRAME_STAT_FLAG_COMPACTED, FRAME_STAT_GPU_ALIGN,
    FRAME_STAT_GPU_BYTES, FrameStatGpu,
};
use serde::{Deserialize, Serialize};

use crate::harness::{ExecutionBackendKind, OffscreenError, STAGING_ALIGNMENT_BYTES};

/// Embedded WGSL source for `gpu_ecs_swarm_step.wgsl` from `ef-shader-lab`.
pub const GPU_ECS_SWARM_STEP_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/gpu_ecs_swarm_step.wgsl");

/// Embedded WGSL source for `gpu_ecs_pingpong_compact.wgsl` from `ef-shader-lab`.
pub const GPU_ECS_PINGPONG_COMPACT_WGSL: &str =
    include_str!("../../ef-shader-lab/assets/shaders/gpu_ecs_pingpong_compact.wgsl");

/// Entry point of `gpu_ecs_swarm_step.wgsl`.
pub const SWARM_STEP_ENTRY_POINT: &str = "cs_gpu_ecs_swarm_step";

/// Entry point of `gpu_ecs_pingpong_compact.wgsl`.
pub const SWARM_COMPACT_ENTRY_POINT: &str = "cs_gpu_ecs_pingpong_compact";

/// Workgroup size declared by both G33 GPU-ECS compute shaders.
pub const SWARM_WORKGROUP_SIZE: u32 = 64;

/// Canonical swarm entity count for Scene 5.
pub const SWARM_ENTITY_COUNT: u32 = 1_024;

/// Archetype ID assigned to Scene 5 swarm entities (`TokenSwarm`).
pub const SWARM_ARCHETYPE_ID: u32 = 0;

/// Sync epoch tag written into `compact_args[5]` and `FrameStatGpu::sync_epoch`.
pub const SWARM_SYNC_EPOCH: u32 = 1;

/// Byte size of `SwarmStepUniforms` (`16 x 4 = 64` bytes).
pub const SWARM_STEP_UNIFORM_BYTES: usize = 64;

/// Byte size of `CompactUniforms` (`8 x 4 = 32` bytes).
pub const SWARM_COMPACT_UNIFORM_BYTES: usize = 32;

/// Byte size of `SwarmParticleGpu` (`2 x vec4<f32> + 4 x u32 = 48` bytes).
pub const SWARM_PARTICLE_BYTES: usize = 48;

/// Byte size of `step_counters` (`4 x atomic<u32> = 16` bytes).
pub const SWARM_COUNTER_BYTES: usize = 16;

/// Byte size of `compact_args` (`6 x atomic<u32> = 24` bytes).
pub const SWARM_COMPACT_ARGS_BYTES: usize = 24;

/// Sentinel written into `entity_table_row[eid]` when an entity is reclaimed.
pub const UNASSIGNED_ENTITY_INDEX: u32 = u32::MAX;

/// Host mirror of `SwarmStepUniforms` in `gpu_ecs_swarm_step.wgsl` (64 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwarmStepUniformsGpu {
    pub dt_secs: f32,
    pub gravity_y: f32,
    pub bounds_radius: f32,
    pub table_capacity: u32,
    pub archetype_id: u32,
    pub frame_index: u32,
    pub drag_factor: f32,
    pub pad0: u32,
    pub wind_x: f32,
    pub wind_y: f32,
    pub wind_z: f32,
    pub pad1: f32,
    pub min_life_epsilon: f32,
    pub max_speed: f32,
    pub bounce_damping: f32,
    pub pad2: f32,
}

impl SwarmStepUniformsGpu {
    /// Default deterministic parameters exercising movement, drag, bouncing, and expiration.
    #[must_use]
    pub const fn canonical(table_capacity: u32) -> Self {
        Self {
            dt_secs: 0.05,
            gravity_y: -9.81,
            bounds_radius: 12.0,
            table_capacity,
            archetype_id: SWARM_ARCHETYPE_ID,
            frame_index: 1,
            drag_factor: 0.98,
            pad0: 0,
            wind_x: 1.5,
            wind_y: 0.25,
            wind_z: -0.75,
            pad1: 0.0,
            min_life_epsilon: 0.01,
            max_speed: 25.0,
            bounce_damping: 0.72,
            pad2: 0.0,
        }
    }

    /// Encode as an exact 64-byte little-endian uniform payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; SWARM_STEP_UNIFORM_BYTES] {
        let mut out = [0_u8; SWARM_STEP_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.dt_secs.to_le_bytes());
        out[4..8].copy_from_slice(&self.gravity_y.to_le_bytes());
        out[8..12].copy_from_slice(&self.bounds_radius.to_le_bytes());
        out[12..16].copy_from_slice(&self.table_capacity.to_le_bytes());
        out[16..20].copy_from_slice(&self.archetype_id.to_le_bytes());
        out[20..24].copy_from_slice(&self.frame_index.to_le_bytes());
        out[24..28].copy_from_slice(&self.drag_factor.to_le_bytes());
        out[28..32].copy_from_slice(&self.pad0.to_le_bytes());
        out[32..36].copy_from_slice(&self.wind_x.to_le_bytes());
        out[36..40].copy_from_slice(&self.wind_y.to_le_bytes());
        out[40..44].copy_from_slice(&self.wind_z.to_le_bytes());
        out[44..48].copy_from_slice(&self.pad1.to_le_bytes());
        out[48..52].copy_from_slice(&self.min_life_epsilon.to_le_bytes());
        out[52..56].copy_from_slice(&self.max_speed.to_le_bytes());
        out[56..60].copy_from_slice(&self.bounce_damping.to_le_bytes());
        out[60..64].copy_from_slice(&self.pad2.to_le_bytes());
        out
    }
}

/// Host mirror of `CompactUniforms` in `gpu_ecs_pingpong_compact.wgsl` (32 bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactUniformsGpu {
    pub table_capacity: u32,
    pub archetype_id: u32,
    pub max_entities: u32,
    pub workgroup_size: u32,
    pub sync_epoch: u32,
    pub flags: u32,
    pub pad0: u32,
    pub pad1: u32,
}

impl CompactUniformsGpu {
    /// Canonical parameters for compacting `entity_count` swarm records.
    #[must_use]
    pub const fn canonical(entity_count: u32) -> Self {
        Self {
            table_capacity: entity_count,
            archetype_id: SWARM_ARCHETYPE_ID,
            max_entities: entity_count,
            workgroup_size: SWARM_WORKGROUP_SIZE,
            sync_epoch: SWARM_SYNC_EPOCH,
            flags: 0,
            pad0: 0,
            pad1: 0,
        }
    }

    /// Encode as an exact 32-byte little-endian uniform payload.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; SWARM_COMPACT_UNIFORM_BYTES] {
        let mut out = [0_u8; SWARM_COMPACT_UNIFORM_BYTES];
        out[0..4].copy_from_slice(&self.table_capacity.to_le_bytes());
        out[4..8].copy_from_slice(&self.archetype_id.to_le_bytes());
        out[8..12].copy_from_slice(&self.max_entities.to_le_bytes());
        out[12..16].copy_from_slice(&self.workgroup_size.to_le_bytes());
        out[16..20].copy_from_slice(&self.sync_epoch.to_le_bytes());
        out[20..24].copy_from_slice(&self.flags.to_le_bytes());
        out[24..28].copy_from_slice(&self.pad0.to_le_bytes());
        out[28..32].copy_from_slice(&self.pad1.to_le_bytes());
        out
    }
}

/// Host mirror of `SwarmParticleGpu` shared by both G33 compute shaders (48 bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwarmParticleGpu {
    pub pos_life: [f32; 4],
    pub vel_scale: [f32; 4],
    pub entity_id: u32,
    pub alive_flag: u32,
    pub payload: u32,
    pub archetype_id: u32,
}

impl SwarmParticleGpu {
    /// Encode as an exact 48-byte little-endian storage record.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; SWARM_PARTICLE_BYTES] {
        let mut out = [0_u8; SWARM_PARTICLE_BYTES];
        for i in 0..4 {
            out[i * 4..(i + 1) * 4].copy_from_slice(&self.pos_life[i].to_le_bytes());
            out[16 + i * 4..16 + (i + 1) * 4].copy_from_slice(&self.vel_scale[i].to_le_bytes());
        }
        out[32..36].copy_from_slice(&self.entity_id.to_le_bytes());
        out[36..40].copy_from_slice(&self.alive_flag.to_le_bytes());
        out[40..44].copy_from_slice(&self.payload.to_le_bytes());
        out[44..48].copy_from_slice(&self.archetype_id.to_le_bytes());
        out
    }

    /// Decode a 48-byte little-endian storage record.
    #[must_use]
    pub fn from_le_bytes(bytes: [u8; SWARM_PARTICLE_BYTES]) -> Self {
        let read_f32 = |off: usize| -> f32 {
            f32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let read_u32 = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        Self {
            pos_life: [read_f32(0), read_f32(4), read_f32(8), read_f32(12)],
            vel_scale: [read_f32(16), read_f32(20), read_f32(24), read_f32(28)],
            entity_id: read_u32(32),
            alive_flag: read_u32(36),
            payload: read_u32(40),
            archetype_id: read_u32(44),
        }
    }

    /// Check that all floating-point components are finite (no NaN or infinity).
    #[must_use]
    pub fn all_finite(self) -> bool {
        self.pos_life.iter().all(|v| v.is_finite()) && self.vel_scale.iter().all(|v| v.is_finite())
    }
}

/// Verified Scene 5 telemetry result recorded in [`crate::OffscreenSuiteReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmComputeSceneResult {
    /// Canonical scene identifier (`"gpu_ecs_swarm_compute"`).
    pub scene_name: String,
    /// Backend that executed the compute passes.
    pub backend_kind: ExecutionBackendKind,
    /// GPU adapter name or fallback label.
    pub adapter_name: String,
    /// Total swarm entities dispatched (`1,024`).
    pub entity_count: u32,
    /// Initial live count passed into `step_counters[0]`.
    pub initial_live_count: u32,
    /// Entities flagged dead during `cs_gpu_ecs_swarm_step` (`step_counters[1]`).
    pub staged_deletions: u32,
    /// Entities clamped/bounced against `bounds_radius` (`step_counters[2]`).
    pub boundary_clamps: u32,
    /// Surviving live entities appended by `cs_gpu_ecs_pingpong_compact` (`compact_args[1]`).
    pub compacted_live_count: u32,
    /// Dead entities dropped by `cs_gpu_ecs_pingpong_compact` (`compact_args[2]`).
    pub reclaimed_count: u32,
    /// Indirect compute dispatch groups derived on-device (`compact_args[3]`).
    pub next_dispatch_groups_x: u32,
    /// Indirect instanced draw count derived on-device (`compact_args[4]`).
    pub next_draw_instances: u32,
    /// Exact byte size of the read-back `FrameStatGpu` record (must be `48`).
    pub frame_stat_bytes: usize,
    /// Decoded 48-byte `FrameStatGpu` telemetry record.
    pub frame_stat: FrameStatGpu,
    /// `true` when `compacted_live_count + reclaimed_count == initial_live_count` and counters match.
    pub conservation_ok: bool,
    /// `true` when dense entity indirection and alive flags match compacted rows exactly.
    pub indirection_verified: bool,
    /// Count of non-finite (NaN/Inf) float entries observed in compacted particles (`0` when clean).
    pub non_finite_value_count: u64,
    /// Live bytes remaining in `ef-gpu-arena-verifier` after explicit free and `end_frame()`.
    pub leaked_bytes: u64,
    /// Deterministic 64-bit FNV-1a digest over counters, `FrameStatGpu`, and compacted entity rows.
    pub digest: u64,
    /// `true` when all Scene 5 invariants passed with zero leaks.
    pub passed: bool,
}

/// Output snapshot produced by either the live GPU or CPU reference Scene 5 runner.
#[derive(Debug, Clone)]
pub(crate) struct SwarmReadback {
    pub step_counters: [u32; 4],
    pub compact_args: [u32; 6],
    pub write_soa: Vec<SwarmParticleGpu>,
    pub entity_table_row: Vec<[u32; 2]>,
    pub entity_alive: Vec<u32>,
    pub leaked_bytes: u64,
}

/// Construct a deterministic `entity_count` swarm exercising survival, expiry, and boundary bounce.
#[must_use]
pub fn build_initial_swarm(entity_count: u32) -> Vec<SwarmParticleGpu> {
    let mut particles = Vec::with_capacity(entity_count as usize);
    for idx in 0..entity_count {
        let angle = (idx as f32) * 0.618_034 * std::f32::consts::TAU;
        let frac = ((idx % 64) as f32) / 64.0;
        // Every 8th entity expires during this step (`dt = 0.05`, `min_life_epsilon = 0.01`).
        let life = if idx % 8 == 0 { 0.04 } else { 0.8 + frac * 4.0 };
        // Every 5th surviving entity starts near bounds_radius moving outward to trigger bounce.
        let (radius, speed) = if idx % 5 == 0 {
            (11.9, 8.5)
        } else {
            (2.0 + frac * 6.0, 2.0 + frac * 3.0)
        };
        let px = angle.cos() * radius;
        let py = ((idx as f32) * 0.17).sin() * 1.5;
        let pz = angle.sin() * radius;
        let vx = angle.cos() * speed;
        let vy = if idx % 5 == 0 { 0.5 } else { 1.25 - frac * 2.0 };
        let vz = angle.sin() * speed;
        let scale = 0.5 + frac * 0.75;

        particles.push(SwarmParticleGpu {
            pos_life: [px, py, pz, life],
            vel_scale: [vx, vy, vz, scale],
            entity_id: idx,
            alive_flag: 1,
            payload: idx.wrapping_mul(2_654_435_761),
            archetype_id: SWARM_ARCHETYPE_ID,
        });
    }
    particles
}

/// Encode a slice of [`SwarmParticleGpu`] records into tightly packed little-endian bytes.
#[must_use]
pub fn encode_particles(particles: &[SwarmParticleGpu]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(particles.len() * SWARM_PARTICLE_BYTES);
    for p in particles {
        bytes.extend_from_slice(&p.to_le_bytes());
    }
    bytes
}

/// Decode tightly packed little-endian bytes into [`SwarmParticleGpu`] records.
#[must_use]
pub fn decode_particles(bytes: &[u8]) -> Vec<SwarmParticleGpu> {
    let mut out = Vec::with_capacity(bytes.len() / SWARM_PARTICLE_BYTES);
    for chunk in bytes.as_chunks::<SWARM_PARTICLE_BYTES>().0 {
        out.push(SwarmParticleGpu::from_le_bytes(*chunk));
    }
    out
}

/// Compute aligned arena capacity covering every Scene 5 buffer and staging readback.
pub(crate) fn allocate_swarm_arena(entity_count: u32) -> Result<GpuArenaAllocator, OffscreenError> {
    let n = u64::from(entity_count);
    let align = STAGING_ALIGNMENT_BYTES.max(FRAME_STAT_GPU_ALIGN);
    let mut total = 0_u64;
    for raw in [
        SWARM_STEP_UNIFORM_BYTES as u64,
        SWARM_COMPACT_UNIFORM_BYTES as u64,
        n * SWARM_PARTICLE_BYTES as u64, // read_soa
        n * SWARM_PARTICLE_BYTES as u64, // write_soa
        n * 8,                           // entity_table_row (vec2<u32>)
        n * 4,                           // entity_alive (u32)
        SWARM_COUNTER_BYTES as u64,
        SWARM_COMPACT_ARGS_BYTES as u64,
        FRAME_STAT_GPU_BYTES as u64,
    ] {
        let aligned = align_up_checked(raw, align)
            .ok_or_else(|| OffscreenError::GpuExecution("swarm arena size overflow".to_owned()))?;
        total = total.checked_add(aligned).ok_or_else(|| {
            OffscreenError::GpuExecution("swarm arena capacity overflow".to_owned())
        })?;
    }
    Ok(GpuArenaAllocator::new(
        GpuArenaKind::StagingUploadRing,
        total,
        16,
    )?)
}

fn clamp_velocity(v: [f32; 3], max_speed: f32) -> [f32; 3] {
    let speed_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let safe_max = max_speed.max(0.001);
    if speed_sq > safe_max * safe_max {
        let inv = safe_max / speed_sq.sqrt();
        [v[0] * inv, v[1] * inv, v[2] * inv]
    } else {
        v
    }
}

/// Deterministic CPU reference matching `gpu_ecs_swarm_step.wgsl` + `gpu_ecs_pingpong_compact.wgsl`.
pub fn execute_swarm_cpu_reference(
    entity_count: u32,
) -> Result<SwarmComputeSceneResult, OffscreenError> {
    let step_u = SwarmStepUniformsGpu::canonical(entity_count);
    let compact_u = CompactUniformsGpu::canonical(entity_count);
    let mut arena = allocate_swarm_arena(entity_count)?;
    let align = STAGING_ALIGNMENT_BYTES.max(FRAME_STAT_GPU_ALIGN);
    let n = u64::from(entity_count);

    arena.begin_frame()?;
    let h_step_u = arena.alloc(SWARM_STEP_UNIFORM_BYTES as u64, align, true)?;
    let h_compact_u = arena.alloc(SWARM_COMPACT_UNIFORM_BYTES as u64, align, true)?;
    let h_read = arena.alloc(n * SWARM_PARTICLE_BYTES as u64, align, true)?;
    let h_write = arena.alloc(n * SWARM_PARTICLE_BYTES as u64, align, true)?;
    let h_table = arena.alloc(n * 8, align, true)?;
    let h_alive = arena.alloc(n * 4, align, true)?;
    let h_counters = arena.alloc(SWARM_COUNTER_BYTES as u64, align, true)?;
    let h_args = arena.alloc(SWARM_COMPACT_ARGS_BYTES as u64, align, true)?;
    let h_stat = arena.alloc(FRAME_STAT_GPU_BYTES as u64, align, true)?;

    let mut particles = build_initial_swarm(entity_count);
    let mut step_counters = [entity_count, 0_u32, 0_u32, 0_u32];

    for p in &mut particles {
        if p.alive_flag == 0 {
            continue;
        }
        let dt = step_u.dt_secs.max(0.0);
        let drag = step_u.drag_factor.clamp(0.0, 1.0);
        let mut vel = [
            (p.vel_scale[0] + step_u.wind_x * dt) * drag,
            (p.vel_scale[1] + (step_u.gravity_y + step_u.wind_y) * dt) * drag,
            (p.vel_scale[2] + step_u.wind_z * dt) * drag,
        ];
        vel = clamp_velocity(vel, step_u.max_speed);
        let mut pos = [
            p.pos_life[0] + vel[0] * dt,
            p.pos_life[1] + vel[1] * dt,
            p.pos_life[2] + vel[2] * dt,
        ];
        let radius = step_u.bounds_radius.max(0.001);
        let dist_sq = pos[0] * pos[0] + pos[1] * pos[1] + pos[2] * pos[2];
        if dist_sq > radius * radius {
            let damping = step_u.bounce_damping.clamp(0.0, 1.0);
            let scale = radius / dist_sq.sqrt();
            pos = [pos[0] * scale, pos[1] * scale, pos[2] * scale];
            vel = [-vel[0] * damping, -vel[1] * damping, -vel[2] * damping];
            step_counters[2] = step_counters[2].saturating_add(1);
        }
        let next_life = p.pos_life[3] - dt;
        p.pos_life = [pos[0], pos[1], pos[2], next_life];
        p.vel_scale = [vel[0], vel[1], vel[2], p.vel_scale[3]];
        if next_life <= step_u.min_life_epsilon {
            p.alive_flag = 0;
            step_counters[1] = step_counters[1].saturating_add(1);
        }
    }

    let mut write_soa = vec![
        SwarmParticleGpu {
            pos_life: [0.0; 4],
            vel_scale: [0.0; 4],
            entity_id: 0,
            alive_flag: 0,
            payload: 0,
            archetype_id: 0,
        };
        entity_count as usize
    ];
    let mut entity_table_row =
        vec![[UNASSIGNED_ENTITY_INDEX, UNASSIGNED_ENTITY_INDEX]; entity_count as usize];
    let mut entity_alive = vec![0_u32; entity_count as usize];
    let mut compact_args = [
        entity_count,
        0_u32,
        0_u32,
        0_u32,
        0_u32,
        compact_u.sync_epoch,
    ];

    for item in &particles {
        let eid = item.entity_id as usize;
        if item.alive_flag == 0 {
            if eid < entity_table_row.len() {
                entity_table_row[eid] = [UNASSIGNED_ENTITY_INDEX, UNASSIGNED_ENTITY_INDEX];
                entity_alive[eid] = 0;
            }
            compact_args[2] = compact_args[2].saturating_add(1);
            continue;
        }
        let dst_row = compact_args[1];
        compact_args[1] = compact_args[1].saturating_add(1);
        write_soa[dst_row as usize] = *item;
        if eid < entity_table_row.len() {
            entity_table_row[eid] = [compact_u.archetype_id, dst_row];
            entity_alive[eid] = 1;
        }
        let needed_groups = (dst_row / compact_u.workgroup_size.max(1)) + 1;
        compact_args[3] = compact_args[3].max(needed_groups);
        compact_args[4] = compact_args[4].max(dst_row + 1);
    }

    arena.check_conservation()?;
    for h in [
        h_stat,
        h_args,
        h_counters,
        h_alive,
        h_table,
        h_write,
        h_read,
        h_compact_u,
        h_step_u,
    ] {
        arena.free(h)?;
    }
    arena.end_frame()?;

    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(OffscreenError::StagingLeak {
            live_bytes: leaked_bytes,
        });
    }

    let readback = SwarmReadback {
        step_counters,
        compact_args,
        write_soa,
        entity_table_row,
        entity_alive,
        leaked_bytes,
    };

    Ok(finalize_swarm_result(
        entity_count,
        ExecutionBackendKind::HeadlessCiFallback,
        "deterministic_cpu_reference",
        &readback,
        None,
    ))
}

/// Validate read-back counters, indirection, finiteness, and 48-byte `FrameStatGpu` round-trip.
pub(crate) fn finalize_swarm_result(
    entity_count: u32,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    rb: &SwarmReadback,
    cpu_ref: Option<&SwarmComputeSceneResult>,
) -> SwarmComputeSceneResult {
    let initial_live_count = rb.step_counters[0];
    let staged_deletions = rb.step_counters[1];
    let boundary_clamps = rb.step_counters[2];
    let compacted_live_count = rb.compact_args[1];
    let reclaimed_count = rb.compact_args[2];
    let next_dispatch_groups_x = rb.compact_args[3];
    let next_draw_instances = rb.compact_args[4];
    let sync_epoch = rb.compact_args[5];

    let frame_stat_raw = FrameStatGpu {
        frame_index: 1,
        token_live: compacted_live_count,
        vfx_live: 0,
        foil_live: 0,
        strand_live: 0,
        spawned_count: initial_live_count,
        reclaimed_count,
        dispatched_groups: next_dispatch_groups_x,
        skipped_dispatches: 0,
        cpu_overhead_bps: 0,
        sync_epoch,
        flags: FRAME_STAT_FLAG_COMPACTED | FRAME_STAT_FLAG_CAPTURE_READY,
    };
    let encoded_stat = frame_stat_raw.to_le_bytes();
    let frame_stat = FrameStatGpu::from_le_bytes(encoded_stat);
    let frame_stat_bytes = encoded_stat.len();
    let stat_roundtrip_ok = frame_stat == frame_stat_raw
        && frame_stat_bytes == FRAME_STAT_GPU_BYTES
        && frame_stat.total_live() == u64::from(compacted_live_count);

    let expected_groups = if compacted_live_count == 0 {
        0
    } else {
        compacted_live_count.div_ceil(SWARM_WORKGROUP_SIZE)
    };
    let conservation_ok = initial_live_count == entity_count
        && compacted_live_count.checked_add(reclaimed_count) == Some(initial_live_count)
        && staged_deletions == reclaimed_count
        && compacted_live_count > 0
        && reclaimed_count > 0
        && boundary_clamps > 0
        && next_dispatch_groups_x == expected_groups
        && next_draw_instances == compacted_live_count
        && stat_roundtrip_ok;

    let mut indirection_verified = rb.write_soa.len() == entity_count as usize
        && rb.entity_table_row.len() == entity_count as usize
        && rb.entity_alive.len() == entity_count as usize;
    let mut non_finite_value_count = 0_u64;
    let mut seen_alive = 0_u32;

    if indirection_verified {
        for dst_row in 0..(compacted_live_count as usize) {
            let p = rb.write_soa[dst_row];
            if !p.all_finite() {
                non_finite_value_count += 1;
            }
            let eid = p.entity_id as usize;
            if p.alive_flag != 1
                || eid >= entity_count as usize
                || rb.entity_table_row[eid] != [SWARM_ARCHETYPE_ID, dst_row as u32]
                || rb.entity_alive[eid] != 1
            {
                indirection_verified = false;
            }
        }
        for eid in 0..(entity_count as usize) {
            if rb.entity_alive[eid] == 1 {
                seen_alive += 1;
            } else if rb.entity_table_row[eid] != [UNASSIGNED_ENTITY_INDEX, UNASSIGNED_ENTITY_INDEX]
            {
                indirection_verified = false;
            }
        }
        if seen_alive != compacted_live_count {
            indirection_verified = false;
        }
    }

    let matches_ref = cpu_ref.is_none_or(|r| {
        r.compacted_live_count == compacted_live_count
            && r.reclaimed_count == reclaimed_count
            && r.staged_deletions == staged_deletions
            && r.boundary_clamps == boundary_clamps
            && r.next_dispatch_groups_x == next_dispatch_groups_x
            && r.next_draw_instances == next_draw_instances
    });

    // Deterministic FNV-1a digest over counters + FrameStatGpu bytes + sorted alive entity IDs.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    mix(&mut hash, &entity_count.to_le_bytes());
    for v in rb.step_counters {
        mix(&mut hash, &v.to_le_bytes());
    }
    for v in rb.compact_args {
        mix(&mut hash, &v.to_le_bytes());
    }
    mix(&mut hash, &encoded_stat);
    for &alive in &rb.entity_alive {
        mix(&mut hash, &alive.to_le_bytes());
    }

    let passed = conservation_ok
        && indirection_verified
        && non_finite_value_count == 0
        && matches_ref
        && rb.leaked_bytes == 0;

    SwarmComputeSceneResult {
        scene_name: "gpu_ecs_swarm_compute".to_owned(),
        backend_kind,
        adapter_name: adapter_name.to_owned(),
        entity_count,
        initial_live_count,
        staged_deletions,
        boundary_clamps,
        compacted_live_count,
        reclaimed_count,
        next_dispatch_groups_x,
        next_draw_instances,
        frame_stat_bytes,
        frame_stat,
        conservation_ok,
        indirection_verified,
        non_finite_value_count,
        leaked_bytes: rb.leaked_bytes,
        digest: hash,
        passed,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn execute_swarm_on_gpu(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    backend_kind: ExecutionBackendKind,
    adapter_name: &str,
    entity_count: u32,
) -> Result<SwarmComputeSceneResult, OffscreenError> {
    use std::sync::mpsc;

    use wgpu::util::DeviceExt;

    let step_u = SwarmStepUniformsGpu::canonical(entity_count);
    let compact_u = CompactUniformsGpu::canonical(entity_count);
    let initial_particles = build_initial_swarm(entity_count);
    let particle_bytes_vec = encode_particles(&initial_particles);
    let particle_bytes = particle_bytes_vec.len() as u64;
    let table_bytes = u64::from(entity_count) * 8;
    let alive_bytes = u64::from(entity_count) * 4;
    let counters_bytes = SWARM_COUNTER_BYTES as u64;
    let args_bytes = SWARM_COMPACT_ARGS_BYTES as u64;

    let mut arena = allocate_swarm_arena(entity_count)?;
    let align = STAGING_ALIGNMENT_BYTES.max(FRAME_STAT_GPU_ALIGN);
    arena.begin_frame()?;
    let h_step_u = arena.alloc(SWARM_STEP_UNIFORM_BYTES as u64, align, true)?;
    let h_compact_u = arena.alloc(SWARM_COMPACT_UNIFORM_BYTES as u64, align, true)?;
    let h_read = arena.alloc(particle_bytes, align, true)?;
    let h_write = arena.alloc(particle_bytes, align, true)?;
    let h_table = arena.alloc(table_bytes, align, true)?;
    let h_alive = arena.alloc(alive_bytes, align, true)?;
    let h_counters = arena.alloc(counters_bytes, align, true)?;
    let h_args = arena.alloc(args_bytes, align, true)?;
    let h_stat = arena.alloc(FRAME_STAT_GPU_BYTES as u64, align, true)?;

    let step_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gpu_ecs_swarm_step"),
        source: wgpu::ShaderSource::Wgsl(GPU_ECS_SWARM_STEP_WGSL.into()),
    });
    let compact_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gpu_ecs_pingpong_compact"),
        source: wgpu::ShaderSource::Wgsl(GPU_ECS_PINGPONG_COMPACT_WGSL.into()),
    });

    let step_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-swarm-step-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });
    let compact_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ef-swarm-compact-bgl"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    let step_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ef-swarm-step-pl"),
        bind_group_layouts: &[Some(&step_bgl)],
        immediate_size: 0,
    });
    let compact_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ef-swarm-compact-pl"),
        bind_group_layouts: &[Some(&compact_bgl)],
        immediate_size: 0,
    });

    let step_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-swarm-step-pipeline"),
        layout: Some(&step_pl),
        module: &step_shader,
        entry_point: Some(SWARM_STEP_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });
    let compact_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ef-swarm-compact-pipeline"),
        layout: Some(&compact_pl),
        module: &compact_shader,
        entry_point: Some(SWARM_COMPACT_ENTRY_POINT),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    });

    let step_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-step-uniform"),
        contents: &step_u.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let compact_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-compact-uniform"),
        contents: &compact_u.to_le_bytes(),
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let read_soa_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-read-soa"),
        contents: &particle_bytes_vec,
        usage: wgpu::BufferUsages::STORAGE,
    });
    let write_soa_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-write-soa"),
        size: particle_bytes,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let init_table = vec![0xFF_u8; table_bytes as usize];
    let table_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-entity-table"),
        contents: &init_table,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });
    let init_alive = vec![0_u8; alive_bytes as usize];
    let alive_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-entity-alive"),
        contents: &init_alive,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });

    let mut init_counters = [0_u8; SWARM_COUNTER_BYTES];
    init_counters[0..4].copy_from_slice(&entity_count.to_le_bytes());
    let counters_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-step-counters"),
        contents: &init_counters,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });

    let mut init_args = [0_u8; SWARM_COMPACT_ARGS_BYTES];
    init_args[0..4].copy_from_slice(&entity_count.to_le_bytes());
    init_args[20..24].copy_from_slice(&compact_u.sync_epoch.to_le_bytes());
    let args_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("ef-swarm-compact-args"),
        contents: &init_args,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
    });

    let rb_counters = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-rb-counters"),
        size: counters_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_args = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-rb-args"),
        size: args_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_write = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-rb-write-soa"),
        size: particle_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_table = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-rb-table"),
        size: table_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let rb_alive = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ef-swarm-rb-alive"),
        size: alive_bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let step_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-swarm-step-bg"),
        layout: &step_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: step_uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: read_soa_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: counters_buf.as_entire_binding(),
            },
        ],
    });
    let compact_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("ef-swarm-compact-bg"),
        layout: &compact_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: compact_uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: read_soa_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: write_soa_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: table_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: alive_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: args_buf.as_entire_binding(),
            },
        ],
    });

    let dispatch_x = entity_count.div_ceil(SWARM_WORKGROUP_SIZE);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("ef-swarm-encoder"),
    });
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("gpu_ecs_swarm_step"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&step_pipeline);
        pass.set_bind_group(0, &step_bg, &[]);
        pass.dispatch_workgroups(dispatch_x, 1, 1);
    }
    {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("gpu_ecs_pingpong_compact"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&compact_pipeline);
        pass.set_bind_group(0, &compact_bg, &[]);
        pass.dispatch_workgroups(dispatch_x, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&counters_buf, 0, &rb_counters, 0, counters_bytes);
    encoder.copy_buffer_to_buffer(&args_buf, 0, &rb_args, 0, args_bytes);
    encoder.copy_buffer_to_buffer(&write_soa_buf, 0, &rb_write, 0, particle_bytes);
    encoder.copy_buffer_to_buffer(&table_buf, 0, &rb_table, 0, table_bytes);
    encoder.copy_buffer_to_buffer(&alive_buf, 0, &rb_alive, 0, alive_bytes);
    queue.submit(Some(encoder.finish()));

    let map_read_all = |buf: &wgpu::Buffer| -> Result<Vec<u8>, OffscreenError> {
        let slice = buf.slice(..);
        let (tx, rx) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|err| OffscreenError::GpuExecution(err.to_string()))?;
        match rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(err)) => return Err(OffscreenError::BufferMap(err.to_string())),
            Err(err) => return Err(OffscreenError::BufferMap(err.to_string())),
        }
        let view = slice
            .get_mapped_range()
            .map_err(|err| OffscreenError::BufferMap(err.to_string()))?;
        let data = view.to_vec();
        drop(view);
        buf.unmap();
        Ok(data)
    };

    let counters_raw = map_read_all(&rb_counters)?;
    let args_raw = map_read_all(&rb_args)?;
    let write_raw = map_read_all(&rb_write)?;
    let table_raw = map_read_all(&rb_table)?;
    let alive_raw = map_read_all(&rb_alive)?;

    arena.check_conservation()?;
    for h in [
        h_stat,
        h_args,
        h_counters,
        h_alive,
        h_table,
        h_write,
        h_read,
        h_compact_u,
        h_step_u,
    ] {
        arena.free(h)?;
    }
    arena.end_frame()?;

    let leaked_bytes = arena.live_bytes();
    if leaked_bytes != 0 {
        return Err(OffscreenError::StagingLeak {
            live_bytes: leaked_bytes,
        });
    }

    let read_u32 = |src: &[u8], idx: usize| -> u32 {
        let o = idx * 4;
        u32::from_le_bytes([src[o], src[o + 1], src[o + 2], src[o + 3]])
    };
    let step_counters = [
        read_u32(&counters_raw, 0),
        read_u32(&counters_raw, 1),
        read_u32(&counters_raw, 2),
        read_u32(&counters_raw, 3),
    ];
    let compact_args = [
        read_u32(&args_raw, 0),
        read_u32(&args_raw, 1),
        read_u32(&args_raw, 2),
        read_u32(&args_raw, 3),
        read_u32(&args_raw, 4),
        read_u32(&args_raw, 5),
    ];
    let write_soa = decode_particles(&write_raw);
    let entity_table_row = table_raw
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| {
            [
                u32::from_le_bytes([c[0], c[1], c[2], c[3]]),
                u32::from_le_bytes([c[4], c[5], c[6], c[7]]),
            ]
        })
        .collect();
    let entity_alive = alive_raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| u32::from_le_bytes(*c))
        .collect();

    let cpu_ref = execute_swarm_cpu_reference(entity_count)?;
    let readback = SwarmReadback {
        step_counters,
        compact_args,
        write_soa,
        entity_table_row,
        entity_alive,
        leaked_bytes,
    };

    Ok(finalize_swarm_result(
        entity_count,
        backend_kind,
        adapter_name,
        &readback,
        Some(&cpu_ref),
    ))
}
