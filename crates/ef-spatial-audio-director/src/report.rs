//! Deterministic spatial audio director report, invariant verifier, and JSON showcase exports.

use ef_audio_director::{
    CANONICAL_NARRATOR_FALLBACK_ID, CommercialAudioGateReport, DEFAULT_DUCK_ATTENUATION_DB,
    DistributionProfile, MusicCueEvent, WorldAlbum, db_to_linear,
};
use ef_audio_playback_bridge::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, HsrAudioManifestBundle, fnv1a_bytes,
    parse_and_verify_wav_header,
};
use ef_voice_cast_bridge::ResolvedVoiceCue;
use serde::{Deserialize, Serialize};

use crate::error::SpatialAudioError;
use crate::mixer::{SpatialCueTrace, SpatialMixMetrics, SpatialMixerConfig, render_spatial_mix};
use crate::pan::SpeakerLayout;

/// Named invariant outcome recorded inside [`SpatialAudioDirectorReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpatialInvariantCheck {
    /// Stable snake-case check identifier.
    pub name: String,
    /// `true` when the invariant held.
    pub passed: bool,
    /// Human-readable measurement detail.
    pub detail: String,
}

/// Complete deterministic verification report emitted by `ef-spatial-audio-director`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialAudioDirectorReport {
    /// Origin label of the loaded manifest bundle.
    pub bundle_source: String,
    /// Distribution profile enforced during voice gating.
    pub distribution_profile: DistributionProfile,
    /// Active HOYO-MiX world album.
    pub world_album: WorldAlbum,
    /// Boss encounter transition identifier mixed in this report.
    pub boss_id: String,
    /// Configured surround speaker layout.
    pub speaker_layout: SpeakerLayout,
    /// Boss Phase 1 -> Phase 2 crossfade start timestamp (ms).
    pub phase_transition_marker_ms: u64,
    /// Crossfade duration in milliseconds.
    pub crossfade_duration_ms: u32,
    /// Minimum squared equal-power sum across Phase 1 -> Phase 2 crossfade.
    pub crossfade_power_min: f32,
    /// Maximum squared equal-power sum across Phase 1 -> Phase 2 crossfade.
    pub crossfade_power_max: f32,
    /// Minimum linear ducking gain on music bus (`≈ 0.5012` at `-6 dB`).
    pub ducking_gain_min: f32,
    /// Maximum linear ducking gain on music bus (`1.0` when idle).
    pub ducking_gain_max: f32,
    /// Deepest decibel attenuation applied to music bus.
    pub ducking_db_min: f32,
    /// Adaptive music cue events emitted by `CombatMusicDirector`.
    pub music_events: Vec<MusicCueEvent>,
    /// Per-cue voice resolution and 3D panning traces.
    pub cue_traces: Vec<SpatialCueTrace>,
    /// Count of cloned voices rerouted to `Aha · Calibre narrator` fallback.
    pub fallback_count: usize,
    /// Per-speaker voice resolutions after licensing enforcement.
    pub voice_resolutions: Vec<ResolvedVoiceCue>,
    /// Aggregate commercial/non-commercial audit report.
    pub commercial_gate_report: CommercialAudioGateReport,
    /// Encoded stereo RIFF/WAV byte length.
    pub stereo_wav_byte_count: usize,
    /// Stereo WAV sample rate in Hertz.
    pub stereo_wav_sample_rate_hz: u32,
    /// Deterministic 64-bit FNV-1a checksum of stereo WAV bytes.
    pub stereo_wav_fnv1a_checksum: u64,
    /// Deterministic 64-bit FNV-1a checksum of 5.1 surround `f32` PCM payload.
    pub surround_fnv1a_checksum: u64,
    /// Envelope, peak, limiter, RMS, and Doppler-free metrics.
    pub metrics: SpatialMixMetrics,
    /// Combined deterministic 64-bit FNV-1a digest of the spatial report.
    pub spatial_digest: u64,
    /// `true` iff every spatial verification invariant passed.
    pub all_invariants_passed: bool,
    /// Individual invariant verification details.
    pub invariant_checks: Vec<SpatialInvariantCheck>,
}

/// Builds a complete verified [`SpatialAudioDirectorReport`] for `bundle`, `boss_id`, and `config`.
pub fn build_spatial_audio_report(
    bundle: &HsrAudioManifestBundle,
    boss_id: &str,
    config: &SpatialMixerConfig,
) -> Result<SpatialAudioDirectorReport, SpatialAudioError> {
    let rendered = render_spatial_mix(bundle, boss_id, config)?;
    let wav_header = parse_and_verify_wav_header(&rendered.stereo_wav_bytes)?;

    let expected_duck = db_to_linear(DEFAULT_DUCK_ATTENUATION_DB);
    let duck_ok = (rendered.metrics.ducking_gain_min - expected_duck).abs() < 0.015
        && (rendered.metrics.ducking_gain_max - 1.0).abs() < 0.005;
    let crossfade_ok = rendered.metrics.crossfade_power_min >= 0.999
        && rendered.metrics.crossfade_power_max <= 1.001;
    let doppler_ok = rendered.metrics.doppler_max_deviation == 0.0
        && rendered.cue_traces.iter().all(|t| {
            t.start_pan.doppler_shift_ratio == 1.0 && t.end_pan.doppler_shift_ratio == 1.0
        });
    let hygiene_ok = rendered.metrics.stereo_clipped_samples == 0
        && rendered.metrics.surround_clipped_samples == 0
        && rendered.metrics.nan_or_inf_samples == 0
        && rendered.metrics.stereo_peak_amplitude <= config.limiter_ceiling
        && rendered.metrics.surround_peak_amplitude <= config.limiter_ceiling;
    let wav_ok = wav_header.audio_format == 1
        && wav_header.channels == DEFAULT_CHANNELS
        && wav_header.bits_per_sample == DEFAULT_BITS_PER_SAMPLE
        && wav_header.sample_rate_hz == config.sample_rate_hz;
    let gate_ok = rendered.commercial_gate_report.passed
        && (config.distribution_profile != DistributionProfile::Commercial
            || rendered.voice_resolutions.iter().all(|r| {
                !r.non_commercial_only
                    || (r.fallback_applied
                        && r.resolved_profile_id == CANONICAL_NARRATOR_FALLBACK_ID)
            }));
    let surround_energy_ok = rendered.cue_traces.iter().all(|trace| {
        let p_start: f32 = trace.start_pan.surround_gains.iter().map(|g| g * g).sum();
        let p_end: f32 = trace.end_pan.surround_gains.iter().map(|g| g * g).sum();
        (p_start - 1.0).abs() < 0.002 && (p_end - 1.0).abs() < 0.002
    });

    let invariant_checks = vec![
        SpatialInvariantCheck {
            name: "equal_power_crossfade".to_owned(),
            passed: crossfade_ok,
            detail: format!(
                "power_sum in [{:.6}, {:.6}]",
                rendered.metrics.crossfade_power_min, rendered.metrics.crossfade_power_max
            ),
        },
        SpatialInvariantCheck {
            name: "dialogue_ducking_minus_6db".to_owned(),
            passed: duck_ok,
            detail: format!(
                "gain in [{:.4}, {:.4}] (min {:.2} dB, expected {:.4})",
                rendered.metrics.ducking_gain_min,
                rendered.metrics.ducking_gain_max,
                rendered.metrics.ducking_db_min,
                expected_duck
            ),
        },
        SpatialInvariantCheck {
            name: "doppler_free_stage3d".to_owned(),
            passed: doppler_ok,
            detail: format!(
                "max_doppler_deviation={:.6}",
                rendered.metrics.doppler_max_deviation
            ),
        },
        SpatialInvariantCheck {
            name: "surround_vbap_energy_normalized".to_owned(),
            passed: surround_energy_ok,
            detail: format!(
                "verified {} cue trace(s) across 5.1 horizontal ring",
                rendered.cue_traces.len()
            ),
        },
        SpatialInvariantCheck {
            name: "zero_clipping_and_nan".to_owned(),
            passed: hygiene_ok,
            detail: format!(
                "stereo_peak={:.4}, surround_peak={:.4}, clipped=({}, {}), non_finite={}",
                rendered.metrics.stereo_peak_amplitude,
                rendered.metrics.surround_peak_amplitude,
                rendered.metrics.stereo_clipped_samples,
                rendered.metrics.surround_clipped_samples,
                rendered.metrics.nan_or_inf_samples
            ),
        },
        SpatialInvariantCheck {
            name: "stereo_wav_header_valid".to_owned(),
            passed: wav_ok,
            detail: format!(
                "{} bytes, {} Hz, {} ch, {}-bit PCM",
                rendered.stereo_wav_bytes.len(),
                wav_header.sample_rate_hz,
                wav_header.channels,
                wav_header.bits_per_sample
            ),
        },
        SpatialInvariantCheck {
            name: "voice_gate_fail_closed".to_owned(),
            passed: gate_ok,
            detail: format!(
                "profile={:?}, fallbacks={}, blocked={}",
                config.distribution_profile,
                rendered.fallback_count,
                rendered.commercial_gate_report.blocked_assets.len()
            ),
        },
    ];
    let all_invariants_passed = invariant_checks.iter().all(|c| c.passed);

    let digest_input = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        bundle.source_label,
        boss_id,
        rendered.fallback_count,
        rendered.stereo_wav_bytes.len(),
        rendered.stereo_wav_fnv1a_checksum,
        rendered.surround_fnv1a_checksum,
        rendered.cue_traces.len(),
        all_invariants_passed
    );
    let spatial_digest = fnv1a_bytes(digest_input.as_bytes());

    Ok(SpatialAudioDirectorReport {
        bundle_source: bundle.source_label.clone(),
        distribution_profile: config.distribution_profile,
        world_album: config.world_album,
        boss_id: boss_id.to_owned(),
        speaker_layout: config.layout,
        phase_transition_marker_ms: u64::from(config.phase_transition_ms),
        crossfade_duration_ms: config.crossfade_duration_ms,
        crossfade_power_min: rendered.metrics.crossfade_power_min,
        crossfade_power_max: rendered.metrics.crossfade_power_max,
        ducking_gain_min: rendered.metrics.ducking_gain_min,
        ducking_gain_max: rendered.metrics.ducking_gain_max,
        ducking_db_min: rendered.metrics.ducking_db_min,
        music_events: rendered.music_events,
        cue_traces: rendered.cue_traces,
        fallback_count: rendered.fallback_count,
        voice_resolutions: rendered.voice_resolutions,
        commercial_gate_report: rendered.commercial_gate_report,
        stereo_wav_byte_count: rendered.stereo_wav_bytes.len(),
        stereo_wav_sample_rate_hz: wav_header.sample_rate_hz,
        stereo_wav_fnv1a_checksum: rendered.stereo_wav_fnv1a_checksum,
        surround_fnv1a_checksum: rendered.surround_fnv1a_checksum,
        metrics: rendered.metrics,
        spatial_digest,
        all_invariants_passed,
        invariant_checks,
    })
}

/// Runs the deterministic self-contained spatial audio director showcase under
/// [`DistributionProfile::Commercial`], bridging HOYO-MiX boss-phase stems, Stage3D
/// coordinates, `-6.0 dB` voice ducking, VBAP 5.1 surround + stereo WAV, and fail-closed
/// `Aha · Calibre narrator` fallback.
///
/// # Panics
/// Never panics for the embedded deterministic showcase bundle.
#[must_use]
pub fn run_spatial_audio_director_showcase() -> SpatialAudioDirectorReport {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config =
        SpatialMixerConfig::showcase_default(bundle.world_album, DistributionProfile::Commercial);
    build_spatial_audio_report(&bundle, "doomsday_beast", &config)
        .expect("embedded spatial audio director showcase must succeed")
}

/// Serializes [`run_spatial_audio_director_showcase`] as pretty deterministic JSON.
///
/// # Panics
/// Never panics for the valid serializable showcase report.
#[must_use]
pub fn run_spatial_audio_director_showcase_json() -> String {
    serde_json::to_string_pretty(&run_spatial_audio_director_showcase())
        .expect("SpatialAudioDirectorReport must serialize to JSON")
}
