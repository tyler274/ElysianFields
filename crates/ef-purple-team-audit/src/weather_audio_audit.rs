//! Purple-team adversarial audit models, structured findings, percentile latency
//! helpers, and zero-escape `#[cfg(kani)]` harnesses covering weather dynamics,
//! wetness ODE/shader parity, 3D ray-traced acoustics, and binaural DSP.
//!
//! Pure-Rust crates (`bevy-raytraced-audio` and `bevy-binaural-dsp`) are linked
//! and audited directly. Weather crates (`bevy-weather-core` and
//! `bevy-wesl-wetness`) currently declare non-optional `bevy` dependencies
//! (tracked as finding `PT-W01`), so their pure mathematical formulas are
//! mirrored read-only in this module for zero-Bevy headless auditing and Kani
//! model checking.

use bevy_binaural_dsp::hrtf::woodworth_itd_seconds;
use bevy_binaural_dsp::reverb::{MAX_FEEDBACK_GAIN, rt60_feedback_gain};
use bevy_binaural_dsp::soft_limit;
use bevy_raytraced_audio::Vec3 as AcousticVec3;
use bevy_raytraced_audio::material::conserve_energy_band;
use bevy_raytraced_audio::tracer::{
    MAX_DOPPLER_RATIO, MIN_DOPPLER_RATIO, compute_doppler_ratio, compute_propagation_delay_s,
};
use serde::{Deserialize, Serialize};

use crate::{AuditFinding, AuditSeverity};

/// Total number of `#[kani::proof]` harnesses declared in this module.
pub const WEATHER_AUDIO_KANI_HARNESS_COUNT: usize = 6;

/// Speed of sound in dry air at 20 C (m/s), matching `bevy-weather-core`.
pub const WEATHER_SPEED_OF_SOUND_MPS: f32 = 343.0;

/// Minimum cooldown between strikes in reduced-motion mode (seconds).
/// `1.0 / 0.6 = 1.667 Hz`, strictly below the WCAG 2.3.1 `3.0 Hz` flash limit.
pub const REDUCED_MOTION_MIN_COOLDOWN_S: f32 = 0.6;

/// Maximum allowed normalized flash delta per sample in reduced-motion mode.
pub const REDUCED_MOTION_MAX_FLASH_DELTA: f32 = 0.25;

/// Maximum allowed normalized flash peak in reduced-motion mode.
pub const REDUCED_MOTION_MAX_FLASH_LEVEL: f32 = 0.35;

/// Mirrors `bevy_weather_core::state::clamp_finite` verbatim.
///
/// NOTE (`PT-W02`): maps ALL non-finite values (including `+INFINITY`) to `lo`.
#[inline]
#[must_use]
pub fn mirror_clamp_finite(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        lo
    }
}

/// Mirrors `bevy_weather_core::lightning::LightningMotionMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MirrorLightningMode {
    /// Full stepped-leader, return-stroke, and restrike flash envelope.
    #[default]
    Normal,
    /// Photosensitivity-safe envelope capped at `<= 1.67 Hz` (`0.6 s` cooldown).
    ReducedMotion,
}

/// Mirrors `bevy_weather_core::lightning::LightningPhase`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MirrorLightningPhase {
    /// No active flash.
    #[default]
    Idle,
    /// Faint ionizing leader descent.
    SteppedLeader,
    /// Primary return stroke.
    ReturnStroke,
    /// Secondary restrike pulse.
    Restrike,
    /// Exponential post-stroke decay.
    Decay,
}

/// Mirrors `bevy_weather_core::lightning::LightningFlashSample`.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct MirrorLightningSample {
    /// Normalized flash intensity in `[0.0, 1.0]`.
    pub normalized_intensity: f32,
    /// Absolute delta from previous intensity sample.
    pub delta_from_prev: f32,
    /// Active discharge phase.
    pub phase: MirrorLightningPhase,
    /// `true` when reduced-motion clamping activated.
    pub clamped_by_reduced_motion: bool,
}

/// Mirrors `bevy_weather_core::lightning::ThunderEvent`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MirrorThunderEvent {
    /// Monotonic strike identifier.
    pub strike_id: u64,
    /// Acoustic travel delay in seconds (`distance_m / 343.0`).
    pub delay_s: f32,
    /// Clamped Euclidean distance in meters (`[0.0, 50_000.0]`).
    pub distance_m: f32,
    /// Distance-attenuated intensity in `[0.0, 1.0]`.
    pub peak_intensity: f32,
    /// Horizontal stereo pan in `[-1.0, 1.0]`.
    pub pan: f32,
}

impl MirrorThunderEvent {
    /// Mirrors `bevy_weather_core::lightning::ThunderEvent::from_strike_positions`.
    #[must_use]
    pub fn from_strike_positions(
        strike_id: u64,
        listener_pos: [f32; 3],
        strike_pos: [f32; 3],
        strike_strength: f32,
    ) -> Self {
        let lp = mirror_sanitize_vec3(listener_pos);
        let sp = mirror_sanitize_vec3(strike_pos);
        let dx = sp[0] - lp[0];
        let dy = sp[1] - lp[1];
        let dz = sp[2] - lp[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let distance_m = if dist_sq.is_finite() {
            dist_sq.sqrt().clamp(0.0, 50_000.0)
        } else {
            0.0
        };
        let delay_s = mirror_thunder_delay_seconds(distance_m);
        let horiz = (dx * dx + dz * dz).sqrt();
        let pan = if horiz > 1.0e-3 && horiz.is_finite() {
            (dx / horiz).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let strength = mirror_clamp_finite(strike_strength, 0.0, 1.0);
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

#[inline]
fn mirror_sanitize_vec3(v: [f32; 3]) -> [f32; 3] {
    [
        mirror_clamp_finite(v[0], -100_000.0, 100_000.0),
        mirror_clamp_finite(v[1], -100_000.0, 100_000.0),
        mirror_clamp_finite(v[2], -100_000.0, 100_000.0),
    ]
}

/// Mirrors `bevy_weather_core::lightning::thunder_delay_seconds`.
#[must_use]
pub fn mirror_thunder_delay_seconds(distance_m: f32) -> f32 {
    let d = mirror_clamp_finite(distance_m, 0.0, 50_000.0);
    let delay = d / WEATHER_SPEED_OF_SOUND_MPS;
    if delay.is_finite() && delay >= 0.0 {
        delay
    } else {
        0.0
    }
}

/// Mirrors `bevy_weather_core::lightning::evaluate_flash_envelope`.
#[must_use]
pub fn mirror_evaluate_flash_envelope(
    age_s: f32,
    prev_intensity: f32,
    motion_mode: MirrorLightningMode,
    strike_strength: f32,
) -> MirrorLightningSample {
    let prev = mirror_clamp_finite(prev_intensity, 0.0, 1.0);
    let strength = mirror_clamp_finite(strike_strength, 0.0, 1.0);

    if !age_s.is_finite() || age_s < 0.0 || age_s >= 0.60 {
        let mut next = 0.0_f32;
        let mut clamped = false;
        if matches!(motion_mode, MirrorLightningMode::ReducedMotion) {
            let max_step = REDUCED_MOTION_MAX_FLASH_DELTA;
            if (next - prev).abs() > max_step {
                next = (prev - max_step).clamp(0.0, REDUCED_MOTION_MAX_FLASH_LEVEL);
                clamped = true;
            }
        }
        return MirrorLightningSample {
            normalized_intensity: next,
            delta_from_prev: (next - prev).abs(),
            phase: MirrorLightningPhase::Idle,
            clamped_by_reduced_motion: clamped,
        };
    }

    let (raw, phase) = match motion_mode {
        MirrorLightningMode::Normal => {
            if age_s < 0.06 {
                let u = age_s / 0.06;
                let pulse = (0.12 + 0.14 * (u * 12.0).sin().abs()).clamp(0.0, 0.28);
                (pulse * strength, MirrorLightningPhase::SteppedLeader)
            } else if age_s < 0.14 {
                let u = (age_s - 0.06) / 0.08;
                let peak = 1.0 - 0.35 * u;
                (peak * strength, MirrorLightningPhase::ReturnStroke)
            } else if age_s < 0.28 {
                let u = (age_s - 0.14) / 0.14;
                let decay = 0.65 * (1.0 - u) * (1.0 - u);
                (decay * strength, MirrorLightningPhase::Decay)
            } else if age_s < 0.38 {
                let u = (age_s - 0.28) / 0.10;
                let restrike = (0.15 + 0.55 * (1.0 - u)).clamp(0.0, 0.70);
                (restrike * strength, MirrorLightningPhase::Restrike)
            } else {
                let u = (age_s - 0.38) / 0.22;
                let tail = 0.15 * (1.0 - u).max(0.0);
                (tail * strength, MirrorLightningPhase::Decay)
            }
        }
        MirrorLightningMode::ReducedMotion => {
            if age_s < 0.10 {
                let u = age_s / 0.10;
                (0.32 * u * strength, MirrorLightningPhase::SteppedLeader)
            } else if age_s < 0.22 {
                (0.32 * strength, MirrorLightningPhase::ReturnStroke)
            } else {
                let u = (age_s - 0.22) / 0.38;
                (
                    0.32 * (1.0 - u).max(0.0) * strength,
                    MirrorLightningPhase::Decay,
                )
            }
        }
    };

    let mut normalized = raw.clamp(0.0, 1.0);
    let mut clamped = false;
    if matches!(motion_mode, MirrorLightningMode::ReducedMotion) {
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

    MirrorLightningSample {
        normalized_intensity: normalized,
        delta_from_prev: (normalized - prev).abs(),
        phase,
        clamped_by_reduced_motion: clamped,
    }
}

/// Read-only scheduler mirror of `bevy_weather_core::lightning::LightningSystemState`.
#[derive(Debug, Clone, PartialEq)]
pub struct MirrorLightningScheduler {
    /// Normal vs photosensitivity-capped flash envelope.
    pub motion_mode: MirrorLightningMode,
    /// Active discharge age in seconds (`None` when idle).
    pub active_bolt_age_s: Option<f32>,
    /// Active strike strength in `[0.05, 1.0]`.
    pub active_strike_strength: f32,
    /// Remaining mandatory cooldown before another strike may fire.
    pub cooldown_remaining_s: f32,
    /// Deterministic trigger accumulator.
    pub trigger_accumulator: f32,
    /// Monotonic strike counter.
    pub strike_counter: u64,
    /// Last emitted flash sample.
    pub last_flash: MirrorLightningSample,
}

impl MirrorLightningScheduler {
    /// Constructs a new idle lightning scheduler mirror.
    #[must_use]
    pub fn new(motion_mode: MirrorLightningMode) -> Self {
        Self {
            motion_mode,
            active_bolt_age_s: None,
            active_strike_strength: 0.0,
            cooldown_remaining_s: 0.0,
            trigger_accumulator: 0.0,
            strike_counter: 0,
            last_flash: MirrorLightningSample::default(),
        }
    }

    /// Mirrors `LightningSystemState::trigger_strike` (note `PT-W02` on `NaN` cooldown).
    pub fn trigger_strike(&mut self, strength: f32) -> bool {
        if self.cooldown_remaining_s > 0.0 {
            return false;
        }
        self.strike_counter = self.strike_counter.wrapping_add(1);
        self.active_bolt_age_s = Some(0.0);
        self.active_strike_strength = mirror_clamp_finite(strength, 0.05, 1.0);
        self.cooldown_remaining_s = match self.motion_mode {
            MirrorLightningMode::ReducedMotion => REDUCED_MOTION_MIN_COOLDOWN_S,
            MirrorLightningMode::Normal => 0.15,
        };
        true
    }

    /// Mirrors `LightningSystemState::step`, returning `(sample, fired_strike)`.
    pub fn step(&mut self, dt_s: f32, lightning_rate_hz: f32) -> (MirrorLightningSample, bool) {
        let dt = mirror_clamp_finite(dt_s, 0.0, 2.0);
        let rate = mirror_clamp_finite(lightning_rate_hz, 0.0, 5.0);
        self.cooldown_remaining_s = (self.cooldown_remaining_s - dt).max(0.0);

        let mut fired = false;
        if rate > 0.0 {
            self.trigger_accumulator += rate * dt;
            if self.trigger_accumulator >= 1.0 && self.cooldown_remaining_s <= 0.0 {
                self.trigger_accumulator = (self.trigger_accumulator - 1.0).clamp(0.0, 0.99);
                fired = self.trigger_strike(1.0);
            }
        } else {
            self.trigger_accumulator = 0.0;
        }

        let prev_intensity = self.last_flash.normalized_intensity;
        let sample = if let Some(age) = self.active_bolt_age_s {
            let next_age = age + dt;
            let eval = mirror_evaluate_flash_envelope(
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
        } else {
            mirror_evaluate_flash_envelope(-1.0, prev_intensity, self.motion_mode, 0.0)
        };
        self.last_flash = sample;
        (sample, fired)
    }
}

/// Mirrors `bevy_weather_core::state::WeatherParameters` core channels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorWeatherParameters {
    /// Rainfall intensity in `[0.0, 1.0]`.
    pub rain_intensity: f32,
    /// Snowfall intensity in `[0.0, 1.0]`.
    pub snow_intensity: f32,
    /// Ashfall intensity in `[0.0, 1.0]`.
    pub ash_intensity: f32,
    /// Fog density in `[0.0, 1.0]`.
    pub fog_density: f32,
    /// Ambient lux in `[0.0, 200_000.0]`.
    pub ambient_lux: f32,
    /// Lightning rate in `[0.0, 5.0]` Hz.
    pub lightning_rate_hz: f32,
    /// Wetness target in `[0.0, 1.0]`.
    pub wetness_target: f32,
    /// Drying rate in `[0.0, 10.0]`.
    pub drying_rate: f32,
}

impl MirrorWeatherParameters {
    /// Mirrors `WeatherParameters::sanitized`.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            rain_intensity: mirror_clamp_finite(self.rain_intensity, 0.0, 1.0),
            snow_intensity: mirror_clamp_finite(self.snow_intensity, 0.0, 1.0),
            ash_intensity: mirror_clamp_finite(self.ash_intensity, 0.0, 1.0),
            fog_density: mirror_clamp_finite(self.fog_density, 0.0, 1.0),
            ambient_lux: mirror_clamp_finite(self.ambient_lux, 0.0, 200_000.0),
            lightning_rate_hz: mirror_clamp_finite(self.lightning_rate_hz, 0.0, 5.0),
            wetness_target: mirror_clamp_finite(self.wetness_target, 0.0, 1.0),
            drying_rate: mirror_clamp_finite(self.drying_rate, 0.0, 10.0),
        }
    }

    /// Mirrors `WeatherParameters::lerp`.
    #[must_use]
    pub fn lerp(self, target: Self, alpha: f32) -> Self {
        let a = mirror_clamp_finite(alpha, 0.0, 1.0);
        let s = self.sanitized();
        let t = target.sanitized();
        Self {
            rain_intensity: s.rain_intensity + (t.rain_intensity - s.rain_intensity) * a,
            snow_intensity: s.snow_intensity + (t.snow_intensity - s.snow_intensity) * a,
            ash_intensity: s.ash_intensity + (t.ash_intensity - s.ash_intensity) * a,
            fog_density: s.fog_density + (t.fog_density - s.fog_density) * a,
            ambient_lux: s.ambient_lux + (t.ambient_lux - s.ambient_lux) * a,
            lightning_rate_hz: s.lightning_rate_hz
                + (t.lightning_rate_hz - s.lightning_rate_hz) * a,
            wetness_target: s.wetness_target + (t.wetness_target - s.wetness_target) * a,
            drying_rate: s.drying_rate + (t.drying_rate - s.drying_rate) * a,
        }
        .sanitized()
    }

    /// Returns `true` when every channel is finite and inside its sanitized range.
    #[must_use]
    pub fn is_finite_and_bounded(self) -> bool {
        (0.0..=1.0).contains(&self.rain_intensity)
            && (0.0..=1.0).contains(&self.snow_intensity)
            && (0.0..=1.0).contains(&self.ash_intensity)
            && (0.0..=1.0).contains(&self.fog_density)
            && (0.0..=200_000.0).contains(&self.ambient_lux)
            && (0.0..=5.0).contains(&self.lightning_rate_hz)
            && (0.0..=1.0).contains(&self.wetness_target)
            && (0.0..=10.0).contains(&self.drying_rate)
    }
}

/// Mirrors `bevy_weather_core::state::WeatherDirector` crossfade stepping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MirrorWeatherDirector {
    /// Current blended parameters.
    pub current: MirrorWeatherParameters,
    /// Target parameters.
    pub target: MirrorWeatherParameters,
    /// Exponential crossfade rate constant in inverse seconds.
    pub crossfade_rate_hz: f32,
    /// Total accumulated simulation time in seconds.
    pub elapsed_s: f64,
}

impl MirrorWeatherDirector {
    /// Mirrors `WeatherDirector::set_preset_with_duration` (note `PT-W02` on `NaN` duration).
    pub fn set_duration_s(&mut self, duration_s: f32) {
        let safe_duration = mirror_clamp_finite(duration_s, 0.05, 600.0);
        self.crossfade_rate_hz = (3.0 / safe_duration).clamp(0.005, 60.0);
    }

    /// Mirrors `WeatherDirector::step`.
    pub fn step(&mut self, dt_s: f32) {
        let dt = mirror_clamp_finite(dt_s, 0.0, 10.0);
        self.elapsed_s += f64::from(dt);
        if dt <= 0.0 {
            self.current = self.current.sanitized();
            self.target = self.target.sanitized();
            return;
        }
        let rate = mirror_clamp_finite(self.crossfade_rate_hz, 0.001, 100.0);
        let alpha = (1.0 - (-rate * dt).exp()).clamp(0.0, 1.0);
        self.current = self.current.lerp(self.target, alpha);
    }
}

/// Mirrors `bevy_weather_core::wetness_ode::WetnessOdeParams`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MirrorWetnessOdeParams {
    /// Rain intake rate on shoulders (`1/s`).
    pub rain_intake_shoulder: f32,
    /// Rain intake rate on upper chest (`1/s`).
    pub rain_intake_chest: f32,
    /// Runoff transfer rate from shoulders into clavicle pool (`1/s`).
    pub shoulder_to_clavicle_rate: f32,
    /// Runoff transfer rate from upper chest into clavicle pool (`1/s`).
    pub chest_to_clavicle_rate: f32,
    /// Clavicle overflow threshold before spilling into cleavage channel.
    pub clavicle_overflow_threshold: f32,
    /// Transfer rate from clavicle pool overflow into cleavage channel (`1/s`).
    pub clavicle_to_cleavage_rate: f32,
    /// Wicking rate from cleavage channel into bodice (`1/s`).
    pub cleavage_to_bodice_rate: f32,
    /// Bypass drip rate from cleavage channel to skirt hem (`1/s`).
    pub cleavage_to_skirt_rate: f32,
    /// Downward creep rate from bodice to skirt hem (`1/s`).
    pub bodice_to_skirt_rate: f32,
    /// Ground puddle gain rate (`1/s`).
    pub ground_puddle_gain_rate: f32,
    /// Skin evaporation rate (`1/s`).
    pub skin_evap_rate: f32,
    /// Fabric evaporation rate (`1/s`).
    pub fabric_evap_rate: f32,
    /// Puddle drain rate (`1/s`).
    pub puddle_drain_rate: f32,
    /// Max substep duration (seconds).
    pub max_substep_dt: f32,
    /// Max substep count per `step` call.
    pub max_substeps: u32,
}

impl Default for MirrorWetnessOdeParams {
    fn default() -> Self {
        Self {
            rain_intake_shoulder: 0.42,
            rain_intake_chest: 0.36,
            shoulder_to_clavicle_rate: 0.55,
            chest_to_clavicle_rate: 0.48,
            clavicle_overflow_threshold: 0.08,
            clavicle_to_cleavage_rate: 0.85,
            cleavage_to_bodice_rate: 0.72,
            cleavage_to_skirt_rate: 0.25,
            bodice_to_skirt_rate: 0.14,
            ground_puddle_gain_rate: 0.22,
            skin_evap_rate: 0.24,
            fabric_evap_rate: 0.045,
            puddle_drain_rate: 0.06,
            max_substep_dt: 0.05,
            max_substeps: 12,
        }
    }
}

/// Mirrors `bevy_weather_core::wetness_ode::CharacterWetnessState`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MirrorWetnessState {
    /// Overhead shelter occlusion in `[0.0, 1.0]`.
    pub sky_occlusion: f32,
    /// Face exposure mask in `[0.0, 1.0]`.
    pub face_exposure_mask: f32,
    /// Face wetness in `[0.0, 1.0]`.
    pub face_wetness: f32,
    /// Shoulder wetness in `[0.0, 1.0]`.
    pub shoulder_wetness: f32,
    /// Upper chest wetness in `[0.0, 1.0]`.
    pub upper_chest_wetness: f32,
    /// Clavicle hollow pool in `[0.0, 1.0]`.
    pub clavicle_pool: f32,
    /// Cleavage channel runoff flux in `[0.0, 1.0]`.
    pub cleavage_channel_flux: f32,
    /// Bodice fabric wicking saturation in `[0.0, 1.0]`.
    pub bodice_wicking_level: f32,
    /// Skirt hem wetness in `[0.0, 1.0]`.
    pub skirt_hem_wetness: f32,
    /// Ground puddle wetness in `[0.0, 1.0]`.
    pub ground_puddle_wetness: f32,
}

impl Default for MirrorWetnessState {
    fn default() -> Self {
        Self::dry()
    }
}

impl MirrorWetnessState {
    /// Completely dry state with default face preservation (`0.25`).
    #[must_use]
    pub const fn dry() -> Self {
        Self {
            sky_occlusion: 0.0,
            face_exposure_mask: 0.25,
            face_wetness: 0.0,
            shoulder_wetness: 0.0,
            upper_chest_wetness: 0.0,
            clavicle_pool: 0.0,
            cleavage_channel_flux: 0.0,
            bodice_wicking_level: 0.0,
            skirt_hem_wetness: 0.0,
            ground_puddle_wetness: 0.0,
        }
    }

    /// Clamps every field into finite `[0.0, 1.0]`.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            sky_occlusion: mirror_clamp_finite(self.sky_occlusion, 0.0, 1.0),
            face_exposure_mask: mirror_clamp_finite(self.face_exposure_mask, 0.0, 1.0),
            face_wetness: mirror_clamp_finite(self.face_wetness, 0.0, 1.0),
            shoulder_wetness: mirror_clamp_finite(self.shoulder_wetness, 0.0, 1.0),
            upper_chest_wetness: mirror_clamp_finite(self.upper_chest_wetness, 0.0, 1.0),
            clavicle_pool: mirror_clamp_finite(self.clavicle_pool, 0.0, 1.0),
            cleavage_channel_flux: mirror_clamp_finite(self.cleavage_channel_flux, 0.0, 1.0),
            bodice_wicking_level: mirror_clamp_finite(self.bodice_wicking_level, 0.0, 1.0),
            skirt_hem_wetness: mirror_clamp_finite(self.skirt_hem_wetness, 0.0, 1.0),
            ground_puddle_wetness: mirror_clamp_finite(self.ground_puddle_wetness, 0.0, 1.0),
        }
    }

    /// Returns `true` when every field is finite and inside `[0.0, 1.0]`.
    #[must_use]
    pub fn is_finite_and_bounded(&self) -> bool {
        let fields = [
            self.sky_occlusion,
            self.face_exposure_mask,
            self.face_wetness,
            self.shoulder_wetness,
            self.upper_chest_wetness,
            self.clavicle_pool,
            self.cleavage_channel_flux,
            self.bodice_wicking_level,
            self.skirt_hem_wetness,
            self.ground_puddle_wetness,
        ];
        fields
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }

    /// Mirrors `CharacterWetnessState::step` with bounded fixed substeps.
    pub fn step(
        &mut self,
        dt_s: f32,
        rain_intensity: f32,
        base_drying_rate: f32,
        params: &MirrorWetnessOdeParams,
    ) {
        let total_dt = mirror_clamp_finite(dt_s, 0.0, 1.0);
        if total_dt <= 0.0 {
            *self = self.sanitized();
            return;
        }
        let max_sub = mirror_clamp_finite(params.max_substep_dt, 0.005, 0.25);
        let max_steps = params.max_substeps.clamp(1, 32);
        let needed = (total_dt / max_sub).ceil().clamp(1.0, max_steps as f32) as u32;
        let sub_dt = total_dt / needed as f32;
        for _ in 0..needed {
            self.step_single_dt(sub_dt, rain_intensity, base_drying_rate, params);
        }
    }

    /// Mirrors `CharacterWetnessState::step_single_dt`.
    pub fn step_single_dt(
        &mut self,
        dt_s: f32,
        rain_intensity: f32,
        base_drying_rate: f32,
        params: &MirrorWetnessOdeParams,
    ) {
        let mut s = self.sanitized();
        let dt = mirror_clamp_finite(dt_s, 0.0, 0.25);
        let dry = mirror_clamp_finite(base_drying_rate, 0.0, 4.0);
        let intake_factor = mirror_effective_rain_intake(rain_intensity, s.sky_occlusion);

        let face_in = intake_factor
            * s.face_exposure_mask
            * mirror_clamp_finite(params.rain_intake_shoulder, 0.0, 4.0)
            * dt;
        let shoulder_in =
            intake_factor * mirror_clamp_finite(params.rain_intake_shoulder, 0.0, 4.0) * dt;
        let chest_in = intake_factor * mirror_clamp_finite(params.rain_intake_chest, 0.0, 4.0) * dt;
        let puddle_in =
            intake_factor * mirror_clamp_finite(params.ground_puddle_gain_rate, 0.0, 4.0) * dt;

        s.face_wetness = (s.face_wetness + face_in).clamp(0.0, 1.0);
        s.shoulder_wetness = (s.shoulder_wetness + shoulder_in).clamp(0.0, 1.0);
        s.upper_chest_wetness = (s.upper_chest_wetness + chest_in).clamp(0.0, 1.0);
        s.ground_puddle_wetness = (s.ground_puddle_wetness + puddle_in).clamp(0.0, 1.0);

        let (sh_after, clav_after_sh, _) = mirror_conservative_flux_transfer(
            s.shoulder_wetness,
            s.clavicle_pool,
            params.shoulder_to_clavicle_rate,
            dt,
        );
        s.shoulder_wetness = sh_after;
        s.clavicle_pool = clav_after_sh;

        let (ch_after, clav_after_ch, _) = mirror_conservative_flux_transfer(
            s.upper_chest_wetness,
            s.clavicle_pool,
            params.chest_to_clavicle_rate,
            dt,
        );
        s.upper_chest_wetness = ch_after;
        s.clavicle_pool = clav_after_ch;

        let threshold = mirror_clamp_finite(params.clavicle_overflow_threshold, 0.0, 0.95);
        let clav_excess = (s.clavicle_pool - threshold).max(0.0);
        if clav_excess > 0.0 {
            let max_rate = mirror_clamp_finite(params.clavicle_to_cleavage_rate, 0.0, 4.0);
            let raw_flow = clav_excess * max_rate * dt;
            let capacity = (1.0 - s.cleavage_channel_flux).max(0.0);
            let flow = raw_flow.min(clav_excess).min(capacity).max(0.0);
            s.clavicle_pool = (s.clavicle_pool - flow).clamp(0.0, 1.0);
            s.cleavage_channel_flux = (s.cleavage_channel_flux + flow).clamp(0.0, 1.0);
        }

        let (clv_after_b, bodice_after, _) = mirror_conservative_flux_transfer(
            s.cleavage_channel_flux,
            s.bodice_wicking_level,
            params.cleavage_to_bodice_rate,
            dt,
        );
        s.cleavage_channel_flux = clv_after_b;
        s.bodice_wicking_level = bodice_after;

        let (clv_after_s, skirt_after_clv, _) = mirror_conservative_flux_transfer(
            s.cleavage_channel_flux,
            s.skirt_hem_wetness,
            params.cleavage_to_skirt_rate,
            dt,
        );
        s.cleavage_channel_flux = clv_after_s;
        s.skirt_hem_wetness = skirt_after_clv;

        let (bodice_after_s, skirt_after_b, _) = mirror_conservative_flux_transfer(
            s.bodice_wicking_level,
            s.skirt_hem_wetness,
            params.bodice_to_skirt_rate,
            dt,
        );
        s.bodice_wicking_level = bodice_after_s;
        s.skirt_hem_wetness = skirt_after_b;

        let skin_keep = (-mirror_clamp_finite(params.skin_evap_rate, 0.0, 4.0) * dry * dt).exp();
        let fabric_keep =
            (-mirror_clamp_finite(params.fabric_evap_rate, 0.0, 4.0) * dry * dt).exp();
        let puddle_keep =
            (-mirror_clamp_finite(params.puddle_drain_rate, 0.0, 4.0) * dry * dt).exp();

        s.face_wetness = (s.face_wetness * skin_keep).clamp(0.0, 1.0);
        s.shoulder_wetness = (s.shoulder_wetness * skin_keep).clamp(0.0, 1.0);
        s.upper_chest_wetness = (s.upper_chest_wetness * skin_keep).clamp(0.0, 1.0);
        s.clavicle_pool = (s.clavicle_pool * skin_keep).clamp(0.0, 1.0);
        s.cleavage_channel_flux = (s.cleavage_channel_flux * skin_keep).clamp(0.0, 1.0);
        s.bodice_wicking_level = (s.bodice_wicking_level * fabric_keep).clamp(0.0, 1.0);
        s.skirt_hem_wetness = (s.skirt_hem_wetness * fabric_keep).clamp(0.0, 1.0);
        s.ground_puddle_wetness = (s.ground_puddle_wetness * puddle_keep).clamp(0.0, 1.0);

        *self = s.sanitized();
    }
}

/// Mirrors `bevy_weather_core::wetness_ode::effective_rain_intake`.
#[must_use]
pub fn mirror_effective_rain_intake(rain_intensity: f32, sky_occlusion: f32) -> f32 {
    let rain = mirror_clamp_finite(rain_intensity, 0.0, 1.0);
    let occ = mirror_clamp_finite(sky_occlusion, 0.0, 1.0);
    (rain * (1.0 - occ)).clamp(0.0, 1.0)
}

/// Mirrors `bevy_weather_core::wetness_ode::conservative_flux_transfer`.
#[must_use]
pub fn mirror_conservative_flux_transfer(
    src: f32,
    dst: f32,
    rate: f32,
    dt_s: f32,
) -> (f32, f32, f32) {
    let s = mirror_clamp_finite(src, 0.0, 1.0);
    let d = mirror_clamp_finite(dst, 0.0, 1.0);
    let r = mirror_clamp_finite(rate, 0.0, 4.0);
    let dt = mirror_clamp_finite(dt_s, 0.0, 0.25);
    let capacity = (1.0 - d).max(0.0);
    let desired = (s * r * dt).max(0.0);
    let transferred = desired.min(s).min(capacity).max(0.0);
    let new_src = (s - transferred).clamp(0.0, 1.0);
    let new_dst = (d + transferred).clamp(0.0, 1.0);
    (new_src, new_dst, transferred)
}

/// Mirrors `bevy_wesl_wetness::cpu_ref::evaluate_face_wetness_mask` verbatim.
///
/// NOTE (`PT-W09`): direct `.clamp(...)` propagates `NaN` instead of sanitizing.
#[must_use]
pub fn mirror_evaluate_face_wetness(raw_wetness: f32, face_region: f32, suppression: f32) -> f32 {
    let w = raw_wetness.clamp(0.0, 1.0);
    let face = face_region.clamp(0.0, 1.0);
    let sup = suppression.clamp(0.0, 1.0);
    w * (1.0 - face * sup).clamp(0.0, 1.0)
}

/// Percentile latency summary in microseconds for CPU microbenchmarks.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatencyStatsUs {
    /// Sample count.
    pub samples: usize,
    /// Minimum latency (us).
    pub min_us: f64,
    /// Median latency (p50, us).
    pub p50_us: f64,
    /// 95th percentile latency (us).
    pub p95_us: f64,
    /// 99th percentile latency (us).
    pub p99_us: f64,
    /// Maximum latency (us).
    pub max_us: f64,
    /// Mean latency (us).
    pub mean_us: f64,
}

/// Computes sorted percentile latency stats from raw nanosecond timings.
#[must_use]
pub fn compute_latency_stats_us(mut timings_ns: Vec<u128>) -> LatencyStatsUs {
    if timings_ns.is_empty() {
        return LatencyStatsUs {
            samples: 0,
            min_us: 0.0,
            p50_us: 0.0,
            p95_us: 0.0,
            p99_us: 0.0,
            max_us: 0.0,
            mean_us: 0.0,
        };
    }
    timings_ns.sort_unstable();
    let n = timings_ns.len();
    let pct = |p: f64| -> f64 {
        let idx = ((n - 1) as f64 * p).round() as usize;
        timings_ns[idx.min(n - 1)] as f64 / 1000.0
    };
    let sum_ns: u128 = timings_ns.iter().copied().fold(0u128, u128::saturating_add);
    LatencyStatsUs {
        samples: n,
        min_us: timings_ns[0] as f64 / 1000.0,
        p50_us: pct(0.50),
        p95_us: pct(0.95),
        p99_us: pct(0.99),
        max_us: timings_ns[n - 1] as f64 / 1000.0,
        mean_us: (sum_ns as f64 / n as f64) / 1000.0,
    }
}

/// Returns the catalog of concrete purple-team findings (`PT-W01`..`PT-W09`).
#[must_use]
pub fn weather_audio_findings() -> Vec<AuditFinding> {
    vec![
        AuditFinding {
            id: "PT-W01".to_owned(),
            severity: AuditSeverity::Medium,
            target: "bevy-weather-core/Cargo.toml, bevy-wesl-wetness/Cargo.toml".to_owned(),
            summary: "Non-optional bevy dependency (bevy_render, bevy_pbr) blocks pure-Rust, audit, and wasm headless consumers from linking weather math and cpu_ref without compiling Bevy.".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W02".to_owned(),
            severity: AuditSeverity::Medium,
            target: "bevy-weather-core/src/{state.rs, lightning.rs}".to_owned(),
            summary: "clamp_finite maps +INFINITY to lo (-100000.0 in sanitize_vec3, flipping far-right thunder pan to -1.0); NaN duration snaps crossfade rate to 60 Hz; NaN cooldown_remaining_s bypasses trigger_strike guard.".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W03".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-weather-core/src/lightning.rs".to_owned(),
            summary: "Normal lightning mode uses 0.15 s cooldown (6.67 Hz max strike rate), exceeding WCAG 2.3.1 3 Hz threshold unless ReducedMotion (0.6 s cooldown, 1.67 Hz) is active.".to_owned(),
            remediation_required: false,
        },
        AuditFinding {
            id: "PT-W04".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-raytraced-audio/src/{math.rs, bvh.rs}".to_owned(),
            summary: "Aabb::is_empty returns false when min/max hold NaN because NaN > NaN is false; AcousticBvh::all_hits_sorted allocates stack and hits Vecs per occlusion query.".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W05".to_owned(),
            severity: AuditSeverity::Medium,
            target: "bevy-binaural-dsp/src/processor.rs".to_owned(),
            summary: "Continuous Doppler offset accumulator clamps at 0.0 when approaching from zero propagation delay (preventing upward pitch shift) and saturates at max_prop_delay_samples * 0.4 when receding (abruptly dropping pitch shift back to 1.0).".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W06".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-binaural-dsp/src/reverb.rs".to_owned(),
            summary: "Fdn8Reverb damping gains refresh only in update_params rather than as current_delays smoothly interpolates; INV_SQRT_8 constant rounds 9.4e-9 above exact 1/sqrt(8) (masked by MAX_FEEDBACK_GAIN = 0.9985).".to_owned(),
            remediation_required: false,
        },
        AuditFinding {
            id: "PT-W07".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-binaural-dsp/src/hrtf.rs".to_owned(),
            summary: "On a 180-degree azimuth jump, delay and gain smooth over 4 ms, but head-shadow, pinna-notch, and front/back biquad coefficients snap instantaneously in one sample, causing a measurable high-frequency step discontinuity.".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W08".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-binaural-dsp/src/processor.rs".to_owned(),
            summary: "Direct occlusion low-pass biquad coefficients snap instantaneously on cutoff jumps or when crossing the 0.43 * sample_rate bypass threshold.".to_owned(),
            remediation_required: true,
        },
        AuditFinding {
            id: "PT-W09".to_owned(),
            severity: AuditSeverity::Low,
            target: "bevy-wesl-wetness/src/cpu_ref.rs".to_owned(),
            summary: "CPU reference evaluators call f32::clamp directly instead of a finite-guarded clamp; NaN inputs propagate through evaluate_face_wetness_mask, evaluate_concavity_pool, and porous/clearcoat helpers.".to_owned(),
            remediation_required: true,
        },
    ]
}

// Pure-Rust check helpers shared by both unit tests and zero-escape Kani harnesses.

/// Verifies `ReducedMotion` envelope respects ceiling and delta caps for all bit patterns.
#[must_use]
pub fn check_reduced_motion_flash_caps(age_s: f32, prev_intensity: f32, strength: f32) -> bool {
    let prev = mirror_clamp_finite(prev_intensity, 0.0, REDUCED_MOTION_MAX_FLASH_LEVEL);
    let sample =
        mirror_evaluate_flash_envelope(age_s, prev, MirrorLightningMode::ReducedMotion, strength);
    sample.normalized_intensity.is_finite()
        && sample.normalized_intensity >= 0.0
        && sample.normalized_intensity <= REDUCED_MOTION_MAX_FLASH_LEVEL + 1.0e-6
        && sample.delta_from_prev <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6
        && (sample.normalized_intensity - prev).abs() <= REDUCED_MOTION_MAX_FLASH_DELTA + 1.0e-6
}

/// Verifies `343 m/s` thunder delay monotonicity and finiteness across arbitrary distances.
#[must_use]
pub fn check_thunder_delay_monotone(dist_a: f32, dist_b: f32) -> bool {
    let a = mirror_clamp_finite(dist_a, 0.0, 50_000.0);
    let b = mirror_clamp_finite(dist_b, 0.0, 50_000.0);
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let t_lo = mirror_thunder_delay_seconds(lo);
    let t_hi = mirror_thunder_delay_seconds(hi);
    t_lo.is_finite() && t_hi.is_finite() && t_lo >= 0.0 && t_lo <= t_hi
}

/// Verifies wetness ODE step keeps all 10 fields finite and clamped to `[0.0, 1.0]`.
#[must_use]
pub fn check_wetness_ode_step_bounds(
    initial: MirrorWetnessState,
    dt_s: f32,
    rain: f32,
    drying: f32,
) -> bool {
    let mut state = initial;
    let params = MirrorWetnessOdeParams::default();
    state.step_single_dt(dt_s, rain, drying, &params);
    state.is_finite_and_bounded()
}

/// Verifies Doppler ratio returned by real `bevy-raytraced-audio` is always finite in `[0.5, 2.0]`.
#[must_use]
pub fn check_real_doppler_bounds(e_pos_x: f32, e_vel_x: f32, l_vel_x: f32) -> bool {
    let ratio = compute_doppler_ratio(
        AcousticVec3::new(e_pos_x, 0.0, 0.0),
        AcousticVec3::new(e_vel_x, 0.0, 0.0),
        AcousticVec3::ZERO,
        AcousticVec3::new(l_vel_x, 0.0, 0.0),
    );
    ratio.is_finite() && (MIN_DOPPLER_RATIO..=MAX_DOPPLER_RATIO).contains(&ratio)
}

/// Verifies energy conservation, propagation delay, and Woodworth ITD bounds on real crates.
#[must_use]
pub fn check_real_audio_safety_bounds(
    absorption: f32,
    transmission: f32,
    distance_m: f32,
    lateral_rad: f32,
    sample: f32,
) -> bool {
    let (a, r, t) = conserve_energy_band(absorption, transmission);
    let energy_ok = a.is_finite()
        && r.is_finite()
        && t.is_finite()
        && (0.0..=1.0).contains(&a)
        && (0.0..=1.0).contains(&r)
        && (0.0..=1.0).contains(&t)
        && a + r + t <= 1.0 + 1.0e-5;
    let delay = compute_propagation_delay_s(distance_m);
    let delay_ok = delay.is_finite() && delay >= 0.0;
    let itd = woodworth_itd_seconds(lateral_rad, 0.0875);
    let itd_ok = itd.is_finite() && (0.0..=0.002).contains(&itd);
    let lim = soft_limit(sample);
    let lim_ok = lim.is_finite() && lim > -1.0 && lim < 1.0;
    energy_ok && delay_ok && itd_ok && lim_ok
}

/// Verifies `Fdn8Reverb` per-band feedback gain stays strictly below `MAX_FEEDBACK_GAIN < 0.999`.
#[must_use]
pub fn check_real_fdn_feedback_gain(delay_s: f32, rt60_s: f32) -> bool {
    let g = rt60_feedback_gain(delay_s, rt60_s);
    g.is_finite() && (0.0..=MAX_FEEDBACK_GAIN).contains(&g) && g < 0.999
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn proof_reduced_motion_flash_caps_all_f32_bits() {
        let age = f32::from_bits(kani::any());
        let prev = f32::from_bits(kani::any());
        let strength = f32::from_bits(kani::any());
        assert!(check_reduced_motion_flash_caps(age, prev, strength));
    }

    #[kani::proof]
    fn proof_thunder_delay_monotone_all_f32_bits() {
        let d_a = f32::from_bits(kani::any());
        let d_b = f32::from_bits(kani::any());
        assert!(check_thunder_delay_monotone(d_a, d_b));
    }

    #[kani::proof]
    fn proof_wetness_ode_clamped_unit_interval() {
        let dt = (f32::from(kani::any::<u8>())) * 0.004 - 0.1;
        let rain = (f32::from(kani::any::<u8>())) * (1.5 / 255.0);
        let drying = (f32::from(kani::any::<u8>())) * (4.0 / 255.0);
        let raw_w = (f32::from(kani::any::<u8>())) * (1.4 / 255.0) - 0.2;
        let state = MirrorWetnessState {
            sky_occlusion: raw_w,
            face_exposure_mask: 0.25,
            face_wetness: raw_w,
            shoulder_wetness: raw_w,
            upper_chest_wetness: raw_w,
            clavicle_pool: raw_w,
            cleavage_channel_flux: raw_w,
            bodice_wicking_level: raw_w,
            skirt_hem_wetness: raw_w,
            ground_puddle_wetness: raw_w,
        };
        assert!(check_wetness_ode_step_bounds(state, dt, rain, drying));
    }

    #[kani::proof]
    fn proof_real_doppler_clamped_mach_plus() {
        let e_pos_x = f32::from_bits(kani::any());
        let e_vel_x = f32::from_bits(kani::any());
        let l_vel_x = f32::from_bits(kani::any());
        assert!(check_real_doppler_bounds(e_pos_x, e_vel_x, l_vel_x));
    }

    #[kani::proof]
    fn proof_real_audio_energy_delay_itd_limiter() {
        let abs = f32::from_bits(kani::any());
        let trans = f32::from_bits(kani::any());
        let dist = f32::from_bits(kani::any());
        let lat = f32::from_bits(kani::any());
        let sample = f32::from_bits(kani::any());
        assert!(check_real_audio_safety_bounds(
            abs, trans, dist, lat, sample
        ));
    }

    #[kani::proof]
    fn proof_real_fdn_feedback_gain_stable() {
        let delay_s = f32::from_bits(kani::any());
        let rt60_s = f32::from_bits(kani::any());
        assert!(check_real_fdn_feedback_gain(delay_s, rt60_s));
    }
}
