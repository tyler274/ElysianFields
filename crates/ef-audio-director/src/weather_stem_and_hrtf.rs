//! Dynamic weather stem crossfade mixer (rain/wind/fog/thunder), speed-of-sound
//! (`343 m/s`) thunder ducking envelope, headphone binaural HRTF vs stereo speaker
//! spatial switch, and fail-closed `DistributionProfile::Commercial` fallback gate.
//!
//! Pure-Rust, pure-integer (zero floating-point math), `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, deterministic, and strictly pure ASCII.

use serde::{Deserialize, Serialize};

use crate::commercial_gate::{
    CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile, VoiceSourceKind,
};

/// Basis-point unity gain ceiling (`10_000` == `100.00%`).
pub const MAX_GAIN_BPS: u16 = 10_000;

/// Speed of sound in dry air at sea level used for thunder propagation delay.
pub const SPEED_OF_SOUND_M_PER_S: u32 = 343;

/// Maximum modeled thunder strike distance in meters (`20 km`).
pub const MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Maximum ducking attenuation depth (`8_500` bps == `-85%` linear ceiling guard).
pub const MAX_DUCK_DEPTH_BPS: u16 = 8_500;

/// Dynamic weather stem channels managed by the mixer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherStemKind {
    Rain,
    Wind,
    Fog,
    Thunder,
}

/// Clamped basis-point mix levels (`0..=10_000`) for all four weather stems.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WeatherStemMixBps {
    pub rain_bps: u16,
    pub wind_bps: u16,
    pub fog_bps: u16,
    pub thunder_bps: u16,
}

impl WeatherStemMixBps {
    /// Returns a copy with every stem strictly clamped to `0..=10_000` bps.
    #[must_use]
    pub const fn clamped(self) -> Self {
        Self {
            rain_bps: clamp_gain_bps(self.rain_bps),
            wind_bps: clamp_gain_bps(self.wind_bps),
            fog_bps: clamp_gain_bps(self.fog_bps),
            thunder_bps: clamp_gain_bps(self.thunder_bps),
        }
    }

    /// Returns `true` when every stem level satisfies `<= MAX_GAIN_BPS`.
    #[must_use]
    pub const fn all_in_bounds(self) -> bool {
        self.rain_bps <= MAX_GAIN_BPS
            && self.wind_bps <= MAX_GAIN_BPS
            && self.fog_bps <= MAX_GAIN_BPS
            && self.thunder_bps <= MAX_GAIN_BPS
    }
}

/// Clamps any raw basis-point gain strictly into `0..=10_000`.
#[must_use]
pub const fn clamp_gain_bps(raw_bps: u16) -> u16 {
    if raw_bps > MAX_GAIN_BPS {
        MAX_GAIN_BPS
    } else {
        raw_bps
    }
}

/// Advances `current_bps` monotonically toward `target_bps` by at most `step_bps`,
/// guaranteeing overflow-free bounds strictly inside `0..=10_000`.
#[must_use]
pub const fn crossfade_stem_bps(current_bps: u16, target_bps: u16, step_bps: u16) -> u16 {
    let cur = clamp_gain_bps(current_bps);
    let tgt = clamp_gain_bps(target_bps);
    if cur < tgt {
        let next = cur.saturating_add(step_bps);
        if next > tgt { tgt } else { next }
    } else if cur > tgt {
        let next = cur.saturating_sub(step_bps);
        if next < tgt { tgt } else { next }
    } else {
        cur
    }
}

/// Crossfades all four weather stems simultaneously toward `target`.
#[must_use]
pub const fn crossfade_weather_mix(
    current: WeatherStemMixBps,
    target: WeatherStemMixBps,
    step_bps: u16,
) -> WeatherStemMixBps {
    WeatherStemMixBps {
        rain_bps: crossfade_stem_bps(current.rain_bps, target.rain_bps, step_bps),
        wind_bps: crossfade_stem_bps(current.wind_bps, target.wind_bps, step_bps),
        fog_bps: crossfade_stem_bps(current.fog_bps, target.fog_bps, step_bps),
        thunder_bps: crossfade_stem_bps(current.thunder_bps, target.thunder_bps, step_bps),
    }
}

/// Computes acoustic thunder arrival delay in milliseconds at `343 m/s`,
/// clamping `distance_m` to `[0, MAX_THUNDER_DISTANCE_M]`.
#[must_use]
pub const fn thunder_delay_ms(distance_m: u32) -> u32 {
    let clamped = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    (clamped * 1_000) / SPEED_OF_SOUND_M_PER_S
}

/// Attack/hold/release envelope controlling music/ambience ducking on thunder arrival.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThunderDuckEnvelope {
    pub attack_ms: u32,
    pub hold_ms: u32,
    pub release_ms: u32,
    /// Peak attenuation depth in basis points (clamped to `0..=MAX_DUCK_DEPTH_BPS`).
    pub depth_bps: u16,
}

impl Default for ThunderDuckEnvelope {
    fn default() -> Self {
        Self {
            attack_ms: 80,
            hold_ms: 350,
            release_ms: 900,
            depth_bps: 5_000,
        }
    }
}

/// Evaluates active thunder ducking attenuation (`0..=MAX_DUCK_DEPTH_BPS`) at
/// `elapsed_since_strike_ms` after the lightning flash for a strike `distance_m` away.
#[must_use]
pub const fn compute_thunder_duck_bps(
    elapsed_since_strike_ms: u32,
    distance_m: u32,
    env: ThunderDuckEnvelope,
) -> u16 {
    let arrival_ms = thunder_delay_ms(distance_m);
    if elapsed_since_strike_ms < arrival_ms {
        return 0;
    }
    let depth = if env.depth_bps > MAX_DUCK_DEPTH_BPS {
        MAX_DUCK_DEPTH_BPS
    } else {
        env.depth_bps
    };
    let t = elapsed_since_strike_ms - arrival_ms;

    if t < env.attack_ms {
        if env.attack_ms == 0 {
            return depth;
        }
        return (((depth as u64) * (t as u64)) / (env.attack_ms as u64)) as u16;
    }
    let hold_end = env.attack_ms.saturating_add(env.hold_ms);
    if t < hold_end {
        return depth;
    }
    let release_end = hold_end.saturating_add(env.release_ms);
    if t < release_end && env.release_ms > 0 {
        let remaining = release_end - t;
        return (((depth as u64) * (remaining as u64)) / (env.release_ms as u64)) as u16;
    }
    0
}

/// Applies ducking attenuation to a base bus gain while guaranteeing no clipping
/// and strict `0..=min(base, MAX_GAIN_BPS)` bounds.
#[must_use]
pub const fn apply_ducking_bps(base_gain_bps: u16, duck_bps: u16) -> u16 {
    let base = clamp_gain_bps(base_gain_bps);
    let duck = clamp_gain_bps(duck_bps);
    let keep = MAX_GAIN_BPS.saturating_sub(duck);
    (((base as u64) * (keep as u64)) / (MAX_GAIN_BPS as u64)) as u16
}

/// Spatial rendering output mode toggled by user audio settings.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum SpatialOutputMode {
    /// Headphone binaural HRTF processing with full ITD/ILD localization.
    #[default]
    HeadphonesBinauralHrtf,
    /// Stereo loudspeaker playback disabling binaural HRTF and widening imaging.
    StereoSpeakers,
}

/// Concrete spatial DSP routing parameters resolved from [`SpatialOutputMode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialMixPolicy {
    pub mode: SpatialOutputMode,
    pub hrtf_enabled: bool,
    pub crossfeed_bps: u16,
    pub stereo_width_bps: u16,
    pub distance_attenuation_enabled: bool,
}

/// Resolves deterministic spatial routing flags for headphone HRTF vs speakers.
#[must_use]
pub const fn resolve_spatial_output_mode(mode: SpatialOutputMode) -> SpatialMixPolicy {
    match mode {
        SpatialOutputMode::HeadphonesBinauralHrtf => SpatialMixPolicy {
            mode,
            hrtf_enabled: true,
            crossfeed_bps: 1_500,
            stereo_width_bps: 10_000,
            distance_attenuation_enabled: true,
        },
        SpatialOutputMode::StereoSpeakers => SpatialMixPolicy {
            mode,
            hrtf_enabled: false,
            crossfeed_bps: 0,
            stereo_width_bps: 8_500,
            distance_attenuation_enabled: true,
        },
    }
}

/// Licensing metadata for a voiced/ambient weather or narrator stem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherStemAsset {
    pub stem_id: String,
    pub kind: WeatherStemKind,
    pub source_kind: VoiceSourceKind,
    pub non_commercial_only: bool,
    pub fallback_narrator_uuid: Option<String>,
}

/// Resolved stem route emitted by [`route_weather_stem_for_profile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherStemRoute {
    pub active_stem_id: String,
    pub substituted_with_fallback: bool,
    pub commercial_safe: bool,
}

/// Pure boolean decision kernel shared between runtime routing and Kani proofs.
#[must_use]
pub const fn stem_requires_commercial_fallback(
    non_commercial_only: bool,
    is_wiki_clone: bool,
    is_commercial: bool,
) -> bool {
    is_commercial && (non_commercial_only || is_wiki_clone)
}

/// Fail-closed commercial gate for weather/voice stems.
///
/// Under [`DistributionProfile::Commercial`], any `non_commercial_only` stem or
/// [`VoiceSourceKind::WikiClonedVoice`] is unconditionally redirected to
/// [`CANONICAL_NARRATOR_FALLBACK_ID`].
#[must_use]
pub fn route_weather_stem_for_profile(
    asset: &WeatherStemAsset,
    profile: DistributionProfile,
) -> WeatherStemRoute {
    let is_wiki_clone = asset.source_kind == VoiceSourceKind::WikiClonedVoice;
    let is_commercial = profile == DistributionProfile::Commercial;
    if stem_requires_commercial_fallback(asset.non_commercial_only, is_wiki_clone, is_commercial) {
        return WeatherStemRoute {
            active_stem_id: CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
            substituted_with_fallback: true,
            commercial_safe: true,
        };
    }

    WeatherStemRoute {
        active_stem_id: asset.stem_id.clone(),
        substituted_with_fallback: false,
        commercial_safe: !asset.non_commercial_only && !is_wiki_clone,
    }
}

/// Snapshot produced by stepping the weather audio director.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherAudioSnapshot {
    pub stem_mix: WeatherStemMixBps,
    pub thunder_delay_ms: u32,
    pub duck_attenuation_bps: u16,
    pub effective_music_gain_bps: u16,
    pub effective_ambience_gain_bps: u16,
    pub spatial_policy: SpatialMixPolicy,
    pub digest_hex: String,
}

/// Input parameters for a single deterministic weather audio simulation step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherStepInput {
    pub current_mix: WeatherStemMixBps,
    pub target_mix: WeatherStemMixBps,
    pub crossfade_step_bps: u16,
    pub base_music_gain_bps: u16,
    pub base_ambience_gain_bps: u16,
    pub elapsed_since_strike_ms: Option<u32>,
    pub strike_distance_m: u32,
    pub duck_env: ThunderDuckEnvelope,
    pub spatial_mode: SpatialOutputMode,
}

/// Computes a deterministic weather audio snapshot for one simulation step.
#[must_use]
pub fn step_weather_audio_snapshot(input: &WeatherStepInput) -> WeatherAudioSnapshot {
    let stem_mix = crossfade_weather_mix(
        input.current_mix,
        input.target_mix,
        input.crossfade_step_bps,
    );
    let delay = thunder_delay_ms(input.strike_distance_m);
    let duck_bps = input.elapsed_since_strike_ms.map_or(0, |ms| {
        compute_thunder_duck_bps(ms, input.strike_distance_m, input.duck_env)
    });
    let effective_music_gain_bps = apply_ducking_bps(input.base_music_gain_bps, duck_bps);
    let effective_ambience_gain_bps = apply_ducking_bps(input.base_ambience_gain_bps, duck_bps / 2);
    let spatial_policy = resolve_spatial_output_mode(input.spatial_mode);

    let payload = format!(
        "{}:{}:{}:{}:{}:{}:{}:{}:{}",
        stem_mix.rain_bps,
        stem_mix.wind_bps,
        stem_mix.fog_bps,
        stem_mix.thunder_bps,
        delay,
        duck_bps,
        effective_music_gain_bps,
        effective_ambience_gain_bps,
        u8::from(spatial_policy.hrtf_enabled)
    );
    let digest_hex = format!("{:016x}", mix_weather_state_checksum64(payload.as_bytes()));

    WeatherAudioSnapshot {
        stem_mix,
        thunder_delay_ms: delay,
        duck_attenuation_bps: duck_bps,
        effective_music_gain_bps,
        effective_ambience_gain_bps,
        spatial_policy,
        digest_hex,
    }
}

/// Deterministic 64-bit state checksum (inline to avoid adding crate deps;
/// `ef-core` is not a direct dependency of `ef-audio-director`).
#[must_use]
const fn mix_weather_state_checksum64(bytes: &[u8]) -> u64 {
    let mut acc: u64 = 0x517c_c1b7_2722_0a95;
    let mut i = 0usize;
    while i < bytes.len() {
        acc = acc.rotate_left(7) ^ (bytes[i] as u64);
        acc = acc.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        i += 1;
    }
    acc
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): stem crossfade and ducking gains are ALWAYS
    /// clamped inside `0..=10_000` bps and never overflow or exceed base gain.
    #[kani::proof]
    fn prove_stem_crossfade_gains_bounded_no_overflow() {
        let current_bps: u16 = kani::any();
        let target_bps: u16 = kani::any();
        let step_bps: u16 = kani::any();
        let base_gain_bps: u16 = kani::any();
        let duck_bps: u16 = kani::any();

        let next = crossfade_stem_bps(current_bps, target_bps, step_bps);
        assert!(next <= MAX_GAIN_BPS);

        let cur_clamped = clamp_gain_bps(current_bps);
        let tgt_clamped = clamp_gain_bps(target_bps);
        if cur_clamped <= tgt_clamped {
            assert!(next >= cur_clamped && next <= tgt_clamped);
        } else {
            assert!(next <= cur_clamped && next >= tgt_clamped);
        }

        let ducked = apply_ducking_bps(base_gain_bps, duck_bps);
        assert!(ducked <= MAX_GAIN_BPS);
        assert!(ducked <= clamp_gain_bps(base_gain_bps));
    }

    /// Harness 2 (zero-escape): under `DistributionProfile::Commercial`, a
    /// `non_commercial_only` or wiki-cloned stem ALWAYS routes to fallback.
    #[kani::proof]
    fn prove_commercial_fallback_never_selects_non_commercial_stem() {
        let non_commercial_only: bool = kani::any();
        let is_wiki_clone: bool = kani::any();
        let is_commercial: bool = kani::any();

        let must_substitute =
            stem_requires_commercial_fallback(non_commercial_only, is_wiki_clone, is_commercial);

        if is_commercial && (non_commercial_only || is_wiki_clone) {
            assert!(must_substitute);
        }
        if !is_commercial {
            assert!(!must_substitute);
        }
    }
}
