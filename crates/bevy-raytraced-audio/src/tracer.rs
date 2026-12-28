//! Pure-Rust 3D acoustic raytracer: cone occlusion/permeation, edge/portal
//! diffraction, multi-bounce early reflections, Sabine/Eyring room probe,
//! skybox outdoor permeation, propagation physics, Doppler, and surface hit output.

use crate::bvh::BvhHit;
use crate::material::{AcousticBands, MaterialId, clamp_unit};
use crate::math::{
    Ray, SplitMix64, Vec3, build_orthonormal_basis, cosine_hemisphere_dir, fibonacci_sphere_dir,
    pi_f32, ring_offset_2d,
};
use crate::scene::AcousticScene;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Speed of sound in dry air at 20 C (m/s).
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;

/// Hard upper bound on early reflection bounce depth.
pub const MAX_REFLECTION_BOUNCES: usize = 4;

/// Hard upper bound on retained early reflection taps per emitter.
pub const MAX_EARLY_REFLECTION_TAPS: usize = 16;

/// Hard upper bound on rays in the occlusion cone.
pub const MAX_OCCLUSION_CONE_RAYS: usize = 128;

/// Hard upper bound on intersections retained per occlusion cone ray.
pub const MAX_OCCLUSION_HITS_PER_RAY: usize = 64;

/// Hard upper bound on sphere rays cast for early reflections.
pub const MAX_REFLECTION_RAYS: usize = 1_024;

/// Hard upper bound on sphere rays cast for listener room estimation.
pub const MAX_ROOM_PROBE_RAYS: usize = 1_024;

/// Hard upper bound on surface hits returned per frame.
pub const MAX_SURFACE_HITS: usize = 256;

/// Hard upper bound on acoustic trace and room-probe distances in meters.
pub const MAX_TRACE_DISTANCE_M: f32 = 100_000.0;

/// Minimum clamped reverberation time (seconds).
pub const MIN_RT60_S: f32 = 0.05;

/// Maximum clamped reverberation time (seconds).
pub const MAX_RT60_S: f32 = 12.0;

/// Minimum low-pass muffling cutoff frequency (Hz) under full occlusion.
pub const MIN_MUFFLE_CUTOFF_HZ: f32 = 180.0;

/// Maximum open-air low-pass cutoff frequency (Hz).
pub const MAX_MUFFLE_CUTOFF_HZ: f32 = 20_000.0;

/// Minimum clamped radial Doppler pitch ratio.
pub const MIN_DOPPLER_RATIO: f32 = 0.5;

/// Maximum clamped radial Doppler pitch ratio.
pub const MAX_DOPPLER_RATIO: f32 = 2.0;

/// Sabine/Eyring metric constant (`24 * ln(10) / 343 ~= 0.161`).
const SABINE_METRIC_CONSTANT: f32 = 0.161;

/// ISO 9613-1 inspired air absorption rates in dB/m for `(250 Hz, 1 kHz, 4 kHz)`.
const AIR_ALPHA_DB_PER_M: [f32; 3] = [0.001_2, 0.004_6, 0.029];

/// Small surface offset to avoid self-intersection on secondary rays.
const RAY_BIAS_M: f32 = 0.015;

/// Errors returned by acoustic tracing configuration validation.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum AcousticError {
    /// Invalid configuration parameter supplied by caller.
    #[error("invalid acoustic config: {0}")]
    InvalidConfig(&'static str),
}

/// Listener position, orientation basis, and velocity in world space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ListenerPose {
    /// World-space position in meters.
    pub position: Vec3,
    /// Forward look direction (normalized automatically when used).
    pub forward: Vec3,
    /// Up direction (normalized and orthogonalized automatically when used).
    pub up: Vec3,
    /// World-space velocity in meters per second.
    pub velocity: Vec3,
}

impl Default for ListenerPose {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            forward: Vec3::FORWARD,
            up: Vec3::UP,
            velocity: Vec3::ZERO,
        }
    }
}

impl ListenerPose {
    /// Creates a new listener pose.
    #[must_use]
    pub const fn new(position: Vec3, forward: Vec3, up: Vec3, velocity: Vec3) -> Self {
        Self {
            position,
            forward,
            up,
            velocity,
        }
    }

    /// Converts a world-space unit direction into listener-local coordinates
    /// (`x` = right, `y` = up, `z` = forward).
    #[must_use]
    pub fn local_direction(&self, world_dir: Vec3) -> Vec3 {
        let dir = world_dir.sanitize().normalize_or(Vec3::FORWARD);
        let fwd = self.forward.sanitize().normalize_or(Vec3::FORWARD);
        let raw_up = self.up.sanitize().normalize_or(Vec3::UP);
        let right = fwd.cross(raw_up).normalize_or(Vec3::RIGHT);
        let up = right.cross(fwd).normalize_or(Vec3::UP);
        Vec3::new(dir.dot(right), dir.dot(up), dir.dot(fwd)).normalize_or(Vec3::new(0.0, 0.0, 1.0))
    }
}

/// Sound emitter descriptor in world space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EmitterPose {
    /// Stable caller-supplied emitter identifier.
    pub id: u64,
    /// World-space emitter position in meters.
    pub position: Vec3,
    /// World-space emitter velocity in meters per second.
    pub velocity: Vec3,
    /// Linear base gain multiplier before acoustic attenuation.
    pub source_gain: f32,
    /// Flags outdoor ambient/weather sources (e.g., rain, thunder, wind).
    pub is_outdoor_weather: bool,
}

impl EmitterPose {
    /// Creates a stationary standard emitter with unit gain.
    #[must_use]
    pub const fn new(id: u64, position: Vec3) -> Self {
        Self {
            id,
            position,
            velocity: Vec3::ZERO,
            source_gain: 1.0,
            is_outdoor_weather: false,
        }
    }
}

/// Tuning parameters for [`AcousticRaytracer`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticConfig {
    /// Total rays in the occlusion cone (`1` primary + `N-1` ring rays).
    pub occlusion_cone_rays: usize,
    /// Radius of the occlusion cone disk around the emitter in meters.
    pub occlusion_cone_radius_m: f32,
    /// Maximum intersections evaluated per occlusion cone ray.
    pub max_occlusion_hits_per_ray: usize,
    /// Number of deterministic sphere rays cast for early reflections.
    pub reflection_rays: usize,
    /// Maximum reflection bounces (`<= 4`).
    pub max_bounces: usize,
    /// Maximum retained early-reflection taps (`<= 16`).
    pub max_early_taps: usize,
    /// Number of sphere rays cast for listener room estimation.
    pub room_probe_rays: usize,
    /// Maximum ray distance for room probes before counting as skybox miss.
    pub room_probe_max_dist_m: f32,
    /// Minimum normalized intensity to emit an [`AcousticSurfaceHit`].
    pub surface_hit_threshold: f32,
    /// Maximum surface hits returned per frame across all emitters.
    pub max_surface_hits: usize,
    /// Reference distance in meters for clamped `1/r` rolloff.
    pub reference_distance_m: f32,
    /// Maximum audible tracing distance in meters.
    pub max_distance_m: f32,
    /// Deterministic RNG seed for diffuse scattering jitter.
    pub rng_seed: u64,
}

impl Default for AcousticConfig {
    fn default() -> Self {
        Self {
            occlusion_cone_rays: 9,
            occlusion_cone_radius_m: 0.35,
            max_occlusion_hits_per_ray: 8,
            reflection_rays: 64,
            max_bounces: MAX_REFLECTION_BOUNCES,
            max_early_taps: MAX_EARLY_REFLECTION_TAPS,
            room_probe_rays: 96,
            room_probe_max_dist_m: 100.0,
            surface_hit_threshold: 0.04,
            max_surface_hits: 32,
            reference_distance_m: 1.0,
            max_distance_m: 250.0,
            rng_seed: 0x4143_4F55_5354_4943,
        }
    }
}

impl AcousticConfig {
    /// Validates config bounds and returns an error if degenerate.
    pub fn validate(&self) -> Result<(), AcousticError> {
        if self.occlusion_cone_rays == 0 || self.occlusion_cone_rays > MAX_OCCLUSION_CONE_RAYS {
            return Err(AcousticError::InvalidConfig(
                "occlusion_cone_rays must be in 1..=128",
            ));
        }
        if !self.occlusion_cone_radius_m.is_finite() || self.occlusion_cone_radius_m < 0.0 {
            return Err(AcousticError::InvalidConfig(
                "occlusion_cone_radius_m must be non-negative and finite",
            ));
        }
        if self.max_occlusion_hits_per_ray > MAX_OCCLUSION_HITS_PER_RAY {
            return Err(AcousticError::InvalidConfig(
                "max_occlusion_hits_per_ray must be <= 64",
            ));
        }
        if self.reflection_rays > MAX_REFLECTION_RAYS {
            return Err(AcousticError::InvalidConfig(
                "reflection_rays must be <= 1024",
            ));
        }
        if self.max_bounces > MAX_REFLECTION_BOUNCES {
            return Err(AcousticError::InvalidConfig("max_bounces must be <= 4"));
        }
        if self.max_early_taps > MAX_EARLY_REFLECTION_TAPS {
            return Err(AcousticError::InvalidConfig("max_early_taps must be <= 16"));
        }
        if self.room_probe_rays > MAX_ROOM_PROBE_RAYS {
            return Err(AcousticError::InvalidConfig(
                "room_probe_rays must be <= 1024",
            ));
        }
        if !self.surface_hit_threshold.is_finite() || self.surface_hit_threshold < 0.0 {
            return Err(AcousticError::InvalidConfig(
                "surface_hit_threshold must be non-negative and finite",
            ));
        }
        if self.max_surface_hits > MAX_SURFACE_HITS {
            return Err(AcousticError::InvalidConfig(
                "max_surface_hits must be <= 256",
            ));
        }
        if !self.reference_distance_m.is_finite() || self.reference_distance_m <= 0.0 {
            return Err(AcousticError::InvalidConfig(
                "reference_distance_m must be positive and finite",
            ));
        }
        if !self.max_distance_m.is_finite()
            || self.max_distance_m <= 0.0
            || self.max_distance_m > MAX_TRACE_DISTANCE_M
        {
            return Err(AcousticError::InvalidConfig(
                "max_distance_m must be finite and in (0.0, 100000.0]",
            ));
        }
        if !self.room_probe_max_dist_m.is_finite()
            || self.room_probe_max_dist_m <= 0.0
            || self.room_probe_max_dist_m > MAX_TRACE_DISTANCE_M
        {
            return Err(AcousticError::InvalidConfig(
                "room_probe_max_dist_m must be finite and in (0.0, 100000.0]",
            ));
        }
        Ok(())
    }
}

/// Single discrete early-reflection tap ready for delay-line or convolution DSP.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EarlyReflectionTap {
    /// Total propagation arrival delay in seconds (`path_length / 343.0`).
    pub delay_s: f32,
    /// Unit arrival direction in listener-local space (`x=right, y=up, z=forward`).
    pub arrival_dir_local: Vec3,
    /// Per-band linear tap gain clamped to `[0.0, 1.0]`.
    pub gain: AcousticBands,
    /// Reflection bounce order (`1..=4`).
    pub bounce_count: u8,
    /// Material ID of the final bounce surface before reaching the listener.
    pub material_id: MaterialId,
}

/// Directional wall-hit pulse descriptor for Deaf/Hard-of-Hearing visualization.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AcousticSurfaceHit {
    /// World-space surface contact point in meters.
    pub position: Vec3,
    /// Unit surface normal facing the incident sound pulse.
    pub normal: Vec3,
    /// Normalized perceptual intensity in `[0.0, 1.0]`.
    pub intensity: f32,
    /// Normalized RGB band hint `(low, mid, high)` in `[0.0, 1.0]`.
    pub band_color_hint: [f32; 3],
    /// Originating emitter ID.
    pub source_id: u64,
}

/// Estimated listener room acoustics derived from Fibonacci sphere probing.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RoomAcoustics {
    /// Estimated enclosed volume in cubic meters.
    pub room_volume_m3: f32,
    /// Estimated mean free path between boundary reflections in meters.
    pub mean_free_path_m: f32,
    /// 3-band Eyring/Sabine reverberation time in seconds (`[0.05, 12.0]`).
    pub rt60_s: AcousticBands,
    /// Average boundary absorption across sampled rays (misses count as `1.0`).
    pub avg_absorption: AcousticBands,
    /// Ratio of skybox-missing probe rays in `[0.0, 1.0]` (`1.0` = open sky).
    pub outdoor_factor: f32,
    /// Ratio of probe rays that struck geometry in `[0.0, 1.0]`.
    pub hit_fraction: f32,
}

/// Per-emitter acoustic analysis output for one simulation tick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EmitterAcousticResult {
    /// Emitter identifier.
    pub source_id: u64,
    /// Straight-line listener-to-emitter distance in meters.
    pub distance_m: f32,
    /// Direct propagation delay in seconds (`distance_m / 343.0`).
    pub propagation_delay_s: f32,
    /// Clamped inverse-distance attenuation factor in `[0.0, 1.0]`.
    pub distance_gain: f32,
    /// ISO-inspired 3-band atmospheric absorption factor in `[0.0, 1.0]`.
    pub air_absorption: AcousticBands,
    /// Direct cone-averaged 3-band material transmission in `[0.0, 1.0]`.
    pub direct_transmission: AcousticBands,
    /// Combined direct + diffracted + distance + air linear 3-band gain.
    pub direct_gain: AcousticBands,
    /// Normalized occlusion scalar (`0.0` = clear LOS, `1.0` = fully blocked).
    pub occlusion_factor: f32,
    /// Best probed edge/portal diffraction gain across 3 bands.
    pub diffraction_gain: AcousticBands,
    /// Derived low-pass muffling cutoff frequency in Hertz.
    pub muffle_cutoff_hz: f32,
    /// Clamped radial Doppler pitch ratio in `[0.5, 2.0]`.
    pub doppler_ratio: f32,
    /// Unit arrival direction in listener-local coordinates.
    pub arrival_dir_local: Vec3,
    /// Echoed outdoor weather source flag.
    pub is_outdoor_weather: bool,
    /// Early-reflection taps sorted by ascending `delay_s` and capped at `<= 16`.
    pub early_reflections: Vec<EarlyReflectionTap>,
    /// Strong wall-hit pulses contributed by this emitter.
    pub surface_hits: Vec<AcousticSurfaceHit>,
}

/// Complete frame output from [`AcousticRaytracer::trace_frame`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcousticFrameResult {
    /// Listener-centered room and outdoor permeation metrics.
    pub room: RoomAcoustics,
    /// Per-emitter tracing results in input order.
    pub emitters: Vec<EmitterAcousticResult>,
    /// Aggregated strongest surface hits across all emitters for HUD/VFX rendering.
    pub surface_hits: Vec<AcousticSurfaceHit>,
}

/// Computes acoustic propagation delay in seconds (`distance_m / 343.0`), guarded
/// against negative or non-finite inputs.
#[must_use]
pub fn compute_propagation_delay_s(distance_m: f32) -> f32 {
    let d = if distance_m.is_finite() {
        distance_m.clamp(0.0, 100_000.0)
    } else {
        0.0
    };
    let delay = d / SPEED_OF_SOUND_MPS;
    if delay.is_finite() && delay >= 0.0 {
        delay
    } else {
        0.0
    }
}

/// Computes clamped `1/r` distance gain normalized to `reference_distance_m`.
#[must_use]
pub fn compute_distance_gain(distance_m: f32, reference_distance_m: f32) -> f32 {
    let d = if distance_m.is_finite() {
        distance_m.clamp(0.0, 100_000.0)
    } else {
        100_000.0
    };
    let ref_d = if reference_distance_m.is_finite() {
        reference_distance_m.clamp(0.05, 1_000.0)
    } else {
        1.0
    };
    if d <= ref_d {
        return 1.0;
    }
    let gain = ref_d / d;
    clamp_unit(gain)
}

/// Computes ISO 9613-1 inspired 3-band atmospheric transmission over `distance_m`.
#[must_use]
pub fn compute_air_absorption(distance_m: f32) -> AcousticBands {
    let d = if distance_m.is_finite() {
        distance_m.clamp(0.0, 100_000.0)
    } else {
        0.0
    };
    let band_att = |alpha_db_m: f32| {
        let db = alpha_db_m * d;
        clamp_unit(10.0_f32.powf(-db / 20.0))
    };
    AcousticBands::new(
        band_att(AIR_ALPHA_DB_PER_M[0]),
        band_att(AIR_ALPHA_DB_PER_M[1]),
        band_att(AIR_ALPHA_DB_PER_M[2]),
    )
}

/// Computes clamped radial Doppler pitch ratio (`> 1.0` approaching, `< 1.0` receding).
#[must_use]
pub fn compute_doppler_ratio(
    emitter_pos: Vec3,
    emitter_vel: Vec3,
    listener_pos: Vec3,
    listener_vel: Vec3,
) -> f32 {
    let delta = emitter_pos.sanitize() - listener_pos.sanitize();
    let Some(dir_to_emitter) = delta.try_normalize() else {
        return 1.0;
    };
    // Positive when moving toward each other.
    let v_listener_toward = listener_vel.sanitize().dot(dir_to_emitter);
    let v_emitter_toward = -emitter_vel.sanitize().dot(dir_to_emitter);
    let max_speed = SPEED_OF_SOUND_MPS * 0.49;
    let vl = v_listener_toward.clamp(-max_speed, max_speed);
    let ve = v_emitter_toward.clamp(-max_speed, max_speed);
    let denom = (SPEED_OF_SOUND_MPS - ve).max(1.0);
    let raw = (SPEED_OF_SOUND_MPS + vl) / denom;
    if raw.is_finite() {
        raw.clamp(MIN_DOPPLER_RATIO, MAX_DOPPLER_RATIO)
    } else {
        1.0
    }
}

/// Maps normalized wall transmission loss in `[0.0, 1.0]` (`0` = open, `1` = blocked)
/// monotonically to a low-pass muffling cutoff frequency in `[180.0, 20000.0]` Hz.
#[must_use]
pub fn compute_muffle_cutoff_from_loss(transmission_loss: f32) -> f32 {
    let loss = clamp_unit(transmission_loss);
    let ratio = MAX_MUFFLE_CUTOFF_HZ / MIN_MUFFLE_CUTOFF_HZ;
    let cutoff = MIN_MUFFLE_CUTOFF_HZ * ratio.powf(1.0 - loss);
    if cutoff.is_finite() {
        cutoff.clamp(MIN_MUFFLE_CUTOFF_HZ, MAX_MUFFLE_CUTOFF_HZ)
    } else {
        MIN_MUFFLE_CUTOFF_HZ
    }
}

/// Computes muffling cutoff frequency from a 3-band effective transmission triplet.
#[must_use]
pub fn compute_muffle_cutoff_hz(transmission: AcousticBands) -> f32 {
    let loss = 1.0 - transmission.clamped().perceptual_average();
    compute_muffle_cutoff_from_loss(loss)
}

/// Computes Eyring/Sabine RT60 for a single frequency band, guaranteed strictly
/// positive, finite, and bounded within `[0.05, 12.0]` seconds.
#[must_use]
pub fn compute_eyring_rt60_band(volume_m3: f32, surface_area_m2: f32, avg_absorption: f32) -> f32 {
    let v = if volume_m3.is_finite() {
        volume_m3.clamp(0.0, 1.0e7)
    } else {
        0.0
    };
    let s = if surface_area_m2.is_finite() {
        surface_area_m2.clamp(0.0, 1.0e6)
    } else {
        0.0
    };
    let a = clamp_unit(avg_absorption);
    if v <= 1.0e-3 || s <= 1.0e-3 {
        return MIN_RT60_S;
    }
    if a >= 0.999 {
        return MIN_RT60_S;
    }
    let denom = if a < 1.0e-4 {
        // Sabine limit as alpha approaches zero.
        (s * a).max(1.0e-5)
    } else {
        let ln_term = -(1.0 - a).max(1.0e-4).ln();
        (s * ln_term).max(1.0e-5)
    };
    let raw = (SABINE_METRIC_CONSTANT * v) / denom;
    if raw.is_finite() {
        raw.clamp(MIN_RT60_S, MAX_RT60_S)
    } else {
        MAX_RT60_S
    }
}

/// Computes skybox outdoor ratio in `[0.0, 1.0]` from miss count and total probe rays.
#[must_use]
pub fn compute_outdoor_factor(miss_count: usize, total_rays: usize) -> f32 {
    if total_rays == 0 {
        return 1.0;
    }
    let capped_misses = miss_count.min(total_rays);
    clamp_unit(capped_misses as f32 / total_rays as f32)
}

/// Real-time pure-Rust 3D acoustic raytracer.
#[derive(Debug, Clone, Default)]
pub struct AcousticRaytracer {
    config: AcousticConfig,
}

impl AcousticRaytracer {
    /// Creates a raytracer with the given validated configuration.
    pub fn new(config: AcousticConfig) -> Result<Self, AcousticError> {
        config.validate()?;
        Ok(Self { config })
    }

    /// Creates a raytracer using default parameters.
    #[must_use]
    pub fn with_defaults() -> Self {
        Self {
            config: AcousticConfig::default(),
        }
    }

    /// Returns the active configuration.
    #[must_use]
    pub const fn config(&self) -> &AcousticConfig {
        &self.config
    }

    /// Traces room acoustics plus all supplied emitters for one frame.
    #[must_use]
    pub fn trace_frame(
        &self,
        scene: &AcousticScene,
        listener: ListenerPose,
        emitters: &[EmitterPose],
    ) -> AcousticFrameResult {
        let room = self.probe_room(scene, listener.position);
        let mut results = Vec::with_capacity(emitters.len());
        let mut all_surface_hits = Vec::new();
        for &emitter in emitters {
            let res = self.trace_emitter(scene, listener, emitter);
            all_surface_hits.extend_from_slice(&res.surface_hits);
            results.push(res);
        }
        all_surface_hits.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
        all_surface_hits.truncate(self.config.max_surface_hits.min(MAX_SURFACE_HITS));
        AcousticFrameResult {
            room,
            emitters: results,
            surface_hits: all_surface_hits,
        }
    }

    /// Estimates enclosed room volume, mean free path, 3-band Eyring RT60, average
    /// absorption, and skybox `outdoor_factor` around `listener_pos`.
    #[must_use]
    pub fn probe_room(&self, scene: &AcousticScene, listener_pos: Vec3) -> RoomAcoustics {
        let total = self.config.room_probe_rays.min(MAX_ROOM_PROBE_RAYS);
        if total == 0 {
            return RoomAcoustics {
                room_volume_m3: 0.0,
                mean_free_path_m: 0.0,
                rt60_s: AcousticBands::uniform(MIN_RT60_S),
                avg_absorption: AcousticBands::ONE,
                outdoor_factor: 1.0,
                hit_fraction: 0.0,
            };
        }

        let origin = listener_pos.sanitize();
        let max_dist = if self.config.room_probe_max_dist_m.is_finite() {
            self.config
                .room_probe_max_dist_m
                .clamp(0.05, MAX_TRACE_DISTANCE_M)
        } else {
            100.0
        };
        let mut miss_count = 0usize;
        let mut hit_count = 0usize;
        let mut sum_r3 = 0.0_f32;
        let mut sum_r2_cos = 0.0_f32;
        let mut abs_low = 0.0_f32;
        let mut abs_mid = 0.0_f32;
        let mut abs_high = 0.0_f32;

        for i in 0..total {
            let dir = fibonacci_sphere_dir(i, total);
            let ray = Ray::new(origin, dir);
            if let Some(hit) = scene.bvh.closest_hit(ray, RAY_BIAS_M, max_dist) {
                hit_count += 1;
                let r = hit.t.min(max_dist);
                let cos_n = hit.normal.dot(dir).abs().max(0.18);
                sum_r3 += r * r * r;
                sum_r2_cos += (r * r) / cos_n;
                let mat = scene.materials.get(hit.material_id);
                abs_low += mat.absorption.low;
                abs_mid += mat.absorption.mid;
                abs_high += mat.absorption.high;
            } else {
                miss_count += 1;
                // Escaping skybox rays represent 100% open-air absorption.
                abs_low += 1.0;
                abs_mid += 1.0;
                abs_high += 1.0;
            }
        }

        let n_f = total as f32;
        let outdoor_factor = compute_outdoor_factor(miss_count, total);
        let hit_fraction = compute_outdoor_factor(hit_count, total);
        let avg_absorption = AcousticBands::new(abs_low / n_f, abs_mid / n_f, abs_high / n_f);

        if hit_count == 0 {
            return RoomAcoustics {
                room_volume_m3: 0.0,
                mean_free_path_m: 0.0,
                rt60_s: AcousticBands::uniform(MIN_RT60_S),
                avg_absorption,
                outdoor_factor,
                hit_fraction,
            };
        }

        let solid_angle_sum = (4.0 * pi_f32()) / n_f;
        let volume_m3 = (solid_angle_sum / 3.0) * sum_r3;
        let surface_area_m2 = (solid_angle_sum * sum_r2_cos).max(0.1);
        let mean_free_path_m = (4.0 * volume_m3 / surface_area_m2).max(0.0);

        // When open to the sky, damp effective reverberant volume smoothly toward open air.
        let enclosure = (1.0 - outdoor_factor).clamp(0.0, 1.0);
        let rt60_raw = AcousticBands {
            low: compute_eyring_rt60_band(volume_m3, surface_area_m2, avg_absorption.low),
            mid: compute_eyring_rt60_band(volume_m3, surface_area_m2, avg_absorption.mid),
            high: compute_eyring_rt60_band(volume_m3, surface_area_m2, avg_absorption.high),
        };
        let rt60_s = AcousticBands {
            low: (MIN_RT60_S + (rt60_raw.low - MIN_RT60_S) * enclosure)
                .clamp(MIN_RT60_S, MAX_RT60_S),
            mid: (MIN_RT60_S + (rt60_raw.mid - MIN_RT60_S) * enclosure)
                .clamp(MIN_RT60_S, MAX_RT60_S),
            high: (MIN_RT60_S + (rt60_raw.high - MIN_RT60_S) * enclosure)
                .clamp(MIN_RT60_S, MAX_RT60_S),
        };

        RoomAcoustics {
            room_volume_m3: if volume_m3.is_finite() {
                volume_m3
            } else {
                0.0
            },
            mean_free_path_m: if mean_free_path_m.is_finite() {
                mean_free_path_m
            } else {
                0.0
            },
            rt60_s,
            avg_absorption,
            outdoor_factor,
            hit_fraction,
        }
    }

    /// Traces occlusion, diffraction, early reflections, propagation delay, Doppler,
    /// and Deaf/HoH surface pulses for a single emitter.
    #[must_use]
    pub fn trace_emitter(
        &self,
        scene: &AcousticScene,
        listener: ListenerPose,
        emitter: EmitterPose,
    ) -> EmitterAcousticResult {
        let l_pos = listener.position.sanitize();
        let e_pos = emitter.position.sanitize();
        let max_dist = if self.config.max_distance_m.is_finite() {
            self.config.max_distance_m.clamp(0.0, MAX_TRACE_DISTANCE_M)
        } else {
            250.0
        };
        let to_emitter = e_pos - l_pos;
        let raw_distance_m = to_emitter.length();
        let distance_finite = raw_distance_m.is_finite();
        let distance_m = if distance_finite {
            raw_distance_m
        } else {
            max_dist
        };
        let dir_to_emitter = to_emitter.normalize_or(Vec3::FORWARD);
        let source_gain = if emitter.source_gain.is_finite() {
            emitter.source_gain.clamp(0.0, 4.0)
        } else {
            1.0
        };

        let propagation_delay_s = compute_propagation_delay_s(distance_m);
        let distance_gain = compute_distance_gain(distance_m, self.config.reference_distance_m);
        let air_absorption = compute_air_absorption(distance_m);
        let doppler_ratio =
            compute_doppler_ratio(e_pos, emitter.velocity, l_pos, listener.velocity);
        let arrival_dir_local = listener.local_direction(dir_to_emitter);

        if !distance_finite || distance_m > max_dist {
            return EmitterAcousticResult {
                source_id: emitter.id,
                distance_m,
                propagation_delay_s,
                distance_gain: 0.0,
                air_absorption,
                direct_transmission: AcousticBands::ZERO,
                direct_gain: AcousticBands::ZERO,
                occlusion_factor: 1.0,
                diffraction_gain: AcousticBands::ZERO,
                muffle_cutoff_hz: MIN_MUFFLE_CUTOFF_HZ,
                doppler_ratio,
                arrival_dir_local,
                is_outdoor_weather: emitter.is_outdoor_weather,
                early_reflections: Vec::new(),
                surface_hits: Vec::new(),
            };
        }

        let (direct_transmission, primary_hit) =
            self.trace_cone_occlusion(scene, l_pos, e_pos, distance_m, dir_to_emitter);
        let occlusion_factor = clamp_unit(1.0 - direct_transmission.perceptual_average());

        let diffraction_gain =
            if direct_transmission.average() < 0.95 && distance_m > RAY_BIAS_M * 4.0 {
                self.probe_diffraction(scene, l_pos, e_pos, distance_m, dir_to_emitter)
            } else {
                AcousticBands::ZERO
            };

        let effective_path = direct_transmission.max(diffraction_gain);
        let muffle_cutoff_hz = compute_muffle_cutoff_hz(effective_path);
        let direct_gain = (effective_path * air_absorption).scale(distance_gain * source_gain);

        let (early_reflections, mut surface_hits) =
            self.trace_early_reflections(scene, listener, emitter, source_gain);

        // Emit a pulse on the primary occluding surface so Deaf/HoH visualizers
        // highlight the wall muffling a blocked source even with sparse reflections.
        if let Some(hit) = primary_hit {
            let intensity = clamp_unit(
                source_gain * compute_distance_gain(hit.t, self.config.reference_distance_m),
            );
            if intensity >= self.config.surface_hit_threshold {
                let hint_bands = AcousticBands::ONE * compute_air_absorption(hit.t);
                surface_hits.push(AcousticSurfaceHit {
                    position: hit.point,
                    normal: hit.normal,
                    intensity,
                    band_color_hint: hint_bands.as_color_hint(),
                    source_id: emitter.id,
                });
            }
        }

        surface_hits.sort_by(|a, b| b.intensity.total_cmp(&a.intensity));
        surface_hits.truncate(self.config.max_surface_hits.min(MAX_SURFACE_HITS));

        EmitterAcousticResult {
            source_id: emitter.id,
            distance_m,
            propagation_delay_s,
            distance_gain,
            air_absorption,
            direct_transmission,
            direct_gain,
            occlusion_factor,
            diffraction_gain,
            muffle_cutoff_hz,
            doppler_ratio,
            arrival_dir_local,
            is_outdoor_weather: emitter.is_outdoor_weather,
            early_reflections,
            surface_hits,
        }
    }

    /// Evaluates 3-band transmission along a single segment, pairing entry/exit faces
    /// of closed slab walls so each physical wall attenuates once with its actual span.
    fn segment_transmission(
        &self,
        scene: &AcousticScene,
        origin: Vec3,
        target: Vec3,
    ) -> (AcousticBands, Option<BvhHit>) {
        let delta = target - origin;
        let dist = delta.length();
        if dist <= RAY_BIAS_M * 2.0 {
            return (AcousticBands::ONE, None);
        }
        let dir = delta.normalize_or(Vec3::FORWARD);
        let ray = Ray::new(origin, dir);
        let hits = scene.bvh.all_hits_sorted(
            ray,
            RAY_BIAS_M,
            (dist - RAY_BIAS_M).max(RAY_BIAS_M),
            self.config
                .max_occlusion_hits_per_ray
                .min(MAX_OCCLUSION_HITS_PER_RAY),
        );
        if hits.is_empty() {
            return (AcousticBands::ONE, None);
        }

        let first_hit = hits.first().copied();
        let mut transmission = AcousticBands::ONE;
        let mut idx = 0usize;
        while idx < hits.len() {
            let h = hits[idx];
            let mat = scene.materials.get(h.material_id);
            let max_slab_span = mat.thickness_m * 1.5 + 0.15;
            if idx + 1 < hits.len() {
                let next = hits[idx + 1];
                let span = (next.t - h.t).max(0.0);
                if next.group_id == h.group_id
                    && next.material_id == h.material_id
                    && span > 1.0e-3
                    && span <= max_slab_span
                {
                    transmission = transmission * mat.effective_transmission(Some(span));
                    idx += 2;
                    continue;
                }
            }
            transmission = transmission * mat.effective_transmission(None);
            idx += 1;
        }
        (transmission, first_hit)
    }

    fn trace_cone_occlusion(
        &self,
        scene: &AcousticScene,
        listener_pos: Vec3,
        emitter_pos: Vec3,
        distance_m: f32,
        dir_to_emitter: Vec3,
    ) -> (AcousticBands, Option<BvhHit>) {
        if distance_m <= RAY_BIAS_M * 2.0 {
            return (AcousticBands::ONE, None);
        }
        let cone_count = self
            .config
            .occlusion_cone_rays
            .clamp(1, MAX_OCCLUSION_CONE_RAYS);
        let radius = if self.config.occlusion_cone_radius_m.is_finite() {
            self.config.occlusion_cone_radius_m.max(0.0)
        } else {
            0.0
        };
        let (tangent, bitangent, _) = build_orthonormal_basis(dir_to_emitter);

        let (primary_t, primary_hit) = self.segment_transmission(scene, listener_pos, emitter_pos);
        // Primary LOS ray carries double weight relative to offset cone rays.
        let mut acc_l = primary_t.low * 2.0;
        let mut acc_m = primary_t.mid * 2.0;
        let mut acc_h = primary_t.high * 2.0;
        let mut weight_sum = 2.0_f32;

        let ring_count = cone_count.saturating_sub(1);
        for i in 0..ring_count {
            let (ox, oy) = ring_offset_2d(i, ring_count);
            let offset = (tangent * ox + bitangent * oy) * radius;
            let sample_target = emitter_pos + offset;
            let (t, _) = self.segment_transmission(scene, listener_pos, sample_target);
            acc_l += t.low;
            acc_m += t.mid;
            acc_h += t.high;
            weight_sum += 1.0;
        }

        let avg = AcousticBands::new(acc_l / weight_sum, acc_m / weight_sum, acc_h / weight_sum);
        (avg, primary_hit)
    }

    /// Probes lateral, vertical, and diagonal waypoint detours around obstacles to
    /// approximate doorway/corner edge diffraction when direct LOS is blocked.
    fn probe_diffraction(
        &self,
        scene: &AcousticScene,
        listener_pos: Vec3,
        emitter_pos: Vec3,
        direct_dist: f32,
        dir_to_emitter: Vec3,
    ) -> AcousticBands {
        let (right, up, _) = build_orthonormal_basis(dir_to_emitter);
        let probe_dirs = [
            right,
            -right,
            up,
            -up,
            (right + up).normalize_or(right),
            (-right + up).normalize_or(-right),
            (right - up).normalize_or(right),
            (-right - up).normalize_or(-right),
        ];
        let fractions = [0.25_f32, 0.5_f32, 0.75_f32];
        let offsets = [0.6_f32, 1.2_f32, 2.0_f32, 3.0_f32, 4.5_f32];

        let mut best = AcousticBands::ZERO;
        for &frac in &fractions {
            let base = listener_pos.lerp(emitter_pos, frac);
            for &offset_m in &offsets {
                for &pdir in &probe_dirs {
                    let wp = base + pdir * offset_m;
                    let (t1, _) = self.segment_transmission(scene, listener_pos, wp);
                    if t1.average() <= 0.05 {
                        continue;
                    }
                    let (t2, _) = self.segment_transmission(scene, wp, emitter_pos);
                    let path_t = t1 * t2;
                    if path_t.average() <= 0.05 {
                        continue;
                    }
                    let path_len = listener_pos.distance(wp) + wp.distance(emitter_pos);
                    let detour = (path_len - direct_dist).max(0.0);
                    // Frequency-dependent bend loss: low frequencies diffract further.
                    let bend = AcousticBands::new(
                        (-0.22 * detour).exp(),
                        (-0.48 * detour).exp(),
                        (-0.95 * detour).exp(),
                    );
                    let cand = path_t * bend;
                    if cand.perceptual_average() > best.perceptual_average() {
                        best = cand;
                    }
                }
            }
        }
        best
    }

    /// Traces deterministic multi-bounce early reflections from the listener and links
    /// each bounce vertex to the emitter via a visibility shadow ray.
    fn trace_early_reflections(
        &self,
        scene: &AcousticScene,
        listener: ListenerPose,
        emitter: EmitterPose,
        source_gain: f32,
    ) -> (Vec<EarlyReflectionTap>, Vec<AcousticSurfaceHit>) {
        let ray_count = self.config.reflection_rays.min(MAX_REFLECTION_RAYS);
        let max_bounces = self.config.max_bounces.min(MAX_REFLECTION_BOUNCES);
        let max_taps = self.config.max_early_taps.min(MAX_EARLY_REFLECTION_TAPS);
        if ray_count == 0 || max_bounces == 0 || max_taps == 0 {
            return (Vec::new(), Vec::new());
        }

        let l_pos = listener.position.sanitize();
        let e_pos = emitter.position.sanitize();
        let max_dist = if self.config.max_distance_m.is_finite() {
            self.config.max_distance_m.clamp(0.0, MAX_TRACE_DISTANCE_M)
        } else {
            250.0
        };

        let mut taps = Vec::new();
        let mut hits_out = Vec::new();

        for ray_idx in 0..ray_count {
            let first_dir = fibonacci_sphere_dir(ray_idx, ray_count);
            let arrival_dir_local = listener.local_direction(first_dir);
            let mut ray = Ray::new(l_pos, first_dir);
            let mut throughput = AcousticBands::ONE;
            let mut path_dist = 0.0_f32;

            let seed = self
                .config
                .rng_seed
                .wrapping_add(emitter.id.wrapping_mul(0x9E37_79B9_7F4A_7C15))
                .wrapping_add((ray_idx as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
            let mut rng = SplitMix64::new(seed);

            for bounce in 1..=max_bounces {
                let Some(hit) = scene.bvh.closest_hit(ray, RAY_BIAS_M, max_dist) else {
                    break;
                };
                path_dist += hit.t;
                let mat = scene.materials.get(hit.material_id);
                let refl = mat.reflection();
                throughput = throughput * refl;
                if throughput.average() < 0.01 {
                    break;
                }

                let shadow_origin = hit.point + hit.normal * RAY_BIAS_M;
                let dist_to_emitter = shadow_origin.distance(e_pos);
                let (vis, _) = self.segment_transmission(scene, shadow_origin, e_pos);
                if vis.average() > 0.02 {
                    let total_dist = path_dist + dist_to_emitter;
                    let dist_gain =
                        compute_distance_gain(total_dist, self.config.reference_distance_m);
                    let air_abs = compute_air_absorption(total_dist);
                    let gain = (throughput * vis * air_abs).scale(dist_gain * source_gain);
                    if gain.average() > 0.005 {
                        taps.push(EarlyReflectionTap {
                            delay_s: compute_propagation_delay_s(total_dist),
                            arrival_dir_local,
                            gain,
                            bounce_count: bounce as u8,
                            material_id: hit.material_id,
                        });
                        let intensity = clamp_unit(gain.perceptual_average() * 2.5);
                        if intensity >= self.config.surface_hit_threshold {
                            hits_out.push(AcousticSurfaceHit {
                                position: hit.point,
                                normal: hit.normal,
                                intensity,
                                band_color_hint: gain.as_color_hint(),
                                source_id: emitter.id,
                            });
                        }
                    }
                }

                // Specular bounce blended with deterministic cosine-hemisphere scatter.
                let spec_dir = ray.dir.reflect(hit.normal).normalize_or(hit.normal);
                let diff_dir = cosine_hemisphere_dir(hit.normal, rng.next_f32(), rng.next_f32());
                let scatter = mat.scattering.average();
                let next_dir = spec_dir.lerp(diff_dir, scatter).normalize_or(spec_dir);
                ray = Ray::new(hit.point + hit.normal * RAY_BIAS_M, next_dir);
            }
        }

        // Retain the strongest early reflections, then sort chronologically by delay.
        taps.sort_by(|a, b| {
            b.gain
                .perceptual_average()
                .total_cmp(&a.gain.perceptual_average())
        });
        taps.truncate(max_taps);
        taps.sort_by(|a, b| a.delay_s.total_cmp(&b.delay_s));

        (taps, hits_out)
    }
}
