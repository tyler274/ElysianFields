//! Deterministic procedural branching 3D lightning, reduced-motion flash envelope,
//! and speed-of-sound (`343.0 m/s`) delayed thunder messages.

#[cfg(feature = "bevy-plugin")]
use bevy::ecs::message::Message;
#[cfg(feature = "bevy-plugin")]
use bevy::ecs::resource::Resource;
use serde::{Deserialize, Serialize};

use crate::state::clamp_finite;

/// Standard dry-air speed of sound at 20 C in meters per second.
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;

/// Minimum cooldown between strikes in [`LightningMotionMode::ReducedMotion`] mode.
pub const REDUCED_MOTION_MIN_COOLDOWN_S: f32 = 0.6;

/// Safe default minimum cooldown in [`LightningMotionMode::Normal`] mode (`<= 3.0 Hz`).
pub const NORMAL_SAFE_MIN_COOLDOWN_S: f32 = 0.34;

/// Opt-in minimum cooldown for cinematic high-rate bursts when explicitly enabled.
pub const CINEMATIC_BURST_MIN_COOLDOWN_S: f32 = 0.15;

/// Maximum allowed normalized luminance jump per sample in [`LightningMotionMode::ReducedMotion`].
pub const REDUCED_MOTION_MAX_FLASH_DELTA: f32 = 0.25;

/// Maximum allowed normalized flash ceiling in [`LightningMotionMode::ReducedMotion`].
pub const REDUCED_MOTION_MAX_FLASH_LEVEL: f32 = 0.35;

/// Hard upper bound on segments stored in a [`LightningBoltGeometry`].
pub const MAX_BOLT_SEGMENTS: usize = 256;

/// Hard upper bound on secondary forks emitted from the main trunk.
pub const MAX_BOLT_FORKS: usize = 16;

/// Accessibility mode controlling lightning flash intensity, restrike suppression, and cooldown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LightningMotionMode {
    /// Full stepped-leader, return-stroke, and restrike flash envelope.
    #[default]
    Normal,
    /// Photosensitivity-safe envelope with luminance delta cap and `>= 0.6 s` cooldown.
    ReducedMotion,
}

/// Phase within a lightning discharge flash envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LightningPhase {
    /// No active flash.
    #[default]
    Idle,
    /// Faint ionizing channel descent.
    SteppedLeader,
    /// Primary high-energy return stroke.
    ReturnStroke,
    /// Secondary restrike pulse along the ionized channel.
    Restrike,
    /// Post-stroke exponential decay tail.
    Decay,
}

/// One 3D polyline segment of a procedural lightning bolt.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LightningSegment {
    /// World-space segment start point in meters.
    pub start: [f32; 3],
    /// World-space segment end point in meters.
    pub end: [f32; 3],
    /// Branch depth (`0` = main trunk, `>= 1` = child fork).
    pub generation: u8,
    /// Normalized visual stroke thickness multiplier.
    pub thickness: f32,
}

/// Parameters controlling midpoint-displacement branching bolt generation.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoltConfig {
    /// Number of midpoint subdivisions on the main trunk (`1..=6`).
    pub subdivisions: u8,
    /// Maximum number of child forks spawned from trunk vertices (`0..=MAX_BOLT_FORKS`).
    pub max_forks: usize,
    /// Peak lateral displacement at subdivision level 0 in meters.
    pub lateral_jitter_m: f32,
    /// Length ratio of a child fork relative to remaining trunk height.
    pub fork_length_ratio: f32,
    /// Base visual thickness of the main trunk.
    pub trunk_thickness: f32,
}

impl Default for BoltConfig {
    fn default() -> Self {
        Self {
            subdivisions: 4,
            max_forks: 6,
            lateral_jitter_m: 14.0,
            fork_length_ratio: 0.38,
            trunk_thickness: 1.0,
        }
    }
}

/// Reusable pre-allocated geometry buffer for a branching 3D lightning bolt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LightningBoltGeometry {
    /// Deterministic PRNG seed used to build this bolt.
    pub seed: u64,
    /// Upper cloud attachment point in world meters.
    pub origin: [f32; 3],
    /// Ground strike point in world meters.
    pub target: [f32; 3],
    /// Ordered main-trunk and fork segments (bounded to [`MAX_BOLT_SEGMENTS`]).
    pub segments: Vec<LightningSegment>,
}

impl Default for LightningBoltGeometry {
    fn default() -> Self {
        Self::new_preallocated()
    }
}

impl LightningBoltGeometry {
    /// Allocates an empty geometry buffer sized for [`MAX_BOLT_SEGMENTS`] with zero future churn.
    #[must_use]
    pub fn new_preallocated() -> Self {
        Self {
            seed: 0,
            origin: [0.0, 0.0, 0.0],
            target: [0.0, 0.0, 0.0],
            segments: Vec::with_capacity(MAX_BOLT_SEGMENTS),
        }
    }

    /// Generates a new deterministic branching bolt directly into a freshly allocated buffer.
    #[must_use]
    pub fn generate(seed: u64, origin: [f32; 3], target: [f32; 3], config: &BoltConfig) -> Self {
        let mut geom = Self::new_preallocated();
        geom.generate_into(seed, origin, target, config);
        geom
    }

    /// Rebuilds the bolt in place inside `self.segments` without heap reallocation.
    pub fn generate_into(
        &mut self,
        seed: u64,
        origin: [f32; 3],
        target: [f32; 3],
        config: &BoltConfig,
    ) {
        self.seed = seed;
        self.origin = sanitize_vec3(origin);
        self.target = sanitize_vec3(target);
        self.segments.clear();

        let mut rng = SplitMix64(seed);
        let subdivisions = config.subdivisions.clamp(1, 6);
        let jitter = clamp_finite(config.lateral_jitter_m, 0.0, 250.0);
        let fork_ratio = clamp_finite(config.fork_length_ratio, 0.1, 0.8);
        let trunk_thickness = clamp_finite(config.trunk_thickness, 0.05, 10.0);
        let max_forks = config.max_forks.min(MAX_BOLT_FORKS);

        // Iterative midpoint displacement over a fixed stack buffer (max 65 points for 2^6 segments).
        let mut trunk_pts = [[0.0_f32; 3]; 65];
        trunk_pts[0] = self.origin;
        trunk_pts[1] = self.target;
        let mut pt_count: usize = 2;

        let mut span_jitter = jitter;
        for _level in 0..subdivisions {
            if pt_count * 2 - 1 > trunk_pts.len() {
                break;
            }
            let next_count = pt_count * 2 - 1;
            let mut i = pt_count - 1;
            while i > 0 {
                let a = trunk_pts[i - 1];
                let b = trunk_pts[i];
                let mid = [
                    0.5 * (a[0] + b[0]) + rng.signed_unit() * span_jitter,
                    0.5 * (a[1] + b[1]) + rng.signed_unit() * (span_jitter * 0.15),
                    0.5 * (a[2] + b[2]) + rng.signed_unit() * span_jitter,
                ];
                trunk_pts[i * 2] = b;
                trunk_pts[i * 2 - 1] = mid;
                i -= 1;
            }
            trunk_pts[0] = self.origin;
            pt_count = next_count;
            span_jitter *= 0.52;
        }

        // Emit trunk segments.
        for pair_idx in 0..pt_count.saturating_sub(1) {
            if self.segments.len() >= MAX_BOLT_SEGMENTS {
                break;
            }
            self.segments.push(LightningSegment {
                start: trunk_pts[pair_idx],
                end: trunk_pts[pair_idx + 1],
                generation: 0,
                thickness: trunk_thickness,
            });
        }

        // Emit deterministic child forks branching off interior trunk vertices.
        let interior = pt_count.saturating_sub(2);
        if max_forks == 0 || interior == 0 {
            return;
        }
        let trunk_vec = [
            self.target[0] - self.origin[0],
            self.target[1] - self.origin[1],
            self.target[2] - self.origin[2],
        ];
        let trunk_len = (trunk_vec[0] * trunk_vec[0]
            + trunk_vec[1] * trunk_vec[1]
            + trunk_vec[2] * trunk_vec[2])
            .sqrt()
            .max(1.0);

        for fork_idx in 0..max_forks {
            if self.segments.len() >= MAX_BOLT_SEGMENTS {
                break;
            }
            let vertex_idx = 1 + ((fork_idx * 5 + (rng.next_u64() as usize)) % interior);
            let branch_start = trunk_pts[vertex_idx];
            let fork_len = trunk_len * fork_ratio * (0.45 + 0.55 * rng.unit());
            let dir_x = rng.signed_unit() * 0.85;
            let dir_y = -0.55 - 0.35 * rng.unit();
            let dir_z = rng.signed_unit() * 0.85;
            let dir_norm = (dir_x * dir_x + dir_y * dir_y + dir_z * dir_z)
                .sqrt()
                .max(1.0e-4);
            let branch_end = [
                branch_start[0] + (dir_x / dir_norm) * fork_len,
                branch_start[1] + (dir_y / dir_norm) * fork_len,
                branch_start[2] + (dir_z / dir_norm) * fork_len,
            ];

            // Three-segment bent fork with generation 1 (plus optional generation 2 twig).
            let mut fork_pts = [[0.0_f32; 3]; 4];
            fork_pts[0] = branch_start;
            fork_pts[3] = branch_end;
            let fork_jitter = fork_len * 0.16;
            fork_pts[1] = [
                branch_start[0]
                    + (branch_end[0] - branch_start[0]) * 0.33
                    + rng.signed_unit() * fork_jitter,
                branch_start[1] + (branch_end[1] - branch_start[1]) * 0.33,
                branch_start[2]
                    + (branch_end[2] - branch_start[2]) * 0.33
                    + rng.signed_unit() * fork_jitter,
            ];
            fork_pts[2] = [
                branch_start[0]
                    + (branch_end[0] - branch_start[0]) * 0.67
                    + rng.signed_unit() * (fork_jitter * 0.7),
                branch_start[1] + (branch_end[1] - branch_start[1]) * 0.67,
                branch_start[2]
                    + (branch_end[2] - branch_start[2]) * 0.67
                    + rng.signed_unit() * (fork_jitter * 0.7),
            ];
            for k in 0..3 {
                if self.segments.len() >= MAX_BOLT_SEGMENTS {
                    break;
                }
                let t = k as f32 / 3.0;
                self.segments.push(LightningSegment {
                    start: fork_pts[k],
                    end: fork_pts[k + 1],
                    generation: 1,
                    thickness: trunk_thickness * (0.55 - 0.20 * t),
                });
            }

            if self.segments.len() < MAX_BOLT_SEGMENTS && (fork_idx % 2 == 0) {
                let twig_start = fork_pts[1];
                let twig_len = fork_len * 0.32;
                let twig_end = [
                    twig_start[0] + rng.signed_unit() * twig_len * 0.7,
                    twig_start[1] - twig_len * 0.65,
                    twig_start[2] + rng.signed_unit() * twig_len * 0.7,
                ];
                self.segments.push(LightningSegment {
                    start: twig_start,
                    end: twig_end,
                    generation: 2,
                    thickness: trunk_thickness * 0.22,
                });
            }
        }
    }

    /// Counts segments belonging to the primary trunk (`generation == 0`).
    #[must_use]
    pub fn trunk_segment_count(&self) -> usize {
        self.segments.iter().filter(|s| s.generation == 0).count()
    }

    /// Counts segments belonging to secondary/tertiary forks (`generation > 0`).
    #[must_use]
    pub fn fork_segment_count(&self) -> usize {
        self.segments.iter().filter(|s| s.generation > 0).count()
    }
}

/// Instantaneous sampled output of the lightning flash envelope.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct LightningFlashSample {
    /// Normalized flash intensity in `[0.0, 1.0]`.
    pub normalized_intensity: f32,
    /// Absolute lux boost derived from `normalized_intensity`.
    pub flash_lux: f32,
    /// Absolute frame-to-frame change in `normalized_intensity`.
    pub delta_from_prev: f32,
    /// Active discharge phase.
    pub phase: LightningPhase,
    /// `true` when [`LightningMotionMode::ReducedMotion`] clamped intensity or delta.
    pub clamped_by_reduced_motion: bool,
}

/// Headless-safe ECS message emitted at bolt strike time for delayed thunder playback.
#[cfg_attr(feature = "bevy-plugin", derive(Message))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThunderEvent {
    /// Monotonic identifier matching the originating lightning strike.
    pub strike_id: u64,
    /// Acoustic propagation delay in seconds (`distance_m / 343.0`, always `>= 0.0`).
    pub delay_s: f32,
    /// Euclidean listener-to-strike distance in meters (`>= 0.0`).
    pub distance_m: f32,
    /// Distance-attenuated peak audio intensity in `[0.0, 1.0]`.
    pub peak_intensity: f32,
    /// Stereo pan derived from horizontal bearing relative to listener (`[-1.0, 1.0]`).
    pub pan: f32,
}

impl ThunderEvent {
    /// Computes a [`ThunderEvent`] from listener and strike world coordinates.
    #[must_use]
    pub fn from_strike_positions(
        strike_id: u64,
        listener_pos: [f32; 3],
        strike_pos: [f32; 3],
        strike_strength: f32,
    ) -> Self {
        let lp = sanitize_vec3(listener_pos);
        let sp = sanitize_vec3(strike_pos);
        // Compute deltas and Euclidean distances in f64 so large finite strike
        // coordinates (e.g. 1.0e20 m) saturate to the 50 km horizon instead of
        // overflowing f32 squared distance to +Inf and collapsing to 0.0 m.
        let dx = f64::from(sp[0]) - f64::from(lp[0]);
        let dy = f64::from(sp[1]) - f64::from(lp[1]);
        let dz = f64::from(sp[2]) - f64::from(lp[2]);
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let distance_m = if dist_sq.is_finite() {
            dist_sq.sqrt().clamp(0.0, 50_000.0) as f32
        } else if dx.is_finite() && dy.is_finite() && dz.is_finite() {
            50_000.0
        } else {
            0.0
        };
        let delay_s = thunder_delay_seconds(distance_m);
        let horiz_sq = dx * dx + dz * dz;
        let horiz = if horiz_sq.is_finite() {
            horiz_sq.sqrt()
        } else {
            dx.abs().max(dz.abs())
        };
        let pan = if horiz > 1.0e-3 && horiz.is_finite() {
            (dx / horiz).clamp(-1.0, 1.0) as f32
        } else {
            0.0
        };
        let strength = clamp_finite(strike_strength, 0.0, 1.0);
        let attenuation = 1.0 / (1.0 + distance_m / 350.0);
        let peak_intensity = (strength * attenuation).clamp(0.0, 1.0);
        Self {
            strike_id,
            delay_s,
            distance_m,
            peak_intensity,
            pan,
        }
    }
}

/// Computes acoustic travel delay in seconds using `343.0 m/s` (clamped finite, `>= 0.0`).
#[must_use]
pub fn thunder_delay_seconds(distance_m: f32) -> f32 {
    let d = clamp_finite(distance_m, 0.0, 50_000.0);
    let delay = d / SPEED_OF_SOUND_MPS;
    if delay.is_finite() && delay >= 0.0 {
        delay
    } else {
        0.0
    }
}

/// Evaluates the stepped-leader -> return-stroke -> restrike flash envelope.
///
/// Under [`LightningMotionMode::ReducedMotion`], peak intensity is capped at
/// [`REDUCED_MOTION_MAX_FLASH_LEVEL`], rapid restrike pulses are suppressed, and
/// frame-to-frame luminance delta is capped at [`REDUCED_MOTION_MAX_FLASH_DELTA`].
#[must_use]
pub fn evaluate_flash_envelope(
    age_s: f32,
    prev_intensity: f32,
    motion_mode: LightningMotionMode,
    strike_strength: f32,
) -> LightningFlashSample {
    let prev = clamp_finite(prev_intensity, 0.0, 1.0);
    let strength = clamp_finite(strike_strength, 0.0, 1.0);

    if !age_s.is_finite() || age_s < 0.0 || age_s >= 0.60 {
        let mut next = 0.0_f32;
        let mut clamped = false;
        if matches!(motion_mode, LightningMotionMode::ReducedMotion) {
            let max_step = REDUCED_MOTION_MAX_FLASH_DELTA;
            if (next - prev).abs() > max_step {
                next = (prev - max_step).clamp(0.0, REDUCED_MOTION_MAX_FLASH_LEVEL);
                clamped = true;
            }
        }
        return LightningFlashSample {
            normalized_intensity: next,
            flash_lux: 0.0,
            delta_from_prev: (next - prev).abs(),
            phase: LightningPhase::Idle,
            clamped_by_reduced_motion: clamped,
        };
    }

    let (raw, phase) = match motion_mode {
        LightningMotionMode::Normal => {
            if age_s < 0.06 {
                let u = age_s / 0.06;
                let pulse = (0.12 + 0.14 * (u * 12.0).sin().abs()).clamp(0.0, 0.28);
                (pulse * strength, LightningPhase::SteppedLeader)
            } else if age_s < 0.14 {
                let u = (age_s - 0.06) / 0.08;
                let peak = 1.0 - 0.35 * u;
                (peak * strength, LightningPhase::ReturnStroke)
            } else if age_s < 0.28 {
                let u = (age_s - 0.14) / 0.14;
                let decay = 0.65 * (1.0 - u) * (1.0 - u);
                (decay * strength, LightningPhase::Decay)
            } else if age_s < 0.38 {
                let u = (age_s - 0.28) / 0.10;
                let restrike = (0.15 + 0.55 * (1.0 - u)).clamp(0.0, 0.70);
                (restrike * strength, LightningPhase::Restrike)
            } else {
                let u = (age_s - 0.38) / 0.22;
                let tail = 0.15 * (1.0 - u).max(0.0);
                (tail * strength, LightningPhase::Decay)
            }
        }
        LightningMotionMode::ReducedMotion => {
            // Smooth single gentle swell with restrike suppressed.
            if age_s < 0.10 {
                let u = age_s / 0.10;
                (0.32 * u * strength, LightningPhase::SteppedLeader)
            } else if age_s < 0.22 {
                (0.32 * strength, LightningPhase::ReturnStroke)
            } else {
                let u = (age_s - 0.22) / 0.38;
                (0.32 * (1.0 - u).max(0.0) * strength, LightningPhase::Decay)
            }
        }
    };

    let mut normalized = raw.clamp(0.0, 1.0);
    let mut clamped = false;
    if matches!(motion_mode, LightningMotionMode::ReducedMotion) {
        if normalized > REDUCED_MOTION_MAX_FLASH_LEVEL {
            normalized = REDUCED_MOTION_MAX_FLASH_LEVEL;
            clamped = true;
        }
        let delta = normalized - prev;
        if delta.abs() > REDUCED_MOTION_MAX_FLASH_DELTA {
            normalized = if delta > 0.0 {
                prev + REDUCED_MOTION_MAX_FLASH_DELTA
            } else {
                prev - REDUCED_MOTION_MAX_FLASH_DELTA
            }
            .clamp(0.0, REDUCED_MOTION_MAX_FLASH_LEVEL);
            clamped = true;
        }
    }

    LightningFlashSample {
        normalized_intensity: normalized,
        flash_lux: 0.0,
        delta_from_prev: (normalized - prev).abs(),
        phase,
        clamped_by_reduced_motion: clamped,
    }
}

/// ECS resource tracking procedural lightning scheduling, bolt geometry, and flash state.
#[cfg_attr(feature = "bevy-plugin", derive(Resource))]
#[derive(Debug, Clone, PartialEq)]
pub struct LightningSystemState {
    /// Normal vs photosensitivity-capped flash envelope.
    pub motion_mode: LightningMotionMode,
    /// Explicit opt-in permitting cinematic high-rate bursts (`0.15 s` cooldown)
    /// when `motion_mode == Normal`. Defaults to `false` (`>= 0.34 s`, `<= 3 Hz`).
    pub allow_high_rate_bursts: bool,
    /// Listener world coordinates used for thunder distance and stereo pan.
    pub listener_pos: [f32; 3],
    /// Pre-allocated branching bolt buffer reused across strikes.
    pub active_bolt: LightningBoltGeometry,
    /// Active discharge age in seconds (`None` when idle).
    pub active_bolt_age_s: Option<f32>,
    /// Normalized strength of the current strike.
    pub active_strike_strength: f32,
    /// Remaining mandatory cooldown before another strike may fire.
    pub cooldown_remaining_s: f32,
    /// Accumulator driving deterministic strike scheduling from `lightning_rate_hz`.
    pub trigger_accumulator: f32,
    /// Deterministic PRNG seed updated on each strike.
    pub next_seed: u64,
    /// Monotonic strike identifier counter.
    pub strike_counter: u64,
    /// Last evaluated flash sample.
    pub last_flash: LightningFlashSample,
    /// Peak illuminance lux boost at `normalized_intensity == 1.0`.
    pub peak_flash_lux: f32,
    /// Midpoint-displacement configuration reused on each strike.
    pub bolt_config: BoltConfig,
}

impl Default for LightningSystemState {
    fn default() -> Self {
        Self::new(LightningMotionMode::Normal, 0xA110_7E57_2026_0001)
    }
}

impl LightningSystemState {
    /// Constructs a new idle lightning system with a pre-allocated bolt buffer.
    #[must_use]
    pub fn new(motion_mode: LightningMotionMode, seed: u64) -> Self {
        Self {
            motion_mode,
            allow_high_rate_bursts: false,
            listener_pos: [0.0, 1.6, 0.0],
            active_bolt: LightningBoltGeometry::new_preallocated(),
            active_bolt_age_s: None,
            active_strike_strength: 0.0,
            cooldown_remaining_s: 0.0,
            trigger_accumulator: 0.0,
            next_seed: seed,
            strike_counter: 0,
            last_flash: LightningFlashSample::default(),
            peak_flash_lux: 24_000.0,
            bolt_config: BoltConfig::default(),
        }
    }

    /// Explicitly enables or disables cinematic high-rate bursts in `Normal` mode.
    #[must_use]
    pub const fn with_high_rate_bursts(mut self, allow: bool) -> Self {
        self.allow_high_rate_bursts = allow;
        self
    }

    /// Returns the active minimum strike cooldown floor in seconds.
    #[must_use]
    pub const fn effective_min_cooldown_s(&self) -> f32 {
        match self.motion_mode {
            LightningMotionMode::ReducedMotion => REDUCED_MOTION_MIN_COOLDOWN_S,
            LightningMotionMode::Normal => {
                if self.allow_high_rate_bursts {
                    CINEMATIC_BURST_MIN_COOLDOWN_S
                } else {
                    NORMAL_SAFE_MIN_COOLDOWN_S
                }
            }
        }
    }

    /// Manually triggers a deterministic bolt strike if the active cooldown has elapsed.
    pub fn trigger_strike(
        &mut self,
        origin: [f32; 3],
        target: [f32; 3],
        strength: f32,
    ) -> Option<ThunderEvent> {
        // Non-finite cooldown must never bypass the safety cooldown guard.
        if !self.cooldown_remaining_s.is_finite() {
            self.cooldown_remaining_s = self.effective_min_cooldown_s();
            return None;
        }
        if self.cooldown_remaining_s > 0.0 {
            return None;
        }
        let seed = self.next_seed;
        self.next_seed = SplitMix64(seed.wrapping_add(0x9E37_79B9_7F4A_7C15)).next_u64();
        self.strike_counter = self.strike_counter.wrapping_add(1);
        let safe_strength = clamp_finite(strength, 0.05, 1.0);
        self.active_bolt
            .generate_into(seed, origin, target, &self.bolt_config);
        self.active_bolt_age_s = Some(0.0);
        self.active_strike_strength = safe_strength;
        self.cooldown_remaining_s = self.effective_min_cooldown_s();
        Some(ThunderEvent::from_strike_positions(
            self.strike_counter,
            self.listener_pos,
            target,
            safe_strength,
        ))
    }

    /// Advances the lightning scheduler and flash envelope by `dt_s` seconds.
    pub fn step(
        &mut self,
        dt_s: f32,
        lightning_rate_hz: f32,
    ) -> (LightningFlashSample, Option<ThunderEvent>) {
        let dt = clamp_finite(dt_s, 0.0, 2.0);
        let rate = clamp_finite(lightning_rate_hz, 0.0, 5.0);

        let safe_cooldown = if !self.cooldown_remaining_s.is_finite() {
            self.effective_min_cooldown_s()
        } else {
            clamp_finite(self.cooldown_remaining_s, 0.0, 60.0)
        };
        self.cooldown_remaining_s = (safe_cooldown - dt).max(0.0);

        let mut emitted_thunder = None;
        if rate > 0.0 {
            let safe_acc = clamp_finite(self.trigger_accumulator, 0.0, 2.0);
            self.trigger_accumulator = (safe_acc + rate * dt).clamp(0.0, 2.0);
            if self.trigger_accumulator >= 1.0 && self.cooldown_remaining_s <= 0.0 {
                self.trigger_accumulator = (self.trigger_accumulator - 1.0).clamp(0.0, 0.99);
                let mut rng = SplitMix64(self.next_seed);
                let azimuth = rng.unit() * core::f32::consts::TAU;
                let distance = 120.0 + rng.unit() * 680.0;
                let listener = sanitize_vec3(self.listener_pos);
                let tx = listener[0] + azimuth.cos() * distance;
                let tz = listener[2] + azimuth.sin() * distance;
                let target = [tx, 0.0, tz];
                let origin = [
                    tx + rng.signed_unit() * 35.0,
                    180.0,
                    tz + rng.signed_unit() * 35.0,
                ];
                let strength = 0.65 + 0.35 * rng.unit();
                emitted_thunder = self.trigger_strike(origin, target, strength);
            }
        } else {
            self.trigger_accumulator = 0.0;
        }

        let prev_intensity = clamp_finite(self.last_flash.normalized_intensity, 0.0, 1.0);
        let mut sample = if let Some(age) = self.active_bolt_age_s {
            if !age.is_finite() || age < 0.0 {
                self.active_bolt_age_s = None;
                evaluate_flash_envelope(-1.0, prev_intensity, self.motion_mode, 0.0)
            } else {
                let next_age = age + dt;
                let eval = evaluate_flash_envelope(
                    next_age,
                    prev_intensity,
                    self.motion_mode,
                    self.active_strike_strength,
                );
                if next_age >= 0.60 && eval.normalized_intensity <= 1.0e-5 {
                    self.active_bolt_age_s = None;
                } else {
                    self.active_bolt_age_s = Some(next_age);
                }
                eval
            }
        } else {
            evaluate_flash_envelope(-1.0, prev_intensity, self.motion_mode, 0.0)
        };

        sample.flash_lux =
            sample.normalized_intensity * clamp_finite(self.peak_flash_lux, 0.0, 200_000.0);
        self.last_flash = sample;
        (sample, emitted_thunder)
    }
}

#[inline]
fn sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        clamp_finite(v[0], -100_000.0, 100_000.0),
        clamp_finite(v[1], -100_000.0, 100_000.0),
        clamp_finite(v[2], -100_000.0, 100_000.0),
    ]
}

/// Minimal deterministic SplitMix64 PRNG with zero external dependencies.
#[derive(Debug, Clone, Copy)]
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn unit(&mut self) -> f32 {
        let top24 = (self.next_u64() >> 40) as u32;
        (top24 as f32) / ((1u32 << 24) as f32)
    }

    fn signed_unit(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}
