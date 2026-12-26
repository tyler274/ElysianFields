//! Deterministic playback timeline report, invariant verifier, and JSON showcase exports.

use ef_audio_director::{
    CommercialAudioGateReport, DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile, MusicCueEvent,
    WorldAlbum, db_to_linear,
};
use ef_stage3d_theater_player::{PlaybackSpeedMode, Stage3dTheaterPlayer};
use ef_voice_cast_bridge::ResolvedVoiceCue;
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;
use crate::gate::enforce_voice_gate;
use crate::manifest::{BossTransitionMode, HsrAudioManifestBundle, PronunciationEntry};
use crate::mixer::{
    DEFAULT_BITS_PER_SAMPLE, DEFAULT_CHANNELS, MixerRenderConfig, fnv1a_bytes,
    parse_and_verify_wav_header, render_boss_phase_mix,
};

/// Single entry in the exported stem timeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StemTimelineEntry {
    /// Soundtrack reference identifier (e.g. `"ost:crises"`).
    pub stem_id: String,
    /// One-based boss phase index.
    pub phase: u32,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u64,
    /// Exclusive end timestamp in milliseconds.
    pub end_ms: u64,
    /// Transition mode entering this stem.
    pub transition_mode: BossTransitionMode,
    /// Target dialogue ducking attenuation in decibels.
    pub duck_db: f32,
}

/// Named invariant outcome recorded inside [`AudioPlaybackReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvariantCheck {
    /// Stable snake-case check identifier.
    pub name: String,
    /// `true` when the invariant held.
    pub passed: bool,
    /// Human-readable measurement detail.
    pub detail: String,
}

/// Complete deterministic verification artifact exported by the audio playback bridge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioPlaybackReport {
    /// Origin label of the loaded manifest bundle.
    pub bundle_source: String,
    /// Distribution profile enforced during voice gating.
    pub distribution_profile: DistributionProfile,
    /// Active soundtrack world album.
    pub world_album: WorldAlbum,
    /// Compiled Stage3D act identifier.
    pub act_id: String,
    /// Boss transition ID mixed for this report.
    pub boss_id: String,
    /// Ordered HOYO-MiX stem windows spanning the mix.
    pub stem_timeline: Vec<StemTimelineEntry>,
    /// Ordered music director cue events emitted across Phase 1 -> Phase 2.
    pub music_events: Vec<MusicCueEvent>,
    /// Minimum linear music gain observed during dialogue ducking (`≈ 0.5012` at `-6 dB`).
    pub ducking_gain_min: f32,
    /// Maximum linear music gain observed outside dialogue ducking (`1.0`).
    pub ducking_gain_max: f32,
    /// Deepest decibel attenuation applied to the music bus (`-6.0`).
    pub ducking_db_min: f32,
    /// Timestamp where Boss Phase 1 -> Phase 2 transition starts.
    pub phase_transition_marker_ms: u64,
    /// Duration of the equal-power Phase 1 -> Phase 2 crossfade in milliseconds.
    pub crossfade_duration_ms: u32,
    /// Minimum squared equal-power sum observed across the crossfade (`≈ 1.0`).
    pub crossfade_power_min: f32,
    /// Maximum squared equal-power sum observed across the crossfade (`≈ 1.0`).
    pub crossfade_power_max: f32,
    /// Count of cloned voices rerouted to `Aha · Calibre narrator` fallback.
    pub fallback_count: usize,
    /// Per-speaker voice resolutions after licensing enforcement.
    pub voice_resolutions: Vec<ResolvedVoiceCue>,
    /// Aggregate licensing gate audit report from `ef-audio-director`.
    pub commercial_gate_report: CommercialAudioGateReport,
    /// Pronunciation entries verified for key act terms.
    pub pronunciation_lookups: Vec<PronunciationEntry>,
    /// Total encoded RIFF/WAV byte length.
    pub wav_byte_count: usize,
    /// WAV sample rate in Hertz.
    pub wav_sample_rate_hz: u32,
    /// WAV channel count.
    pub wav_channels: u16,
    /// WAV bit depth.
    pub wav_bits_per_sample: u16,
    /// Total stereo sample frames encoded.
    pub wav_frame_count: usize,
    /// Deterministic 64-bit FNV-1a checksum over the encoded WAV bytes.
    pub wav_fnv1a_checksum: u64,
    /// Peak absolute amplitude across the mix after soft-knee limiting.
    pub peak_amplitude: f32,
    /// Count of clipped samples (`0` required).
    pub clipped_samples: usize,
    /// Count of non-finite samples (`0` required).
    pub nan_or_inf_samples: usize,
    /// Deterministic 64-bit FNV-1a digest combining timeline, voice gate, and WAV checksum.
    pub timeline_digest: u64,
    /// `true` iff every verification invariant passed.
    pub all_invariants_passed: bool,
    /// Individual invariant verification details.
    pub invariant_checks: Vec<InvariantCheck>,
}

/// Executes the full offline playback bridge pipeline for `bundle`, `boss_id`, and `profile`.
pub fn build_audio_playback_report(
    bundle: &HsrAudioManifestBundle,
    boss_id: &str,
    profile: DistributionProfile,
    mixer_config: &MixerRenderConfig,
) -> Result<AudioPlaybackReport, AudioPlaybackError> {
    let boss = bundle.boss_transition(boss_id)?;
    let cast_vec: Vec<_> = bundle.cast.values().cloned().collect();
    let gate_outcome = enforce_voice_gate(&cast_vec, profile)?;

    let player = Stage3dTheaterPlayer::with_manifest(
        bundle.to_offline_voice_manifest(),
        bundle.to_pronunciation_lexicon(),
        PlaybackSpeedMode::Normal1x,
        profile,
        1,
    );
    let compiled_act = player.compile_act(&bundle.default_act, bundle.world_album)?;

    let mix = render_boss_phase_mix(mixer_config)?;
    let wav_header = parse_and_verify_wav_header(&mix.wav_bytes)?;

    let phase1 = boss.phases.first();
    let phase2 = boss.phases.get(1);
    let transition_ms = u64::from(mixer_config.phase_transition_ms);
    let crossfade_end_ms = transition_ms + u64::from(mixer_config.crossfade_duration_ms);
    let total_ms = u64::from(mixer_config.total_duration_ms);

    let mut stem_timeline = Vec::new();
    if let Some(p1) = phase1 {
        stem_timeline.push(StemTimelineEntry {
            stem_id: p1.track_id.clone(),
            phase: p1.phase,
            start_ms: 0,
            end_ms: crossfade_end_ms.min(total_ms),
            transition_mode: p1.transition_mode,
            duck_db: p1.duck_db,
        });
    }
    if let Some(p2) = phase2 {
        stem_timeline.push(StemTimelineEntry {
            stem_id: p2.track_id.clone(),
            phase: p2.phase,
            start_ms: transition_ms,
            end_ms: total_ms,
            transition_mode: p2.transition_mode,
            duck_db: p2.duck_db,
        });
    }

    let pronunciation_terms = ["Stellaron", "Aeon", "Qlipoth", "Jarilo"];
    let pronunciation_lookups: Vec<PronunciationEntry> = pronunciation_terms
        .iter()
        .filter_map(|t| bundle.lookup_pronunciation(t).cloned())
        .collect();

    let expected_duck = db_to_linear(DEFAULT_DUCK_ATTENUATION_DB);
    let duck_ok = (mix.metrics.ducking_gain_min - expected_duck).abs() < 0.015
        && (mix.metrics.ducking_gain_max - 1.0).abs() < 0.005;
    let crossfade_ok =
        mix.metrics.crossfade_power_min >= 0.999 && mix.metrics.crossfade_power_max <= 1.001;
    let wav_ok = wav_header.audio_format == 1
        && wav_header.channels == DEFAULT_CHANNELS
        && wav_header.bits_per_sample == DEFAULT_BITS_PER_SAMPLE
        && wav_header.sample_rate_hz == mixer_config.sample_rate_hz;
    let hygiene_ok = mix.metrics.clipped_samples == 0
        && mix.metrics.nan_or_inf_samples == 0
        && mix.metrics.peak_amplitude <= 1.0;
    let gate_ok = gate_outcome.audit_report.passed
        && compiled_act.commercial_gate_report.passed
        && (profile != DistributionProfile::Commercial
            || gate_outcome
                .resolutions
                .iter()
                .all(|r| !r.non_commercial_only || r.fallback_applied));

    let invariant_checks = vec![
        InvariantCheck {
            name: "equal_power_crossfade".to_owned(),
            passed: crossfade_ok,
            detail: format!(
                "power_sum in [{:.6}, {:.6}]",
                mix.metrics.crossfade_power_min, mix.metrics.crossfade_power_max
            ),
        },
        InvariantCheck {
            name: "dialogue_ducking_minus_6db".to_owned(),
            passed: duck_ok,
            detail: format!(
                "gain in [{:.4}, {:.4}] (min {:.2} dB, expected {:.4})",
                mix.metrics.ducking_gain_min,
                mix.metrics.ducking_gain_max,
                mix.metrics.ducking_db_min,
                expected_duck
            ),
        },
        InvariantCheck {
            name: "wav_header_valid".to_owned(),
            passed: wav_ok,
            detail: format!(
                "{} bytes, {} Hz, {} ch, {}-bit PCM",
                mix.wav_bytes.len(),
                wav_header.sample_rate_hz,
                wav_header.channels,
                wav_header.bits_per_sample
            ),
        },
        InvariantCheck {
            name: "zero_clipping_and_nan".to_owned(),
            passed: hygiene_ok,
            detail: format!(
                "peak={:.4}, clipped={}, non_finite={}",
                mix.metrics.peak_amplitude,
                mix.metrics.clipped_samples,
                mix.metrics.nan_or_inf_samples
            ),
        },
        InvariantCheck {
            name: "voice_gate_fail_closed".to_owned(),
            passed: gate_ok,
            detail: format!(
                "profile={profile:?}, fallbacks={}, blocked={}",
                gate_outcome.fallback_count,
                gate_outcome.audit_report.blocked_assets.len()
            ),
        },
    ];
    let all_invariants_passed = invariant_checks.iter().all(|check| check.passed);

    let digest_input = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        compiled_act.act_id,
        compiled_act.digest,
        boss.boss_id,
        gate_outcome.fallback_count,
        mix.wav_bytes.len(),
        mix.wav_fnv1a_checksum,
        stem_timeline.len(),
        all_invariants_passed
    );
    let timeline_digest = fnv1a_bytes(digest_input.as_bytes());

    Ok(AudioPlaybackReport {
        bundle_source: bundle.source_label.clone(),
        distribution_profile: profile,
        world_album: bundle.world_album,
        act_id: compiled_act.act_id,
        boss_id: boss.boss_id.clone(),
        stem_timeline,
        music_events: mix.music_events,
        ducking_gain_min: mix.metrics.ducking_gain_min,
        ducking_gain_max: mix.metrics.ducking_gain_max,
        ducking_db_min: mix.metrics.ducking_db_min,
        phase_transition_marker_ms: transition_ms,
        crossfade_duration_ms: mixer_config.crossfade_duration_ms,
        crossfade_power_min: mix.metrics.crossfade_power_min,
        crossfade_power_max: mix.metrics.crossfade_power_max,
        fallback_count: gate_outcome.fallback_count,
        voice_resolutions: gate_outcome.resolutions,
        commercial_gate_report: gate_outcome.audit_report,
        pronunciation_lookups,
        wav_byte_count: mix.wav_bytes.len(),
        wav_sample_rate_hz: wav_header.sample_rate_hz,
        wav_channels: wav_header.channels,
        wav_bits_per_sample: wav_header.bits_per_sample,
        wav_frame_count: mix.metrics.frame_count,
        wav_fnv1a_checksum: mix.wav_fnv1a_checksum,
        peak_amplitude: mix.metrics.peak_amplitude,
        clipped_samples: mix.metrics.clipped_samples,
        nan_or_inf_samples: mix.metrics.nan_or_inf_samples,
        timeline_digest,
        all_invariants_passed,
        invariant_checks,
    })
}

/// Runs the deterministic self-contained HSR audio playback bridge showcase under
/// [`DistributionProfile::Commercial`], proving cloned voices fall back cleanly to
/// `Aha · Calibre narrator` (`00613a3b-6460-4b4c-81df-13b06418310e`).
///
/// # Panics
/// Never panics for the embedded deterministic showcase bundle.
#[must_use]
pub fn run_audio_playback_bridge_showcase() -> AudioPlaybackReport {
    let bundle = HsrAudioManifestBundle::embedded_default();
    let config = MixerRenderConfig::showcase_default(bundle.world_album);
    build_audio_playback_report(
        &bundle,
        "doomsday_beast",
        DistributionProfile::Commercial,
        &config,
    )
    .expect("embedded audio playback bridge showcase must succeed")
}

/// Serializes [`run_audio_playback_bridge_showcase`] as pretty deterministic JSON.
///
/// # Panics
/// Never panics for the valid serializable showcase report.
#[must_use]
pub fn run_audio_playback_bridge_showcase_json() -> String {
    serde_json::to_string_pretty(&run_audio_playback_bridge_showcase())
        .expect("AudioPlaybackReport must serialize to JSON")
}
