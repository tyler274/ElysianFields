//! Multi-bus spatial mixer linking HOYO-MiX boss-phase stems, Stage3D actor coordinates,
//! voice ducking envelopes, fail-closed Commercial voice gating, and peak limiting.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use ef_audio_director::{
    AudioBus, CANONICAL_NARRATOR_FALLBACK_ID, CombatMusicDirector, CommercialAudioGateReport,
    DEFAULT_DUCK_ATTENUATION_DB, DistributionProfile, MixerState, MusicCueEvent, MusicState,
    WorldAlbum, db_to_linear,
};
use ef_audio_playback_bridge::{
    AudioPlaybackError, DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, HsrAudioManifestBundle,
    encode_wav_pcm_s16le, enforce_voice_gate, equal_power_crossfade_gains, fnv1a_bytes,
    parse_and_verify_wav_header,
};
use ef_stage3d_core::{BeatEntry, StageZone};
use ef_voice_cast_bridge::{ResolvedVoiceCue, VoiceBridgeError};
use serde::{Deserialize, Serialize};

use crate::error::SpatialAudioError;
use crate::pan::{
    AttenuationModel, ListenerPose, SpatialPanResult, SpatialVec3Ext, SpeakerLayout, Vec3,
    compute_spatial_pan_from_basis, compute_spatial_pan_non_diegetic, stage_zone_position,
    stage_zone_position_with_pan,
};

/// Default soft-knee peak limiter ceiling preserving safe headroom below full scale.
pub const DEFAULT_LIMITER_CEILING: f32 = 0.98;
/// Soft-knee engagement threshold relative to `limiter_ceiling`.
pub const DEFAULT_LIMITER_KNEE_THRESHOLD: f32 = 0.72;
/// Hard ceiling on a single rendered spatial mix duration (5 minutes).
pub const MAX_MIX_DURATION_MS: u32 = 300_000;

/// Logical spatial bus routing mapped onto `ef_audio_director::AudioBus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialCueBus {
    /// Character dialogue or frame narration (triggers `-6.0 dB` music ducking).
    Voice,
    /// High-priority mythic ETB or ultimate SFX (triggers `-6.0 dB` music ducking).
    SfxMythic,
    /// Standard diegetic combat foley or hit SFX.
    SfxCombat,
    /// Spatialized environmental ambience bed.
    Ambience,
}

impl SpatialCueBus {
    /// Maps this spatial bus onto the underlying `ef_audio_director::AudioBus`.
    #[must_use]
    pub const fn to_director_bus(self) -> AudioBus {
        match self {
            Self::Voice => AudioBus::Voice,
            Self::SfxMythic => AudioBus::SfxMythic,
            Self::SfxCombat => AudioBus::SfxCombat,
            Self::Ambience => AudioBus::Ui,
        }
    }
}

/// Spatialized actor dialogue or SFX cue placed in Stage3D world coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialActorCue {
    /// Logical cue identifier (e.g. `"b-01"`).
    pub cue_id: String,
    /// Speaker or emitter key (e.g. `"narrator"`, `"stelle"`, `"dan_heng"`).
    pub speaker_id: String,
    /// Stage3D blocking zone metadata.
    pub stage_zone: StageZone,
    /// World-space position at cue start (meters).
    pub position: Vec3,
    /// Optional end position (meters) for deterministic Doppler-free panning interpolation.
    pub end_position: Option<Vec3>,
    /// `true` for offstage frame narration anchored cleanly at center with zero attenuation.
    pub non_diegetic: bool,
    /// Inclusive cue start timestamp in milliseconds.
    pub start_ms: u32,
    /// Cue duration in milliseconds.
    pub duration_ms: u32,
    /// Deterministic fundamental synthesis frequency in Hertz.
    pub fundamental_hz: f32,
    /// Mixer bus routing and ducking trigger classification.
    pub bus: SpatialCueBus,
    /// Nominal linear bus send gain (`0.0..=1.0`).
    pub gain: f32,
}

impl SpatialActorCue {
    /// Builds a spatial cue directly from a Stage3D [`BeatEntry`] using canonical zone coordinates.
    #[must_use]
    pub fn from_stage3d_beat(
        beat: &BeatEntry,
        start_ms: u32,
        duration_ms: u32,
        fundamental_hz: f32,
    ) -> Self {
        let non_diegetic = beat.is_frame_narrator || beat.stage_zone == StageZone::OffstageNarrator;
        let position = if non_diegetic {
            Vec3::ZERO
        } else {
            stage_zone_position_with_pan(beat.stage_zone, beat.stereo_pan)
        };
        Self {
            cue_id: beat.audio_cue_id.clone(),
            speaker_id: beat.speaker.clone(),
            stage_zone: beat.stage_zone,
            position,
            end_position: None,
            non_diegetic,
            start_ms,
            duration_ms,
            fundamental_hz,
            bus: SpatialCueBus::Voice,
            gain: 0.34,
        }
    }
}

/// Configuration for deterministic multi-bus spatial mixing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialMixerConfig {
    /// Output sample rate in Hertz (`24_000` canonical HSR target).
    pub sample_rate_hz: u32,
    /// Total mix duration in milliseconds.
    pub total_duration_ms: u32,
    /// Boss Phase 1 -> Phase 2 equal-power crossfade start timestamp (ms).
    pub phase_transition_ms: u32,
    /// Boss Phase 1 -> Phase 2 equal-power crossfade duration (ms).
    pub crossfade_duration_ms: u32,
    /// Target music attenuation in dB during active voice/mythic cues (`-6.0`).
    pub duck_attenuation_db: f32,
    /// Active HOYO-MiX world album key.
    pub world_album: WorldAlbum,
    /// Listener world position and orientation.
    pub listener: ListenerPose,
    /// Clamped inverse-distance attenuation model.
    pub attenuation: AttenuationModel,
    /// Target speaker layout reported in metrics.
    pub layout: SpeakerLayout,
    /// Spatial anchor for Phase 1 music stem bed (rear-left/wide bias allowed).
    pub music_p1_position: Vec3,
    /// Spatial anchor for Phase 2 music stem bed.
    pub music_p2_position: Vec3,
    /// Peak limiter hard ceiling (`(0.0, 0.999]`, default `0.98`).
    pub limiter_ceiling: f32,
    /// Active distribution profile enforcing Commercial fail-closed fallback gate.
    pub distribution_profile: DistributionProfile,
    /// Scheduled spatialized dialogue and SFX cues.
    pub actor_cues: Vec<SpatialActorCue>,
}

impl SpatialMixerConfig {
    /// Deterministic showcase configuration (3.2 s @ 24 kHz, Phase 1 -> Phase 2 crossfade
    /// at 1.2 s over 600 ms, narrator + StageLeft Stelle + moving Dan Heng + StageRight March 7th
    /// + Upstage mythic SFX).
    #[must_use]
    pub fn showcase_default(world_album: WorldAlbum, profile: DistributionProfile) -> Self {
        Self {
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            total_duration_ms: 3_200,
            phase_transition_ms: 1_200,
            crossfade_duration_ms: 600,
            duck_attenuation_db: DEFAULT_DUCK_ATTENUATION_DB,
            world_album,
            listener: ListenerPose::default(),
            attenuation: AttenuationModel::default(),
            layout: SpeakerLayout::Surround51,
            music_p1_position: Vec3::new(-0.8, 1.5, -2.2),
            music_p2_position: Vec3::new(0.8, 1.5, -2.2),
            limiter_ceiling: DEFAULT_LIMITER_CEILING,
            distribution_profile: profile,
            actor_cues: vec![
                SpatialActorCue {
                    cue_id: "b-01".to_owned(),
                    speaker_id: "narrator".to_owned(),
                    stage_zone: StageZone::OffstageNarrator,
                    position: stage_zone_position(StageZone::OffstageNarrator),
                    end_position: None,
                    non_diegetic: true,
                    start_ms: 200,
                    duration_ms: 550,
                    fundamental_hz: 164.81,
                    bus: SpatialCueBus::Voice,
                    gain: 0.34,
                },
                SpatialActorCue {
                    cue_id: "b-02".to_owned(),
                    speaker_id: "stelle".to_owned(),
                    stage_zone: StageZone::StageLeft,
                    position: stage_zone_position(StageZone::StageLeft),
                    end_position: Some(Vec3::new(-1.2, 1.6, -2.4)),
                    non_diegetic: false,
                    start_ms: 1_000,
                    duration_ms: 650,
                    fundamental_hz: 246.94,
                    bus: SpatialCueBus::Voice,
                    gain: 0.38,
                },
                SpatialActorCue {
                    cue_id: "b-03".to_owned(),
                    speaker_id: "dan_heng".to_owned(),
                    stage_zone: StageZone::StageRight,
                    position: stage_zone_position(StageZone::StageRight),
                    end_position: None,
                    non_diegetic: false,
                    start_ms: 1_850,
                    duration_ms: 550,
                    fundamental_hz: 196.00,
                    bus: SpatialCueBus::Voice,
                    gain: 0.36,
                },
                SpatialActorCue {
                    cue_id: "b-04".to_owned(),
                    speaker_id: "march_7th".to_owned(),
                    stage_zone: StageZone::Upstage,
                    position: stage_zone_position(StageZone::Upstage),
                    end_position: Some(Vec3::new(0.0, 1.8, -11.0)),
                    non_diegetic: false,
                    start_ms: 2_500,
                    duration_ms: 450,
                    fundamental_hz: 293.66,
                    bus: SpatialCueBus::SfxMythic,
                    gain: 0.32,
                },
            ],
        }
    }

    /// Validates all spatial mixer parameters before synthesis.
    pub fn validate(&self) -> Result<(), SpatialAudioError> {
        let _ = self.listener.validate()?;
        self.attenuation.validate()?;

        if self.sample_rate_hz < 8_000 || self.sample_rate_hz > 96_000 {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: format!(
                    "sample_rate_hz {} out of [8000, 96000]",
                    self.sample_rate_hz
                ),
            });
        }
        if self.total_duration_ms == 0 || self.total_duration_ms > MAX_MIX_DURATION_MS {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: format!(
                    "total_duration_ms ({}) must be in 1..={MAX_MIX_DURATION_MS}",
                    self.total_duration_ms
                ),
            });
        }
        if self.phase_transition_ms >= self.total_duration_ms {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: format!(
                    "phase_transition_ms ({}) must be < total_duration_ms ({})",
                    self.phase_transition_ms, self.total_duration_ms
                ),
            });
        }
        if self.crossfade_duration_ms == 0 {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: "crossfade_duration_ms must be > 0".to_owned(),
            });
        }
        if !self.duck_attenuation_db.is_finite() || self.duck_attenuation_db > 0.0 {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: format!(
                    "duck_attenuation_db ({}) must be finite and <= 0.0",
                    self.duck_attenuation_db
                ),
            });
        }
        if !self.limiter_ceiling.is_finite()
            || self.limiter_ceiling <= 0.0
            || self.limiter_ceiling >= 1.0
        {
            return Err(SpatialAudioError::InvalidMixerConfig {
                reason: format!(
                    "limiter_ceiling ({}) must be finite and in (0.0, 1.0)",
                    self.limiter_ceiling
                ),
            });
        }
        if !self.music_p1_position.is_finite() || !self.music_p2_position.is_finite() {
            return Err(SpatialAudioError::InvalidSourcePosition {
                source_id: "music_stem".to_owned(),
                reason: "music stem positions must be finite".to_owned(),
            });
        }
        for cue in &self.actor_cues {
            if !cue.position.is_finite() {
                return Err(SpatialAudioError::InvalidSourcePosition {
                    source_id: cue.cue_id.clone(),
                    reason: "cue start position must be finite".to_owned(),
                });
            }
            if let Some(end_pos) = cue.end_position
                && !end_pos.is_finite()
            {
                return Err(SpatialAudioError::InvalidSourcePosition {
                    source_id: cue.cue_id.clone(),
                    reason: "cue end position must be finite".to_owned(),
                });
            }
            if !cue.fundamental_hz.is_finite() || cue.fundamental_hz <= 0.0 {
                return Err(SpatialAudioError::InvalidMixerConfig {
                    reason: format!(
                        "cue `{}` fundamental_hz ({}) must be finite and > 0.0",
                        cue.cue_id, cue.fundamental_hz
                    ),
                });
            }
            if !cue.gain.is_finite() || cue.gain < 0.0 {
                return Err(SpatialAudioError::InvalidMixerConfig {
                    reason: format!(
                        "cue `{}` gain ({}) must be finite and >= 0.0",
                        cue.cue_id, cue.gain
                    ),
                });
            }
        }
        Ok(())
    }
}

/// Trace of how a single actor cue was resolved through voice gating and 3D panning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialCueTrace {
    /// Logical cue identifier.
    pub cue_id: String,
    /// Original speaker key.
    pub speaker_id: String,
    /// Resolved voice ID after licensing enforcement.
    pub resolved_voice_id: String,
    /// `true` when rerouted to `Aha - Calibre narrator` fallback.
    pub fallback_applied: bool,
    /// Stage3D blocking zone.
    pub stage_zone: StageZone,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u32,
    /// Duration in milliseconds.
    pub duration_ms: u32,
    /// Pan result evaluated at cue start.
    pub start_pan: SpatialPanResult,
    /// Pan result evaluated at cue end (matches `start_pan` for static cues).
    pub end_pan: SpatialPanResult,
}

/// Measured quality, ducking, crossfade, and peak-safety metrics for a spatial mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialMixMetrics {
    /// Output sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Total rendered sample frames.
    pub frame_count: usize,
    /// Configured speaker layout.
    pub layout: SpeakerLayout,
    /// Discrete surround channel count.
    pub channel_count: usize,
    /// Minimum linear ducking gain on the music bus (`~ 0.5012` at `-6.0 dB`).
    pub ducking_gain_min: f32,
    /// Maximum linear ducking gain on the music bus (`1.0` when idle).
    pub ducking_gain_max: f32,
    /// Deepest music attenuation observed in decibels.
    pub ducking_db_min: f32,
    /// Minimum squared equal-power sum (`p1^2 + p2^2`) across Phase 1 -> Phase 2 crossfade.
    pub crossfade_power_min: f32,
    /// Maximum squared equal-power sum (`p1^2 + p2^2`) across Phase 1 -> Phase 2 crossfade.
    pub crossfade_power_max: f32,
    /// Peak absolute sample amplitude across stereo channels after limiting.
    pub stereo_peak_amplitude: f32,
    /// Peak absolute sample amplitude across 5.1 surround channels after limiting.
    pub surround_peak_amplitude: f32,
    /// Count of stereo samples reaching/exceeding `1.0` (target `0`).
    pub stereo_clipped_samples: usize,
    /// Count of surround samples reaching/exceeding `1.0` (target `0`).
    pub surround_clipped_samples: usize,
    /// Count of non-finite (`NaN` or `Inf`) samples detected (target `0`).
    pub nan_or_inf_samples: usize,
    /// Count of samples compressed by the soft-knee peak limiter.
    pub limiter_engaged_samples: usize,
    /// Maximum deviation from `1.0` Doppler shift ratio (target `0.0`).
    pub doppler_max_deviation: f32,
    /// Root-mean-square energy of stereo Left channel.
    pub left_channel_rms: f32,
    /// Root-mean-square energy of stereo Right channel.
    pub right_channel_rms: f32,
    /// Root-mean-square energy of each 5.1 channel `[FL, FR, C, LFE, RL, RR]`.
    pub surround_channel_rms: [f32; 6],
}

/// Complete rendered output from [`render_spatial_mix`].
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedSpatialMix {
    /// Interleaved stereo `f32` samples `[L, R, ...]`.
    pub stereo_pcm_f32: Vec<f32>,
    /// Interleaved stereo `i16` samples quantized cleanly from `stereo_pcm_f32`.
    pub stereo_pcm_i16: Vec<i16>,
    /// Complete valid 44-byte-header RIFF/WAV stereo payload.
    pub stereo_wav_bytes: Vec<u8>,
    /// Deterministic 64-bit FNV-1a checksum of `stereo_wav_bytes`.
    pub stereo_wav_fnv1a_checksum: u64,
    /// Interleaved 5.1 surround `f32` samples `[FL, FR, C, LFE, RL, RR, ...]`.
    pub surround_pcm_f32: Vec<f32>,
    /// Deterministic 64-bit FNV-1a checksum of `surround_pcm_f32` little-endian bytes.
    pub surround_fnv1a_checksum: u64,
    /// Envelope, crossfade, peak, limiter, RMS, and Doppler-free metrics.
    pub metrics: SpatialMixMetrics,
    /// Adaptive HOYO-MiX boss-phase cue events emitted by `CombatMusicDirector`.
    pub music_events: Vec<MusicCueEvent>,
    /// Per-cue voice resolution and 3D panning traces.
    pub cue_traces: Vec<SpatialCueTrace>,
    /// Count of cloned voices rerouted to `Aha - Calibre narrator` fallback.
    pub fallback_count: usize,
    /// Per-speaker voice resolutions after licensing enforcement.
    pub voice_resolutions: Vec<ResolvedVoiceCue>,
    /// Aggregate commercial/non-commercial audit report.
    pub commercial_gate_report: CommercialAudioGateReport,
}

/// Soft-knee peak limiter returning `(limited_sample, engaged)`.
///
/// Guarantees finite output strictly within `[-ceiling, ceiling]`.
#[must_use]
pub fn peak_limit(sample: f32, ceiling: f32) -> (f32, bool) {
    let safe_ceiling = if ceiling.is_finite() && ceiling > 0.0 && ceiling < 1.0 {
        ceiling
    } else {
        DEFAULT_LIMITER_CEILING
    };
    if !sample.is_finite() {
        return (0.0, true);
    }
    let threshold = safe_ceiling * (DEFAULT_LIMITER_KNEE_THRESHOLD / DEFAULT_LIMITER_CEILING);
    let abs = sample.abs();
    if abs <= threshold {
        (sample, false)
    } else {
        let sign = sample.signum();
        let headroom = (safe_ceiling - threshold).max(1.0e-4);
        let excess = abs - threshold;
        let compressed = threshold + headroom * (excess / (headroom + excess));
        let limited = (sign * compressed).clamp(-safe_ceiling, safe_ceiling);
        (limited, true)
    }
}

/// Computes deterministic FNV-1a checksum over an interleaved `f32` PCM slice.
#[must_use]
pub fn fnv1a_f32_slice(samples: &[f32]) -> u64 {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for sample in samples {
        // Canonicalize `-0.0` to `+0.0` for bitwise-identical determinism.
        let normalized = if *sample == 0.0 { 0.0_f32 } else { *sample };
        bytes.extend_from_slice(&normalized.to_le_bytes());
    }
    fnv1a_bytes(&bytes)
}

/// Executes fail-closed Commercial voice gating, adaptive Phase 1 -> Phase 2 music transitions,
/// `-6.0 dB` ducking envelope stepping, deterministic 3D VBAP/stereo/ITD spatialization,
/// and soft-knee peak limiting for both stereo WAV and 5.1 surround outputs.
pub fn render_spatial_mix(
    bundle: &HsrAudioManifestBundle,
    boss_id: &str,
    config: &SpatialMixerConfig,
) -> Result<RenderedSpatialMix, SpatialAudioError> {
    config.validate()?;
    let basis = config.listener.validate()?;
    let _boss = bundle.boss_transition(boss_id)?;

    // Fail-closed voice licensing gate enforcing Aha - Calibre narrator fallback in Commercial builds.
    let cast_entries: Vec<_> = bundle.cast.values().cloned().collect();
    let gate_outcome = match enforce_voice_gate(&cast_entries, config.distribution_profile) {
        Ok(outcome) => outcome,
        Err(AudioPlaybackError::CommercialGateBlocked {
            blocked_count,
            blocked_ids,
        }) => {
            return Err(SpatialAudioError::CommercialGateBlocked {
                blocked_count,
                blocked_ids,
            });
        }
        Err(other) => return Err(SpatialAudioError::Playback(other)),
    };

    let resolution_map: BTreeMap<&str, &ResolvedVoiceCue> = gate_outcome
        .resolutions
        .iter()
        .map(|res| (res.speaker_id.as_str(), res))
        .collect();

    // Resolve and validate every actor cue before rendering PCM.
    let mut cue_traces = Vec::with_capacity(config.actor_cues.len());
    for cue in &config.actor_cues {
        let (resolved_voice_id, fallback_applied) =
            match resolution_map.get(cue.speaker_id.as_str()) {
                Some(res) => (res.resolved_profile_id.clone(), res.fallback_applied),
                None if cue.bus == SpatialCueBus::Voice => {
                    return Err(SpatialAudioError::VoiceBridge(
                        VoiceBridgeError::MissingSpeaker {
                            speaker_id: cue.speaker_id.clone(),
                        },
                    ));
                }
                None => (CANONICAL_NARRATOR_FALLBACK_ID.to_owned(), false),
            };

        let start_pan = if cue.non_diegetic {
            compute_spatial_pan_non_diegetic()
        } else {
            compute_spatial_pan_from_basis(
                &basis,
                cue.position,
                &config.attenuation,
                config.sample_rate_hz,
                &cue.cue_id,
            )?
        };
        let end_pan = if cue.non_diegetic {
            start_pan
        } else if let Some(end_pos) = cue.end_position {
            compute_spatial_pan_from_basis(
                &basis,
                end_pos,
                &config.attenuation,
                config.sample_rate_hz,
                &cue.cue_id,
            )?
        } else {
            start_pan
        };

        cue_traces.push(SpatialCueTrace {
            cue_id: cue.cue_id.clone(),
            speaker_id: cue.speaker_id.clone(),
            resolved_voice_id,
            fallback_applied,
            stage_zone: cue.stage_zone,
            start_ms: cue.start_ms,
            duration_ms: cue.duration_ms,
            start_pan,
            end_pan,
        });
    }

    // Spatialize music Phase 1 & Phase 2 stem anchors.
    let p1_pan = compute_spatial_pan_from_basis(
        &basis,
        config.music_p1_position,
        &config.attenuation,
        config.sample_rate_hz,
        "music_p1",
    )?;
    let p2_pan = compute_spatial_pan_from_basis(
        &basis,
        config.music_p2_position,
        &config.attenuation,
        config.sample_rate_hz,
        "music_p2",
    )?;

    let mut music_director =
        CombatMusicDirector::from_album(config.world_album, MusicState::BossPhaseOne);
    let mut music_events = vec![music_director.start_initial()];
    music_director.advance_ms(u64::from(config.phase_transition_ms));
    music_events.extend(music_director.transition_to(MusicState::BossPhaseTwoTransition, true));

    let sample_rate = config.sample_rate_hz;
    let total_frames =
        usize::try_from((u64::from(config.total_duration_ms) * u64::from(sample_rate)) / 1_000)
            .map_err(|_overflow| SpatialAudioError::InvalidMixerConfig {
                reason: "total_frames exceeds usize".to_owned(),
            })?;
    let transition_start_frame =
        usize::try_from((u64::from(config.phase_transition_ms) * u64::from(sample_rate)) / 1_000)
            .map_err(|_overflow| SpatialAudioError::InvalidMixerConfig {
            reason: "transition_start_frame exceeds usize".to_owned(),
        })?;
    let crossfade_frames =
        usize::try_from((u64::from(config.crossfade_duration_ms) * u64::from(sample_rate)) / 1_000)
            .map_err(|_overflow| SpatialAudioError::InvalidMixerConfig {
                reason: "crossfade_frames exceeds usize".to_owned(),
            })?
            .max(1);
    let transition_end_frame = transition_start_frame.saturating_add(crossfade_frames);
    let samples_per_ms = (sample_rate / 1_000).max(1) as usize;

    let mut duck_mixer = MixerState::new();
    let mut started_cues = vec![false; config.actor_cues.len()];
    let expected_duck_ratio = config.duck_attenuation_db / DEFAULT_DUCK_ATTENUATION_DB;

    let mut stereo_pcm_f32 = Vec::with_capacity(total_frames * 2);
    let mut stereo_pcm_i16 = Vec::with_capacity(total_frames * 2);
    let mut surround_pcm_f32 = Vec::with_capacity(total_frames * 6);

    let mut ducking_gain_min = 1.0_f32;
    let mut ducking_gain_max = 0.0_f32;
    let mut ducking_db_min = 0.0_f32;
    let mut crossfade_power_min = f32::MAX;
    let mut crossfade_power_max = 0.0_f32;
    let mut stereo_peak_amplitude = 0.0_f32;
    let mut surround_peak_amplitude = 0.0_f32;
    let mut stereo_clipped_samples = 0_usize;
    let mut surround_clipped_samples = 0_usize;
    let mut nan_or_inf_samples = 0_usize;
    let mut limiter_engaged_samples = 0_usize;
    let mut doppler_max_deviation = 0.0_f32;

    let mut sum_sq_l = 0.0_f64;
    let mut sum_sq_r = 0.0_f64;
    let mut sum_sq_51 = [0.0_f64; 6];

    let mut current_duck = 1.0_f32;
    let mut next_duck = 1.0_f32;

    // Precompute block-cached pan states per cue for smooth, Doppler-free interpolation.
    let mut block_pans: Vec<SpatialPanResult> =
        cue_traces.iter().map(|trace| trace.start_pan).collect();

    for frame in 0..total_frames {
        let block_pos = frame % samples_per_ms;
        if block_pos == 0 {
            let current_ms = ((frame as u64) * 1_000) / u64::from(sample_rate);
            for (idx, cue) in config.actor_cues.iter().enumerate() {
                if !started_cues[idx] && current_ms >= u64::from(cue.start_ms) {
                    duck_mixer.trigger_cue(
                        cue.bus.to_director_bus(),
                        cue.cue_id.clone(),
                        cue.duration_ms,
                    );
                    started_cues[idx] = true;
                }
                if !cue.non_diegetic
                    && let Some(end_pos) = cue.end_position
                    && cue.duration_ms > 0
                {
                    let end_ms = u64::from(cue.start_ms) + u64::from(cue.duration_ms);
                    if current_ms >= u64::from(cue.start_ms) && current_ms <= end_ms {
                        let t =
                            (current_ms - u64::from(cue.start_ms)) as f32 / cue.duration_ms as f32;
                        let pos = cue.position.lerp_clamped(end_pos, t);
                        let pan = compute_spatial_pan_from_basis(
                            &basis,
                            pos,
                            &config.attenuation,
                            sample_rate,
                            &cue.cue_id,
                        )?;
                        doppler_max_deviation =
                            doppler_max_deviation.max((pan.doppler_shift_ratio - 1.0).abs());
                        block_pans[idx] = pan;
                    }
                }
            }

            current_duck = next_duck;
            let raw_db = duck_mixer.effective_music_gain_db() * expected_duck_ratio;
            next_duck = db_to_linear(raw_db);
            ducking_gain_min = ducking_gain_min.min(next_duck);
            ducking_gain_max = ducking_gain_max.max(next_duck);
            ducking_db_min = ducking_db_min.min(raw_db);
            duck_mixer.step_ms(1);
        }

        let frac = block_pos as f32 / samples_per_ms as f32;
        let duck_gain = current_duck + (next_duck - current_duck) * frac;

        let t_sec = frame as f32 / sample_rate as f32;
        let (p1_gain, p2_gain) = if frame < transition_start_frame {
            (1.0_f32, 0.0_f32)
        } else if frame >= transition_end_frame {
            (0.0_f32, 1.0_f32)
        } else {
            let progress = (frame - transition_start_frame) as f32 / crossfade_frames as f32;
            let (g1, g2) = equal_power_crossfade_gains(progress);
            let power = g1 * g1 + g2 * g2;
            crossfade_power_min = crossfade_power_min.min(power);
            crossfade_power_max = crossfade_power_max.max(power);
            (g1, g2)
        };

        // HOYO-MiX Phase 1 (C minor pulse) & Phase 2 (higher orchestral drive) stems.
        let p1_sig = 0.22 * (TAU * 130.81 * t_sec).sin()
            + 0.12 * (TAU * 196.00 * t_sec).sin()
            + 0.08 * (TAU * 311.13 * t_sec).sin();
        let p2_sig = 0.20 * (TAU * 130.81 * t_sec).sin()
            + 0.14 * (TAU * 261.63 * t_sec).sin()
            + 0.10 * (TAU * 392.00 * t_sec).sin()
            + 0.06 * (TAU * 466.16 * t_sec).sin();

        let p1_bus = p1_sig * p1_gain * duck_gain;
        let p2_bus = p2_sig * p2_gain * duck_gain;

        let mut st_l = p1_bus * p1_pan.stereo_attenuated[0] + p2_bus * p2_pan.stereo_attenuated[0];
        let mut st_r = p1_bus * p1_pan.stereo_attenuated[1] + p2_bus * p2_pan.stereo_attenuated[1];
        let mut s51 = [0.0_f32; 6];
        for (ch, slot) in s51.iter_mut().enumerate() {
            *slot =
                p1_bus * p1_pan.surround_attenuated[ch] + p2_bus * p2_pan.surround_attenuated[ch];
        }

        // Spatialized actor dialogue & SFX cues (strictly Doppler-free phase accumulation).
        let current_ms_f = (frame as u64) * 1_000 / u64::from(sample_rate);
        for (idx, cue) in config.actor_cues.iter().enumerate() {
            let end_ms = u64::from(cue.start_ms) + u64::from(cue.duration_ms);
            if current_ms_f < u64::from(cue.start_ms) || current_ms_f >= end_ms {
                continue;
            }
            let local_ms = (current_ms_f - u64::from(cue.start_ms)) as f32;
            let fade_in = (local_ms / 20.0).clamp(0.0, 1.0);
            let fade_out = ((end_ms - current_ms_f) as f32 / 25.0).clamp(0.0, 1.0);
            let env = fade_in.min(fade_out);
            let pan = &block_pans[idx];

            let base_tone = cue.gain
                * env
                * pan.air_absorption_gain
                * (0.7 * (TAU * cue.fundamental_hz * t_sec).sin()
                    + 0.3 * (TAU * cue.fundamental_hz * 2.0 * t_sec).sin());

            // Subtle Doppler-free interaural time difference delay evaluated analytically
            // at the exact cue fundamental frequency (zero pitch shift, zero ring-buffer bloat).
            let half_itd = pan.itd_seconds * 0.5;
            let t_l = (t_sec - half_itd.max(0.0)).max(0.0);
            let t_r = (t_sec - (-half_itd).max(0.0)).max(0.0);
            let sig_l = if cue.non_diegetic || pan.itd_seconds == 0.0 {
                base_tone
            } else {
                cue.gain
                    * env
                    * pan.air_absorption_gain
                    * (0.7 * (TAU * cue.fundamental_hz * t_l).sin()
                        + 0.3 * (TAU * cue.fundamental_hz * 2.0 * t_l).sin())
            };
            let sig_r = if cue.non_diegetic || pan.itd_seconds == 0.0 {
                base_tone
            } else {
                cue.gain
                    * env
                    * pan.air_absorption_gain
                    * (0.7 * (TAU * cue.fundamental_hz * t_r).sin()
                        + 0.3 * (TAU * cue.fundamental_hz * 2.0 * t_r).sin())
            };

            st_l += sig_l * pan.stereo_attenuated[0];
            st_r += sig_r * pan.stereo_attenuated[1];
            for (ch, slot) in s51.iter_mut().enumerate() {
                *slot += base_tone * pan.surround_attenuated[ch];
            }
        }

        // Peak-limit stereo output.
        let (lim_l, eng_l) = peak_limit(st_l, config.limiter_ceiling);
        let (lim_r, eng_r) = peak_limit(st_r, config.limiter_ceiling);
        if eng_l {
            limiter_engaged_samples += 1;
        }
        if eng_r {
            limiter_engaged_samples += 1;
        }

        for sample in [lim_l, lim_r] {
            if !sample.is_finite() {
                nan_or_inf_samples += 1;
            } else if sample.abs() >= 1.0 {
                stereo_clipped_samples += 1;
            }
            stereo_peak_amplitude = stereo_peak_amplitude.max(sample.abs());
        }
        sum_sq_l += f64::from(lim_l) * f64::from(lim_l);
        sum_sq_r += f64::from(lim_r) * f64::from(lim_r);

        let clamped_l = lim_l.clamp(-config.limiter_ceiling, config.limiter_ceiling);
        let clamped_r = lim_r.clamp(-config.limiter_ceiling, config.limiter_ceiling);
        stereo_pcm_f32.push(clamped_l);
        stereo_pcm_f32.push(clamped_r);
        stereo_pcm_i16.push((clamped_l * f32::from(i16::MAX)).round() as i16);
        stereo_pcm_i16.push((clamped_r * f32::from(i16::MAX)).round() as i16);

        // Peak-limit 5.1 surround output.
        for (ch, raw) in s51.into_iter().enumerate() {
            let (lim, eng) = peak_limit(raw, config.limiter_ceiling);
            if eng {
                limiter_engaged_samples += 1;
            }
            if !lim.is_finite() {
                nan_or_inf_samples += 1;
            } else if lim.abs() >= 1.0 {
                surround_clipped_samples += 1;
            }
            surround_peak_amplitude = surround_peak_amplitude.max(lim.abs());
            sum_sq_51[ch] += f64::from(lim) * f64::from(lim);
            surround_pcm_f32.push(lim.clamp(-config.limiter_ceiling, config.limiter_ceiling));
        }
    }

    if crossfade_power_min == f32::MAX {
        crossfade_power_min = 1.0;
        crossfade_power_max = 1.0;
    }

    let inv_frames = if total_frames > 0 {
        1.0 / (total_frames as f64)
    } else {
        0.0
    };
    let left_channel_rms = (sum_sq_l * inv_frames).sqrt() as f32;
    let right_channel_rms = (sum_sq_r * inv_frames).sqrt() as f32;
    let surround_channel_rms = [
        (sum_sq_51[0] * inv_frames).sqrt() as f32,
        (sum_sq_51[1] * inv_frames).sqrt() as f32,
        (sum_sq_51[2] * inv_frames).sqrt() as f32,
        (sum_sq_51[3] * inv_frames).sqrt() as f32,
        (sum_sq_51[4] * inv_frames).sqrt() as f32,
        (sum_sq_51[5] * inv_frames).sqrt() as f32,
    ];

    let stereo_wav_bytes = encode_wav_pcm_s16le(&stereo_pcm_i16, sample_rate, DEFAULT_CHANNELS)?;
    let _verified_header = parse_and_verify_wav_header(&stereo_wav_bytes)?;
    let stereo_wav_fnv1a_checksum = fnv1a_bytes(&stereo_wav_bytes);
    let surround_fnv1a_checksum = fnv1a_f32_slice(&surround_pcm_f32);

    Ok(RenderedSpatialMix {
        stereo_pcm_f32,
        stereo_pcm_i16,
        stereo_wav_bytes,
        stereo_wav_fnv1a_checksum,
        surround_pcm_f32,
        surround_fnv1a_checksum,
        metrics: SpatialMixMetrics {
            sample_rate_hz: sample_rate,
            frame_count: total_frames,
            layout: config.layout,
            channel_count: config.layout.channel_count(),
            ducking_gain_min,
            ducking_gain_max,
            ducking_db_min,
            crossfade_power_min,
            crossfade_power_max,
            stereo_peak_amplitude,
            surround_peak_amplitude,
            stereo_clipped_samples,
            surround_clipped_samples,
            nan_or_inf_samples,
            limiter_engaged_samples,
            doppler_max_deviation,
            left_channel_rms,
            right_channel_rms,
            surround_channel_rms,
        },
        music_events,
        cue_traces,
        fallback_count: gate_outcome.fallback_count,
        voice_resolutions: gate_outcome.resolutions,
        commercial_gate_report: gate_outcome.audit_report,
    })
}
