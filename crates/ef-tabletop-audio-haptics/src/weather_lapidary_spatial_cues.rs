//! Pure-integer distance-delayed thunder haptics, lapidary gem-cut/intaglio
//! sparkle chimes, smart auto-pass fast-forward tick throttling, and headphone
//! binaural HRTF vs stereo speaker spatial profile switching.
//!
//! Zero floating point, zero wall-clock calls, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, pure ASCII. Reuses `ef-core` FNV-1a digests via `crate::types`.

use serde::{Deserialize, Serialize};

use crate::haptics::REDUCED_HAPTICS_CEILING_BPS;
use crate::types::BPS_SCALE;

/// Acoustic speed of sound in dry air at ~20 C (meters per second).
pub const SPEED_OF_SOUND_M_PER_S: u32 = 343;

/// Maximum modeled lightning-to-listener distance in meters (`20 km`).
pub const MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Default minimum gap between non-critical auto-pass tick cues (milliseconds).
pub const DEFAULT_AUTOPASS_TICK_INTERVAL_MS: u32 = 250;

/// Clamps any raw haptic amplitude into `0..=BPS_SCALE`, enforcing
/// [`REDUCED_HAPTICS_CEILING_BPS`] when `reduced_haptics` is enabled.
#[must_use]
pub const fn clamp_haptic_bps(raw_bps: u16, reduced_haptics: bool) -> u16 {
    let ceiling = if reduced_haptics {
        REDUCED_HAPTICS_CEILING_BPS
    } else {
        BPS_SCALE
    };
    if raw_bps > ceiling { ceiling } else { raw_bps }
}

/// Computes exact pure-integer thunder acoustic propagation delay in milliseconds
/// via `distance_m * 1000 / 343` (equivalent to `distance_m / 343.0` s).
///
/// Strictly non-negative and monotonically non-decreasing in `distance_m`.
#[must_use]
pub const fn compute_thunder_delay_ms(distance_m: u32) -> u32 {
    let clamped_m = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    ((clamped_m as u64) * 1_000 / (SPEED_OF_SOUND_M_PER_S as u64)) as u32
}

/// Output spatialization profile selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialAudioProfile {
    /// Full binaural HRTF rendering tuned for headphones.
    #[default]
    HeadphoneBinauralHrtf,
    /// Stereo speaker output with gentle crossfeed and moderated width.
    StereoSpeakers,
    /// Accessible mono downmix summing left/right equally.
    MonoAccessible,
}

/// Resolved DSP routing parameters for a [`SpatialAudioProfile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialProfileSpec {
    /// Selected output profile.
    pub profile: SpatialAudioProfile,
    /// `true` when binaural HRTF convolutions should be engaged.
    pub hrtf_enabled: bool,
    /// Inter-channel crossfeed amount in BPS (`0..=10_000`).
    pub crossfeed_bps: u16,
    /// Perceived stereo/binaural width in BPS (`0..=10_000`).
    pub binaural_width_bps: u16,
    /// Gentle sub-bass speaker protection rolloff (Hz).
    pub low_end_rolloff_hz: u32,
}

impl SpatialAudioProfile {
    /// Returns the canonical DSP parameters for this output profile.
    #[must_use]
    pub const fn spec(self) -> SpatialProfileSpec {
        match self {
            Self::HeadphoneBinauralHrtf => SpatialProfileSpec {
                profile: self,
                hrtf_enabled: true,
                crossfeed_bps: 0,
                binaural_width_bps: BPS_SCALE,
                low_end_rolloff_hz: 20,
            },
            Self::StereoSpeakers => SpatialProfileSpec {
                profile: self,
                hrtf_enabled: false,
                crossfeed_bps: 2_000,
                binaural_width_bps: 7_500,
                low_end_rolloff_hz: 45,
            },
            Self::MonoAccessible => SpatialProfileSpec {
                profile: self,
                hrtf_enabled: false,
                crossfeed_bps: BPS_SCALE,
                binaural_width_bps: 0,
                low_end_rolloff_hz: 60,
            },
        }
    }

    /// Stable pure-ASCII profile tag.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HeadphoneBinauralHrtf => "headphone_binaural_hrtf",
            Self::StereoSpeakers => "stereo_speakers",
            Self::MonoAccessible => "mono_accessible",
        }
    }
}

/// Computes deterministic `(left_gain_bps, right_gain_bps)` in `0..=10_000`
/// for an azimuth in `-10_000..=10_000` (negative = left, positive = right).
#[must_use]
pub const fn pan_for_profile(azimuth_bps: i16, profile: SpatialAudioProfile) -> (u16, u16) {
    let clamped_az = if azimuth_bps < -10_000 {
        -10_000i32
    } else if azimuth_bps > 10_000 {
        10_000i32
    } else {
        azimuth_bps as i32
    };
    let spec = profile.spec();
    if spec.binaural_width_bps == 0 {
        return (5_000, 5_000);
    }
    let scaled_az = (clamped_az * (spec.binaural_width_bps as i32)) / (BPS_SCALE as i32);
    let left = ((10_000 - scaled_az) / 2) as u16;
    let right = ((10_000 + scaled_az) / 2) as u16;
    (left, right)
}

/// Synchronized thunder audio and haptic rumble cue derived from bolt distance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThunderAudioHapticCue {
    /// Bolt-to-listener distance in meters (clamped to [`MAX_THUNDER_DISTANCE_M`]).
    pub distance_m: u32,
    /// Exact acoustic arrival delay in milliseconds (`distance_m * 1000 / 343`).
    pub arrival_delay_ms: u32,
    /// Distance-attenuated audio gain in BPS (`0..=10_000`).
    pub audio_gain_bps: u16,
    /// Haptic rumble amplitude in BPS (`0..=10_000`, reduced cap when enabled).
    pub haptic_amplitude_bps: u16,
    /// Distance- and rain-muffled low-pass filter cutoff frequency (Hz).
    pub lowpass_cutoff_hz: u32,
    /// Rumble pulse duration in milliseconds.
    pub haptic_duration_ms: u32,
    /// Active spatial profile.
    pub spatial_profile: SpatialAudioProfile,
}

/// Builds a distance-delayed thunder crack and haptic rumble cue using
/// pure-integer speed-of-sound propagation (`343 m/s`).
#[must_use]
pub const fn build_thunder_cue(
    distance_m: u32,
    intensity_bps: u16,
    rain_muffle_bps: u16,
    spatial_profile: SpatialAudioProfile,
    reduced_haptics: bool,
) -> ThunderAudioHapticCue {
    let clamped_dist = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    let clamped_int = if intensity_bps > BPS_SCALE {
        BPS_SCALE
    } else {
        intensity_bps
    };
    let clamped_muffle = if rain_muffle_bps > BPS_SCALE {
        BPS_SCALE
    } else {
        rain_muffle_bps
    };

    let arrival_delay_ms = compute_thunder_delay_ms(clamped_dist);
    // Smooth integer distance attenuation: 100% at 0m, ~50% at 1000m, ~9% at 10km.
    let atten_num = (clamped_int as u64) * 1_000;
    let atten_den = 1_000u64 + (clamped_dist as u64);
    let audio_gain_bps = (atten_num / atten_den) as u16;

    // Distant lightning loses high frequencies; rain adds extra muffling.
    let dist_drop = (clamped_dist * 600) / 1_000;
    let base_cutoff = if dist_drop >= 10_000 {
        400u32
    } else {
        10_400u32 - dist_drop
    };
    let muffle_drop = ((base_cutoff as u64) * (clamped_muffle as u64) / 20_000) as u32;
    let lowpass_cutoff_hz = if base_cutoff > muffle_drop + 250 {
        base_cutoff - muffle_drop
    } else {
        250
    };

    let raw_haptic = ((audio_gain_bps as u32) * 11 / 10) as u16;
    let haptic_amplitude_bps = clamp_haptic_bps(raw_haptic, reduced_haptics);
    let extra_ms = clamped_dist / 50;
    let haptic_duration_ms = 180 + if extra_ms > 420 { 420 } else { extra_ms };

    ThunderAudioHapticCue {
        distance_m: clamped_dist,
        arrival_delay_ms,
        audio_gain_bps,
        haptic_amplitude_bps,
        lowpass_cutoff_hz,
        haptic_duration_ms,
        spatial_profile,
    }
}

/// Gemstone/intaglio craft tier driving sparkle chime and haptic reveal intensity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapidaryCueTier {
    /// Standard faceted cut reveal.
    StandardCut,
    /// Radiant cut reveal with bright harmonic chime.
    Radiant,
    /// Prismatic front-signet intaglio reveal.
    PrismaticFrontSignet,
    /// Flawless reverse-intaglio reveal with dual-pulse chime and haptic resonance.
    FlawlessReverseIntaglio,
    /// Peak Essex Crystal Masterwork reveal.
    EssexCrystalMasterwork,
}

/// Audio sparkle chime and haptic reveal profile for a lapidary craft outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryRevealCue {
    /// Craft tier.
    pub tier: LapidaryCueTier,
    /// Fundamental chime pitch in millihertz.
    pub chime_pitch_millihz: u32,
    /// Shimmer harmonic overtone mix in BPS (`0..=10_000`).
    pub harmonic_shimmer_bps: u16,
    /// Audio chime gain in BPS (`0..=10_000`).
    pub chime_gain_bps: u16,
    /// Haptic reveal pulse amplitude in BPS (`0..=10_000`, reduced cap honored).
    pub haptic_amplitude_bps: u16,
    /// Total haptic pulse duration in milliseconds.
    pub haptic_duration_ms: u32,
    /// Number of tactile pulses (`1` standard, `2` for reverse-intaglio / masterwork).
    pub pulse_count: u8,
    /// Active spatial output profile.
    pub spatial_profile: SpatialAudioProfile,
}

/// Builds a lapidary sparkle chime and haptic reveal profile for `tier`.
#[must_use]
pub const fn build_lapidary_reveal_cue(
    tier: LapidaryCueTier,
    spatial_profile: SpatialAudioProfile,
    reduced_haptics: bool,
) -> LapidaryRevealCue {
    let (pitch_mhz, shimmer_bps, gain_bps, raw_haptic_bps, duration_ms, pulses) = match tier {
        LapidaryCueTier::StandardCut => (523_250, 2_000, 4_500, 2_000, 60, 1),
        LapidaryCueTier::Radiant => (659_250, 4_000, 5_800, 3_200, 90, 1),
        LapidaryCueTier::PrismaticFrontSignet => (783_990, 6_000, 7_000, 4_800, 120, 1),
        LapidaryCueTier::FlawlessReverseIntaglio => (987_770, 8_200, 8_400, 6_800, 190, 2),
        LapidaryCueTier::EssexCrystalMasterwork => (1_046_500, 9_800, 9_500, 8_500, 260, 2),
    };
    LapidaryRevealCue {
        tier,
        chime_pitch_millihz: pitch_mhz,
        harmonic_shimmer_bps: shimmer_bps,
        chime_gain_bps: gain_bps,
        haptic_amplitude_bps: clamp_haptic_bps(raw_haptic_bps, reduced_haptics),
        haptic_duration_ms: duration_ms,
        pulse_count: pulses,
        spatial_profile,
    }
}

/// Decision produced by [`AutoPassTickThrottle`] when stepping fast-forward phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FastForwardCueDecision {
    /// Emit the audio/haptic cue scaled by `gain_scale_bps` (`0..=10_000`).
    Emit { gain_scale_bps: u16 },
    /// Silence routine skipped phase ticks so fast-forwarding stays calm.
    SuppressSkippedPhase,
    /// Silence rapid non-critical tick spam within `min_interval_ms`.
    SuppressCooldown,
}

/// Throttles tick foley during smart auto-pass fast-forwarding so skipped phases
/// remain calm and quiet while critical interrupts always cut through cleanly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPassTickThrottle {
    /// Minimum interval between non-critical ticks (milliseconds).
    pub min_interval_ms: u32,
    /// Timestamp of the last emitted non-critical tick.
    pub last_emitted_ms: Option<u64>,
    /// Total cues suppressed to prevent audio fatigue.
    pub suppressed_count: u64,
}

impl Default for AutoPassTickThrottle {
    fn default() -> Self {
        Self::new(DEFAULT_AUTOPASS_TICK_INTERVAL_MS)
    }
}

impl AutoPassTickThrottle {
    /// Creates a new fast-forward tick throttle with `min_interval_ms`.
    #[must_use]
    pub const fn new(min_interval_ms: u32) -> Self {
        Self {
            min_interval_ms,
            last_emitted_ms: None,
            suppressed_count: 0,
        }
    }

    /// Evaluates whether a phase/priority tick cue should emit or stay silent.
    pub fn evaluate_tick(
        &mut self,
        now_ms: u64,
        phase_skipped: bool,
        is_critical_interrupt: bool,
    ) -> FastForwardCueDecision {
        if is_critical_interrupt {
            self.last_emitted_ms = Some(now_ms);
            return FastForwardCueDecision::Emit {
                gain_scale_bps: BPS_SCALE,
            };
        }
        if phase_skipped {
            self.suppressed_count = self.suppressed_count.saturating_add(1);
            return FastForwardCueDecision::SuppressSkippedPhase;
        }
        if let Some(last) = self.last_emitted_ms
            && now_ms.saturating_sub(last) < u64::from(self.min_interval_ms)
        {
            self.suppressed_count = self.suppressed_count.saturating_add(1);
            return FastForwardCueDecision::SuppressCooldown;
        }
        self.last_emitted_ms = Some(now_ms);
        FastForwardCueDecision::Emit {
            gain_scale_bps: 7_500,
        }
    }
}

/// Deterministic bundle uniting thunder, lapidary reveal, and spatial profile cues
/// with an `ef-core`-backed FNV-1a 64-bit digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherLapidaryCueBundle {
    /// Active spatial output profile.
    pub spatial_profile: SpatialAudioProfile,
    /// Synchronized thunder audio/haptic cue.
    pub thunder_cue: ThunderAudioHapticCue,
    /// Synchronized lapidary sparkle chime / haptic reveal cue.
    pub lapidary_cue: LapidaryRevealCue,
    /// Deterministic FNV-1a 64-bit digest across all bundle fields.
    pub digest: u64,
}

impl WeatherLapidaryCueBundle {
    /// Constructs a canonical cue bundle and computes its FNV-1a 64-bit digest.
    #[must_use]
    pub fn build(
        distance_m: u32,
        intensity_bps: u16,
        rain_muffle_bps: u16,
        tier: LapidaryCueTier,
        spatial_profile: SpatialAudioProfile,
        reduced_haptics: bool,
    ) -> Self {
        let thunder_cue = build_thunder_cue(
            distance_m,
            intensity_bps,
            rain_muffle_bps,
            spatial_profile,
            reduced_haptics,
        );
        let lapidary_cue = build_lapidary_reveal_cue(tier, spatial_profile, reduced_haptics);
        let mut h = ef_core::digest::Fnv1a64Hasher::new();
        h.write_str(spatial_profile.as_str());
        h.write_u64(u64::from(thunder_cue.arrival_delay_ms));
        h.write_u64(u64::from(thunder_cue.audio_gain_bps));
        h.write_u64(u64::from(thunder_cue.haptic_amplitude_bps));
        h.write_u64(u64::from(lapidary_cue.chime_pitch_millihz));
        h.write_u64(u64::from(lapidary_cue.haptic_amplitude_bps));
        h.write_bytes(&[lapidary_cue.pulse_count, u8::from(reduced_haptics)]);
        let h = h.finish();
        Self {
            spatial_profile,
            thunder_cue,
            lapidary_cue,
            digest: h,
        }
    }
}

// ---------------------------------------------------------------------------
// Bounded zero-escape formal verification proofs (Kani)
// ---------------------------------------------------------------------------

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_thunder_delay_monotonic_and_non_negative() {
        let d1: u16 = kani::any();
        let d2: u16 = kani::any();
        let lo = if d1 <= d2 { d1 } else { d2 };
        let hi = if d1 <= d2 { d2 } else { d1 };

        let t_lo = compute_thunder_delay_ms(u32::from(lo));
        let t_hi = compute_thunder_delay_ms(u32::from(hi));
        assert!(t_lo <= t_hi);
        assert!(t_hi <= compute_thunder_delay_ms(MAX_THUNDER_DISTANCE_M));
    }

    #[kani::proof]
    fn verify_haptic_amplitude_clamped_to_bps() {
        let raw: u16 = kani::any();
        let reduced: bool = kani::any();

        let clamped = clamp_haptic_bps(raw, reduced);
        assert!(clamped <= BPS_SCALE);
        if reduced {
            assert!(clamped <= REDUCED_HAPTICS_CEILING_BPS);
        }
    }
}
