//! Exact `#[repr(C)]` POD uniform and storage element layouts matching the four
//! `naga 30.0.2`-verified compute shaders byte-for-byte.

use serde::{Deserialize, Serialize};

/// Workgroup size along X shared by all four compute kernels.
pub const WORKGROUP_SIZE_X: u32 = 64;

/// Default particle count for the rain and splash simulation kernel.
pub const DEFAULT_RAIN_PARTICLE_COUNT: u32 = 65_536;

/// Default batched ray count for the acoustic occlusion kernel.
pub const DEFAULT_ACOUSTIC_RAY_COUNT: u32 = 16_384;

/// Default element count for the character/cloth wetness rivulet kernel.
pub const DEFAULT_WETNESS_ELEMENT_COUNT: u32 = 16_384;

/// Default record count for the tabletop token swarm compaction kernel.
pub const DEFAULT_TOKEN_SWARM_COUNT: u32 = 10_000;

/// Sentinel primitive index indicating no intersection hit.
pub const INVALID_PRIM_INDEX: u32 = u32::MAX;

/// Acoustic hit kind: no hit.
pub const ACOUSTIC_PRIM_NONE: u32 = 0;

/// Acoustic hit kind: axis-aligned bounding box.
pub const ACOUSTIC_PRIM_AABB: u32 = 1;

/// Acoustic hit kind: triangle.
pub const ACOUSTIC_PRIM_TRI: u32 = 2;

/// Uniform flag bit enabling double-sided triangle intersection globally.
pub const ACOUSTIC_FLAG_DOUBLE_SIDED: u32 = 1;

/// Uniform flag bit enabling exponential air absorption across 3 bands.
pub const ACOUSTIC_FLAG_AIR_ABSORPTION: u32 = 2;

/// Uniform flag bit enabling frustum cone clipping in token compaction.
pub const TOKEN_FLAG_CONE_CLIP: u32 = 1;

/// Uniform flag bit enabling world axis-aligned box clipping in token compaction.
pub const TOKEN_FLAG_BOX_CLIP: u32 = 2;

/// Uniform flag bit requiring `stack_count >= min_stack_count`.
pub const TOKEN_FLAG_MIN_STACK: u32 = 4;

/// Compute ceil division `ceil(elements / divisor)` with saturation on zero divisor.
#[must_use]
pub const fn ceil_div(elements: u32, divisor: u32) -> u32 {
    if divisor == 0 {
        return 0;
    }
    elements.div_ceil(divisor)
}

/// Returns the 1D workgroup dispatch count for `elements` using [`WORKGROUP_SIZE_X`].
#[must_use]
pub const fn dispatch_groups_for(elements: u32) -> u32 {
    ceil_div(elements, WORKGROUP_SIZE_X)
}

/// Uniform block for `gpu_rain_splash_sim.wesl` (80 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RainSimUniforms {
    /// `[cam_x, cam_y, cam_z, dt_s]`.
    pub cam_center_dt: [f32; 4],
    /// `[half_x, half_y, half_z, ground_y]`.
    pub box_half_extents_ground: [f32; 4],
    /// `[wind_x, wind_y, wind_z, fall_speed]`.
    pub wind_fall: [f32; 4],
    /// `[rain_intensity, bounce_damping, splash_duration_s, max_speed]`.
    pub rain_params: [f32; 4],
    /// Active raindrop count upper bound.
    pub particle_count: u32,
    /// Monotonic frame index driving deterministic hash respawn.
    pub frame_index: u32,
    /// Global simulation seed.
    pub seed: u32,
    /// Reserved flags (must be `0` when unused).
    pub flags: u32,
}

impl Default for RainSimUniforms {
    fn default() -> Self {
        Self {
            cam_center_dt: [0.0, 12.0, 0.0, 1.0 / 60.0],
            box_half_extents_ground: [24.0, 14.0, 24.0, 0.0],
            wind_fall: [2.5, 0.0, -1.2, -14.0],
            rain_params: [0.85, 0.35, 0.45, 32.0],
            particle_count: DEFAULT_RAIN_PARTICLE_COUNT,
            frame_index: 0,
            seed: 0x517c_c1b7,
            flags: 0,
        }
    }
}

impl RainSimUniforms {
    /// Byte size matching WGSL uniform reflection.
    pub const BYTE_SIZE: usize = 80;

    /// Serialize into little-endian bytes without `unsafe`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        write_f32_slice(&mut out[0..16], &self.cam_center_dt);
        write_f32_slice(&mut out[16..32], &self.box_half_extents_ground);
        write_f32_slice(&mut out[32..48], &self.wind_fall);
        write_f32_slice(&mut out[48..64], &self.rain_params);
        out[64..68].copy_from_slice(&self.particle_count.to_le_bytes());
        out[68..72].copy_from_slice(&self.frame_index.to_le_bytes());
        out[72..76].copy_from_slice(&self.seed.to_le_bytes());
        out[76..80].copy_from_slice(&self.flags.to_le_bytes());
        out
    }
}

/// Storage element for `gpu_rain_splash_sim.wesl` (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct RainParticleGpu {
    /// `[pos_x, pos_y, pos_z, age_s]`.
    pub pos_age: [f32; 4],
    /// `[vel_x, vel_y, vel_z, max_life_s]`.
    pub vel_life: [f32; 4],
    /// `[splash_x, splash_z, splash_life_s, splash_strength]`.
    pub splash_pos_strength: [f32; 4],
}

impl RainParticleGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 48;

    /// Serialize into little-endian bytes without `unsafe`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        write_f32_slice(&mut out[0..16], &self.pos_age);
        write_f32_slice(&mut out[16..32], &self.vel_life);
        write_f32_slice(&mut out[32..48], &self.splash_pos_strength);
        out
    }
}

/// Uniform block for `gpu_acoustic_ray_batch.wesl` (32 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticBatchUniforms {
    /// Number of rays in the batch.
    pub ray_count: u32,
    /// Number of AABBs in the scene buffer.
    pub aabb_count: u32,
    /// Number of triangles in the scene buffer.
    pub tri_count: u32,
    /// Bitfield using `ACOUSTIC_FLAG_*`.
    pub flags: u32,
    /// Minimum parametric hit distance along each ray segment.
    pub t_min: f32,
    /// Low-band (250 Hz) exponential air absorption coefficient (`1/m`).
    pub air_coeff_low: f32,
    /// Mid-band (1 kHz) exponential air absorption coefficient (`1/m`).
    pub air_coeff_mid: f32,
    /// High-band (4 kHz) exponential air absorption coefficient (`1/m`).
    pub air_coeff_high: f32,
}

impl Default for AcousticBatchUniforms {
    fn default() -> Self {
        Self {
            ray_count: DEFAULT_ACOUSTIC_RAY_COUNT,
            aabb_count: 0,
            tri_count: 0,
            flags: ACOUSTIC_FLAG_DOUBLE_SIDED | ACOUSTIC_FLAG_AIR_ABSORPTION,
            t_min: 0.001,
            air_coeff_low: 0.0005,
            air_coeff_mid: 0.0020,
            air_coeff_high: 0.0080,
        }
    }
}

impl AcousticBatchUniforms {
    /// Byte size matching WGSL uniform reflection.
    pub const BYTE_SIZE: usize = 32;

    /// Serialize into little-endian bytes without `unsafe`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        out[0..4].copy_from_slice(&self.ray_count.to_le_bytes());
        out[4..8].copy_from_slice(&self.aabb_count.to_le_bytes());
        out[8..12].copy_from_slice(&self.tri_count.to_le_bytes());
        out[12..16].copy_from_slice(&self.flags.to_le_bytes());
        out[16..20].copy_from_slice(&self.t_min.to_le_bytes());
        out[20..24].copy_from_slice(&self.air_coeff_low.to_le_bytes());
        out[24..28].copy_from_slice(&self.air_coeff_mid.to_le_bytes());
        out[28..32].copy_from_slice(&self.air_coeff_high.to_le_bytes());
        out
    }
}

/// Ray segment input element for `gpu_acoustic_ray_batch.wesl` (32 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AcousticRayGpu {
    /// `[origin_x, origin_y, origin_z, ray_t_min]`.
    pub origin_tmin: [f32; 4],
    /// `[target_x, target_y, target_z, max_dist_override]`.
    pub target_tmax: [f32; 4],
}

impl AcousticRayGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 32;
}

/// Axis-aligned acoustic occluder element for `gpu_acoustic_ray_batch.wesl` (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AcousticAabbGpu {
    /// `[min_x, min_y, min_z, absorb_low]`.
    pub min_abs_low: [f32; 4],
    /// `[max_x, max_y, max_z, absorb_mid]`.
    pub max_abs_mid: [f32; 4],
    /// `[absorb_high, transmission_floor, thickness_m, active_flag]`.
    pub band_params: [f32; 4],
}

impl AcousticAabbGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 48;
}

/// Triangle acoustic occluder element for `gpu_acoustic_ray_batch.wesl` (64 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AcousticTriGpu {
    /// `[v0_x, v0_y, v0_z, absorb_low]`.
    pub v0_abs_low: [f32; 4],
    /// `[v1_x, v1_y, v1_z, absorb_mid]`.
    pub v1_abs_mid: [f32; 4],
    /// `[v2_x, v2_y, v2_z, absorb_high]`.
    pub v2_abs_high: [f32; 4],
    /// `[transmission_floor, thickness_m, double_sided, active_flag]`.
    pub tri_params: [f32; 4],
}

impl AcousticTriGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 64;
}

/// Ray output record for `gpu_acoustic_ray_batch.wesl` (32 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AcousticRayResultGpu {
    /// `[gain_low, gain_mid, gain_high, perceptual_avg]`.
    pub attenuation_avg: [f32; 4],
    /// Closest hit distance along the segment, or `max_dist` if unobstructed.
    pub hit_dist: f32,
    /// Number of intersecting occluders along the segment.
    pub hit_count: u32,
    /// Index of closest primitive, or [`INVALID_PRIM_INDEX`].
    pub closest_prim_index: u32,
    /// Primitive kind (`ACOUSTIC_PRIM_*`).
    pub closest_prim_kind: u32,
}

impl AcousticRayResultGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 32;
}

/// Uniform block for `gpu_wetness_rivulet_step.wesl` (80 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetnessStepUniforms {
    /// `[dt_s, rain_intensity, base_drying_rate, max_substep_dt]`.
    pub step_params: [f32; 4],
    /// `[rain_intake_shoulder, rain_intake_chest, ground_puddle_gain_rate, clavicle_overflow_threshold]`.
    pub intake_rates: [f32; 4],
    /// `[shoulder_to_clavicle_rate, chest_to_clavicle_rate, clavicle_to_cleavage_rate, cleavage_to_bodice_rate]`.
    pub flow_rates_a: [f32; 4],
    /// `[cleavage_to_skirt_rate, bodice_to_skirt_rate, skin_evap_rate, fabric_evap_rate]`.
    pub flow_rates_b: [f32; 4],
    /// Ground puddle drainage and evaporation rate (`1/s`).
    pub puddle_drain_rate: f32,
    /// Number of elements in the wetness state buffer.
    pub element_count: u32,
    /// Maximum substeps executed per dispatch (`1..=32`).
    pub max_substeps: u32,
    /// Reserved flags (must be `0` when unused).
    pub flags: u32,
}

impl Default for WetnessStepUniforms {
    fn default() -> Self {
        Self {
            step_params: [1.0 / 60.0, 0.8, 1.0, 0.05],
            intake_rates: [0.42, 0.36, 0.22, 0.08],
            flow_rates_a: [0.55, 0.48, 0.85, 0.72],
            flow_rates_b: [0.25, 0.14, 0.24, 0.045],
            puddle_drain_rate: 0.06,
            element_count: DEFAULT_WETNESS_ELEMENT_COUNT,
            max_substeps: 12,
            flags: 0,
        }
    }
}

impl WetnessStepUniforms {
    /// Byte size matching WGSL uniform reflection.
    pub const BYTE_SIZE: usize = 80;

    /// Serialize into little-endian bytes without `unsafe`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        write_f32_slice(&mut out[0..16], &self.step_params);
        write_f32_slice(&mut out[16..32], &self.intake_rates);
        write_f32_slice(&mut out[32..48], &self.flow_rates_a);
        write_f32_slice(&mut out[48..64], &self.flow_rates_b);
        out[64..68].copy_from_slice(&self.puddle_drain_rate.to_le_bytes());
        out[68..72].copy_from_slice(&self.element_count.to_le_bytes());
        out[72..76].copy_from_slice(&self.max_substeps.to_le_bytes());
        out[76..80].copy_from_slice(&self.flags.to_le_bytes());
        out
    }
}

/// Per-character/cloth wetness state element for `gpu_wetness_rivulet_step.wesl` (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetnessElementGpu {
    /// `[sky_occlusion, face_exposure_mask, face_wetness, shoulder_wetness]`.
    pub control_upper: [f32; 4],
    /// `[upper_chest_wetness, clavicle_pool, cleavage_channel_flux, bodice_wicking_level]`.
    pub torso_channel: [f32; 4],
    /// `[skirt_hem_wetness, ground_puddle_wetness, mean_body_wetness, rivulet_active]`.
    pub lower_meta: [f32; 4],
}

impl Default for WetnessElementGpu {
    fn default() -> Self {
        Self::dry(0.0, 0.25)
    }
}

impl WetnessElementGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 48;

    /// Construct a dry wetness element with shelter occlusion and face exposure mask.
    #[must_use]
    pub const fn dry(sky_occlusion: f32, face_exposure_mask: f32) -> Self {
        Self {
            control_upper: [sky_occlusion, face_exposure_mask, 0.0, 0.0],
            torso_channel: [0.0, 0.0, 0.0, 0.0],
            lower_meta: [0.0, 0.0, 0.0, 0.0],
        }
    }

    /// Returns `true` when every field is finite and inside `[0.0, 1.0]`.
    #[must_use]
    pub fn is_finite_and_bounded(&self) -> bool {
        self.control_upper
            .iter()
            .chain(self.torso_channel.iter())
            .chain(self.lower_meta.iter())
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }
}

/// Uniform block for `gpu_token_swarm_compact.wesl` (64 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TokenCompactUniforms {
    /// `[cam_x, cam_y, cam_z, max_draw_dist]`.
    pub camera_pos_max_dist: [f32; 4],
    /// `[fwd_x, fwd_y, fwd_z, min_cos_half_fov]`.
    pub camera_fwd_min_cos: [f32; 4],
    /// `[box_half_x, box_half_y, box_half_z, pad]`.
    pub box_half_extents: [f32; 4],
    /// Input token record count.
    pub token_count: u32,
    /// Per-instance vertex count written into `dispatch_args[0]`.
    pub vertex_count: u32,
    /// Minimum stack count when `TOKEN_FLAG_MIN_STACK` is set.
    pub min_stack_count: u32,
    /// Bitfield using `TOKEN_FLAG_*`.
    pub flags: u32,
}

impl Default for TokenCompactUniforms {
    fn default() -> Self {
        Self {
            camera_pos_max_dist: [0.0, 8.0, 12.0, 60.0],
            camera_fwd_min_cos: [0.0, -0.5, -0.866_025_4, 0.35],
            box_half_extents: [40.0, 20.0, 40.0, 0.0],
            token_count: DEFAULT_TOKEN_SWARM_COUNT,
            vertex_count: 6,
            min_stack_count: 1,
            flags: TOKEN_FLAG_CONE_CLIP | TOKEN_FLAG_BOX_CLIP | TOKEN_FLAG_MIN_STACK,
        }
    }
}

impl TokenCompactUniforms {
    /// Byte size matching WGSL uniform reflection.
    pub const BYTE_SIZE: usize = 64;

    /// Serialize into little-endian bytes without `unsafe`.
    #[must_use]
    pub fn to_le_bytes(self) -> [u8; Self::BYTE_SIZE] {
        let mut out = [0u8; Self::BYTE_SIZE];
        write_f32_slice(&mut out[0..16], &self.camera_pos_max_dist);
        write_f32_slice(&mut out[16..32], &self.camera_fwd_min_cos);
        write_f32_slice(&mut out[32..48], &self.box_half_extents);
        out[48..52].copy_from_slice(&self.token_count.to_le_bytes());
        out[52..56].copy_from_slice(&self.vertex_count.to_le_bytes());
        out[56..60].copy_from_slice(&self.min_stack_count.to_le_bytes());
        out[60..64].copy_from_slice(&self.flags.to_le_bytes());
        out
    }
}

/// Token swarm input record for `gpu_token_swarm_compact.wesl` (48 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TokenSwarmRecordGpu {
    /// `[pos_x, pos_y, pos_z, bound_radius]`.
    pub pos_radius: [f32; 4],
    /// `[power, toughness, scale, lod_bias]`.
    pub stats_tint: [f32; 4],
    /// Stable entity identifier emitted into compacted `visible_indices`.
    pub entity_id: u32,
    /// Owning swarm bucket identifier.
    pub bucket_id: u32,
    /// Multiplicity represented by this bucket record.
    pub stack_count: u32,
    /// Non-zero when the record is alive.
    pub alive_flag: u32,
}

impl TokenSwarmRecordGpu {
    /// Byte size matching WGSL storage element reflection.
    pub const BYTE_SIZE: usize = 48;
}

/// Compile-time size assertions matching WGSL layouts exactly.
const _: () = {
    assert!(core::mem::size_of::<RainSimUniforms>() == RainSimUniforms::BYTE_SIZE);
    assert!(core::mem::size_of::<RainParticleGpu>() == RainParticleGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<AcousticBatchUniforms>() == AcousticBatchUniforms::BYTE_SIZE);
    assert!(core::mem::size_of::<AcousticRayGpu>() == AcousticRayGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<AcousticAabbGpu>() == AcousticAabbGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<AcousticTriGpu>() == AcousticTriGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<AcousticRayResultGpu>() == AcousticRayResultGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<WetnessStepUniforms>() == WetnessStepUniforms::BYTE_SIZE);
    assert!(core::mem::size_of::<WetnessElementGpu>() == WetnessElementGpu::BYTE_SIZE);
    assert!(core::mem::size_of::<TokenCompactUniforms>() == TokenCompactUniforms::BYTE_SIZE);
    assert!(core::mem::size_of::<TokenSwarmRecordGpu>() == TokenSwarmRecordGpu::BYTE_SIZE);
};

fn write_f32_slice(dst: &mut [u8], values: &[f32; 4]) {
    for (idx, val) in values.iter().enumerate() {
        let start = idx * 4;
        dst[start..start + 4].copy_from_slice(&val.to_le_bytes());
    }
}
