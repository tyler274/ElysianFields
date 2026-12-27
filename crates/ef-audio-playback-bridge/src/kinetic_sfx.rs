//! Deterministic kinetic UI stereo SFX coupling (`KineticUiSfxKind`, `KineticSfxCue`)
//! matching the `bevy-kinetic-ui` event contract without pulling Bevy into default builds.
//!
//! Features:
//! - Constant-power L/R stereo panning law (`left^2 + right^2 == 1.0`).
//! - `REDUCED_MOTION` calm attenuation (`-6.0 dB` general, `-12.0 dB` flash transient, gentler
//!   pitch sweep and slower attack/decay envelopes).
//! - Deterministic 24 kHz stereo PCM/WAV synthesis and FNV-1a checksum verification.

use std::f32::consts::TAU;

use ef_audio_director::db_to_linear;
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;
use crate::mixer::{
    DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, encode_wav_pcm_s16le, equal_power_crossfade_gains,
    fnv1a_bytes, parse_and_verify_wav_header, soft_knee_limit,
};

/// Attenuation applied to general kinetic UI SFX when `REDUCED_MOTION` is active.
pub const REDUCED_MOTION_SFX_ATTENUATION_DB: f32 = -6.0;

/// Extra attenuation applied to `FlashInvert` transients when `REDUCED_MOTION` is active.
pub const REDUCED_MOTION_FLASH_ATTENUATION_DB: f32 = -12.0;

/// Speed/sweep scale mirroring the kinetic UI reduced-motion timing contract.
pub const REDUCED_MOTION_SFX_SPEED_SCALE: f32 = 0.35;

/// Minimum allowed synthesized cue pitch multiplier.
pub const MIN_PITCH_SCALE: f32 = 0.5;

/// Maximum allowed synthesized cue pitch multiplier.
pub const MAX_PITCH_SCALE: f32 = 2.0;

/// Minimum allowed cue attenuation in decibels.
pub const MIN_GAIN_DB: f32 = -60.0;

/// Discrete kinetic UI audio cue family mirroring `bevy-kinetic-ui::UiSfxKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticUiSfxKind {
    /// Crisp high-frequency tick when hovering or stepping across menu entries.
    HoverTick,
    /// Directional whoosh synced to a tab camera whip or orbit sweep.
    TabWhip,
    /// Punchy diagonal slash accent on menu confirm.
    ConfirmSlash,
    /// Soft descending sweep when backing out to a parent tab.
    BackCancel,
    /// Brief percussive transient paired with a 1-frame confirm inversion flash.
    FlashInvert,
}

impl KineticUiSfxKind {
    /// All five canonical kinetic UI SFX cue kinds.
    pub const ALL: [Self; 5] = [
        Self::HoverTick,
        Self::TabWhip,
        Self::ConfirmSlash,
        Self::BackCancel,
        Self::FlashInvert,
    ];

    /// Pure-ASCII snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HoverTick => "hover_tick",
            Self::TabWhip => "tab_whip",
            Self::ConfirmSlash => "confirm_slash",
            Self::BackCancel => "back_cancel",
            Self::FlashInvert => "flash_invert",
        }
    }

    /// Synthesis envelope duration in milliseconds (`reduced_motion` gently lengthens transients).
    #[must_use]
    pub const fn default_duration_ms(self, reduced_motion: bool) -> u32 {
        match (self, reduced_motion) {
            (Self::HoverTick, false) => 45,
            (Self::HoverTick, true) => 65,
            (Self::TabWhip, false) => 160,
            (Self::TabWhip, true) => 220,
            (Self::ConfirmSlash, false) => 140,
            (Self::ConfirmSlash, true) => 190,
            (Self::BackCancel, false) => 130,
            (Self::BackCancel, true) => 180,
            (Self::FlashInvert, false) => 75,
            (Self::FlashInvert, true) => 120,
        }
    }

    /// Default starting oscillator frequency in Hertz.
    #[must_use]
    pub const fn start_freq_hz(self) -> f32 {
        match self {
            Self::HoverTick => 1_480.0,
            Self::TabWhip => 260.0,
            Self::ConfirmSlash => 520.0,
            Self::BackCancel => 620.0,
            Self::FlashInvert => 980.0,
        }
    }

    /// Default ending oscillator frequency in Hertz.
    #[must_use]
    pub const fn end_freq_hz(self) -> f32 {
        match self {
            Self::HoverTick => 1_960.0,
            Self::TabWhip => 920.0,
            Self::ConfirmSlash => 1_240.0,
            Self::BackCancel => 240.0,
            Self::FlashInvert => 220.0,
        }
    }

    /// Default nominal gain in decibels (`<= 0.0`).
    #[must_use]
    pub const fn base_gain_db(self) -> f32 {
        match self {
            Self::HoverTick => -10.0,
            Self::TabWhip => -6.0,
            Self::ConfirmSlash => -4.5,
            Self::BackCancel => -7.5,
            Self::FlashInvert => -3.5,
        }
    }

    /// Default pitch multiplier.
    #[must_use]
    pub const fn default_pitch_scale(self) -> f32 {
        match self {
            Self::HoverTick => 1.0,
            Self::TabWhip => 1.0,
            Self::ConfirmSlash => 1.05,
            Self::BackCancel => 0.92,
            Self::FlashInvert => 1.12,
        }
    }

    /// Default deterministic noise burst blend in `[0.0, 1.0]`.
    #[must_use]
    pub const fn base_noise_mix(self) -> f32 {
        match self {
            Self::HoverTick => 0.12,
            Self::TabWhip => 0.42,
            Self::ConfirmSlash => 0.28,
            Self::BackCancel => 0.18,
            Self::FlashInvert => 0.5,
        }
    }

    /// Default attack envelope duration in milliseconds.
    #[must_use]
    pub const fn attack_ms(self, reduced_motion: bool) -> u32 {
        match (self, reduced_motion) {
            (Self::HoverTick, false) => 3,
            (Self::HoverTick, true) => 12,
            (Self::TabWhip, false) => 18,
            (Self::TabWhip, true) => 45,
            (Self::ConfirmSlash, false) => 6,
            (Self::ConfirmSlash, true) => 28,
            (Self::BackCancel, false) => 12,
            (Self::BackCancel, true) => 35,
            (Self::FlashInvert, false) => 2,
            (Self::FlashInvert, true) => 24,
        }
    }
}

/// Synthesis archetype used by the deterministic offline kinetic SFX PCM trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KineticSfxSynthMode {
    /// Short high-register sine tick with subtle click transient.
    SineTick,
    /// Filtered-noise and swept-sine directional whoosh.
    SweptWhoosh,
    /// Dual-harmonic upward blade slash accent.
    SlashAccent,
    /// Soft descending sweep for back/cancel unwinding.
    DescendingSweep,
    /// Percussive transient accompanying a confirm flash.
    TransientFlash,
}

/// Deterministic synthesized WAV/PCM trigger descriptor attached to a [`KineticSfxCue`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KineticSfxPcmTrigger {
    /// Synthesis waveform archetype.
    pub synth_mode: KineticSfxSynthMode,
    /// Output sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Total stereo sample frames to synthesize.
    pub frame_count: usize,
    /// Scaled start frequency in Hertz.
    pub start_freq_hz: f32,
    /// Scaled end frequency in Hertz.
    pub end_freq_hz: f32,
    /// Envelope attack time in milliseconds.
    pub attack_ms: u32,
    /// Envelope decay time in milliseconds.
    pub decay_ms: u32,
    /// Deterministic noise mix in `[0.0, 1.0]`.
    pub noise_mix: f32,
    /// Deterministic FNV-1a 64-bit seed driving repeatable pseudo-noise bursts.
    pub noise_seed: u64,
}

/// Sanitized, constant-power stereo kinetic UI SFX cue ready for deterministic PCM rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KineticSfxCue {
    /// Kinetic cue family.
    pub kind: KineticUiSfxKind,
    /// Stereo pan clamped strictly to `[-1.0, 1.0]` (`-1.0` left, `0.0` center, `+1.0` right).
    pub pan: f32,
    /// Normalized event intensity clamped strictly to `[0.0, 1.0]`.
    pub intensity: f32,
    /// Pitch multiplier clamped to `[MIN_PITCH_SCALE, MAX_PITCH_SCALE]`.
    pub pitch_scale: f32,
    /// Effective gain in decibels (`<= 0.0`), incorporating `REDUCED_MOTION` soft attenuation.
    pub gain_db: f32,
    /// Whether `REDUCED_MOTION` calm attenuation shaping is active.
    pub reduced_motion: bool,
    /// Cue synthesis duration in milliseconds.
    pub duration_ms: u32,
    /// Constant-power left channel pan gain in `[0.0, 1.0]`.
    pub left_gain: f32,
    /// Constant-power right channel pan gain in `[0.0, 1.0]`.
    pub right_gain: f32,
    /// Combined linear amplitude multiplier (`db_to_linear(gain_db) * intensity`).
    pub effective_linear_gain: f32,
    /// Deterministic synthesized WAV/PCM trigger descriptor.
    pub trigger: KineticSfxPcmTrigger,
}

impl KineticSfxCue {
    /// Builds a sanitized cue from raw `UiSfxEvent` parameters using the constant-power
    /// stereo pan law and optional `REDUCED_MOTION` soft attenuation.
    #[must_use]
    pub fn from_event(
        kind: KineticUiSfxKind,
        pan: f32,
        intensity: f32,
        reduced_motion: bool,
    ) -> Self {
        let safe_pan = sanitize_pan(pan);
        let safe_intensity = sanitize_intensity(intensity);
        let (left_gain, right_gain) = constant_power_pan_gains(safe_pan);

        let raw_pitch = kind.default_pitch_scale()
            * if reduced_motion {
                // Compress dramatic pitch deviations slightly for calmer motion feedback.
                1.0 + (0.08 * safe_intensity - 0.06) * REDUCED_MOTION_SFX_SPEED_SCALE
            } else {
                0.94 + 0.14 * safe_intensity
            };
        let pitch_scale = sanitize_pitch_scale(raw_pitch);

        let rm_atten_db = if reduced_motion {
            if kind == KineticUiSfxKind::FlashInvert {
                REDUCED_MOTION_FLASH_ATTENUATION_DB
            } else {
                REDUCED_MOTION_SFX_ATTENUATION_DB
            }
        } else {
            0.0
        };
        let gain_db = sanitize_gain_db(kind.base_gain_db() + rm_atten_db);
        let effective_linear_gain = (db_to_linear(gain_db) * safe_intensity).clamp(0.0, 1.0);

        let duration_ms = kind.default_duration_ms(reduced_motion);
        let attack_ms = kind.attack_ms(reduced_motion).min(duration_ms);
        let decay_ms = duration_ms.saturating_sub(attack_ms);
        let sample_rate_hz = DEFAULT_SAMPLE_RATE_HZ;
        let frame_count =
            (((u64::from(duration_ms) * u64::from(sample_rate_hz)) / 1_000) as usize).max(1);

        let raw_start = kind.start_freq_hz() * pitch_scale;
        let raw_end = kind.end_freq_hz() * pitch_scale;
        let end_freq_hz = if reduced_motion {
            // Soften frequency sweep span under reduced motion.
            raw_start + (raw_end - raw_start) * REDUCED_MOTION_SFX_SPEED_SCALE
        } else {
            raw_end
        };

        let base_noise = kind.base_noise_mix();
        let noise_mix = if reduced_motion {
            (base_noise * 0.35).clamp(0.0, 1.0)
        } else {
            base_noise.clamp(0.0, 1.0)
        };

        let synth_mode = match kind {
            KineticUiSfxKind::HoverTick => KineticSfxSynthMode::SineTick,
            KineticUiSfxKind::TabWhip => KineticSfxSynthMode::SweptWhoosh,
            KineticUiSfxKind::ConfirmSlash => KineticSfxSynthMode::SlashAccent,
            KineticUiSfxKind::BackCancel => KineticSfxSynthMode::DescendingSweep,
            KineticUiSfxKind::FlashInvert => KineticSfxSynthMode::TransientFlash,
        };

        let seed_payload = format!(
            "kinetic:{}:{:.4}:{:.4}:{}",
            kind.as_str(),
            safe_pan,
            safe_intensity,
            u8::from(reduced_motion)
        );
        let noise_seed = fnv1a_bytes(seed_payload.as_bytes());

        Self {
            kind,
            pan: safe_pan,
            intensity: safe_intensity,
            pitch_scale,
            gain_db,
            reduced_motion,
            duration_ms,
            left_gain,
            right_gain,
            effective_linear_gain,
            trigger: KineticSfxPcmTrigger {
                synth_mode,
                sample_rate_hz,
                frame_count,
                start_freq_hz: raw_start,
                end_freq_hz,
                attack_ms,
                decay_ms,
                noise_mix,
                noise_seed,
            },
        }
    }

    /// Returns a copy of this cue targeting a custom sample rate in `[8_000, 96_000]`.
    pub fn with_sample_rate(mut self, sample_rate_hz: u32) -> Result<Self, AudioPlaybackError> {
        if !(8_000..=96_000).contains(&sample_rate_hz) {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!("sample_rate_hz {sample_rate_hz} out of [8000, 96000]"),
            });
        }
        self.trigger.sample_rate_hz = sample_rate_hz;
        self.trigger.frame_count =
            (((u64::from(self.duration_ms) * u64::from(sample_rate_hz)) / 1_000) as usize).max(1);
        Ok(self)
    }

    /// Validates all numeric bounds and the constant-power stereo pan identity.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let pan_ok = self.pan.is_finite() && (-1.0..=1.0).contains(&self.pan);
        let intensity_ok = self.intensity.is_finite() && (0.0..=1.0).contains(&self.intensity);
        let pitch_ok = self.pitch_scale.is_finite()
            && (MIN_PITCH_SCALE..=MAX_PITCH_SCALE).contains(&self.pitch_scale);
        let gain_ok = self.gain_db.is_finite() && (MIN_GAIN_DB..=0.0).contains(&self.gain_db);
        let power = self.left_gain * self.left_gain + self.right_gain * self.right_gain;
        let power_ok = self.left_gain.is_finite()
            && self.right_gain.is_finite()
            && (power - 1.0).abs() <= 1.0e-4;
        let linear_ok = self.effective_linear_gain.is_finite()
            && (0.0..=1.0).contains(&self.effective_linear_gain);
        let trigger_ok = (8_000..=96_000).contains(&self.trigger.sample_rate_hz)
            && self.trigger.frame_count > 0
            && self.trigger.start_freq_hz.is_finite()
            && self.trigger.start_freq_hz > 0.0
            && self.trigger.end_freq_hz.is_finite()
            && self.trigger.end_freq_hz > 0.0
            && self.trigger.noise_mix.is_finite()
            && (0.0..=1.0).contains(&self.trigger.noise_mix);
        pan_ok && intensity_ok && pitch_ok && gain_ok && power_ok && linear_ok && trigger_ok
    }

    /// Validates this cue, returning a typed error if any invariant fails.
    pub fn validate(&self) -> Result<(), AudioPlaybackError> {
        if !self.is_valid() {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!("invalid kinetic SFX cue for `{}`", self.kind.as_str()),
            });
        }
        Ok(())
    }
}

/// Rendered deterministic stereo kinetic UI SFX payload and verification metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedKineticSfx {
    /// Source cue descriptor.
    pub cue: KineticSfxCue,
    /// Interleaved stereo `f32` samples (`[L0, R0, ...]`) in `[-1.0, 1.0]`.
    pub pcm_f32: Vec<f32>,
    /// Interleaved stereo 16-bit signed PCM samples.
    pub pcm_i16: Vec<i16>,
    /// Verified 44-byte-header RIFF/WAVE payload.
    pub wav_bytes: Vec<u8>,
    /// Deterministic FNV-1a 64-bit checksum of `wav_bytes`.
    pub wav_fnv1a_checksum: u64,
    /// Peak absolute sample amplitude across both channels.
    pub peak_amplitude: f32,
    /// Left-channel RMS energy.
    pub left_rms: f32,
    /// Right-channel RMS energy.
    pub right_rms: f32,
    /// Number of clipped samples (`>= 1.0`). Target `0`.
    pub clipped_samples: usize,
    /// Number of non-finite (`NaN`/`Inf`) samples. Target `0`.
    pub nan_or_inf_samples: usize,
}

/// Sanitizes a stereo pan input (`NaN`/`Inf` -> `0.0`), clamping strictly to `[-1.0, 1.0]`.
#[must_use]
pub fn sanitize_pan(pan: f32) -> f32 {
    if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// Sanitizes a normalized cue intensity (`NaN`/`Inf` -> `0.0`), clamping strictly to `[0.0, 1.0]`.
#[must_use]
pub fn sanitize_intensity(intensity: f32) -> f32 {
    if intensity.is_finite() {
        intensity.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Sanitizes a pitch scale multiplier into `[MIN_PITCH_SCALE, MAX_PITCH_SCALE]`.
#[must_use]
pub fn sanitize_pitch_scale(pitch_scale: f32) -> f32 {
    if pitch_scale.is_finite() {
        pitch_scale.clamp(MIN_PITCH_SCALE, MAX_PITCH_SCALE)
    } else {
        1.0
    }
}

/// Sanitizes a gain attenuation in decibels into `[MIN_GAIN_DB, 0.0]`.
#[must_use]
pub fn sanitize_gain_db(gain_db: f32) -> f32 {
    if gain_db.is_finite() {
        gain_db.clamp(MIN_GAIN_DB, 0.0)
    } else {
        MIN_GAIN_DB
    }
}

/// Computes constant-power stereo panning gains `(left_gain, right_gain)` for `pan` in `[-1.0, 1.0]`.
///
/// Guarantees `left_gain^2 + right_gain^2 == 1.0` across the entire clamped domain.
#[must_use]
pub fn constant_power_pan_gains(pan: f32) -> (f32, f32) {
    let norm = (sanitize_pan(pan) + 1.0) * 0.5;
    let (l, r) = equal_power_crossfade_gains(norm);
    (l.clamp(0.0, 1.0), r.clamp(0.0, 1.0))
}

/// Computes a stereo pan value from a horizontal camera yaw sweep delta in degrees.
#[must_use]
pub fn pan_from_yaw_delta_deg(yaw_delta_deg: f32) -> f32 {
    if !yaw_delta_deg.is_finite() {
        return 0.0;
    }
    (yaw_delta_deg / 180.0).clamp(-1.0, 1.0)
}

/// Synthesizes a deterministic stereo PCM buffer and verified RIFF/WAV payload for `cue`.
pub fn synthesize_kinetic_sfx_pcm(
    cue: &KineticSfxCue,
) -> Result<RenderedKineticSfx, AudioPlaybackError> {
    cue.validate()?;

    let trig = &cue.trigger;
    let frames = trig.frame_count;
    let sr = trig.sample_rate_hz as f32;
    let attack_frames =
        (((u64::from(trig.attack_ms) * u64::from(trig.sample_rate_hz)) / 1_000) as usize).max(1);
    let total_dur_f = frames.max(1) as f32;

    let mut pcm_f32 = Vec::with_capacity(frames * 2);
    let mut pcm_i16 = Vec::with_capacity(frames * 2);
    let mut peak_amplitude = 0.0_f32;
    let mut sum_sq_l = 0.0_f64;
    let mut sum_sq_r = 0.0_f64;
    let mut clipped_samples = 0_usize;
    let mut nan_or_inf_samples = 0_usize;

    let mut phase = 0.0_f32;
    let mut noise_state = trig.noise_seed ^ 0x9e37_79b9_7f4a_7c15;

    for frame in 0..frames {
        let progress = frame as f32 / total_dur_f;
        let freq = trig.start_freq_hz + (trig.end_freq_hz - trig.start_freq_hz) * progress;
        phase += TAU * freq / sr;

        let attack = (frame as f32 / attack_frames as f32).clamp(0.0, 1.0);
        let decay_t = if frame >= attack_frames {
            let rem = frames.saturating_sub(attack_frames).max(1) as f32;
            ((frame - attack_frames) as f32 / rem).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let decay = (1.0 - decay_t).powi(2);
        let env = attack * decay;

        let tone = match trig.synth_mode {
            KineticSfxSynthMode::SineTick => phase.sin(),
            KineticSfxSynthMode::SweptWhoosh => 0.6 * phase.sin() + 0.4 * (0.5 * phase).sin(),
            KineticSfxSynthMode::SlashAccent => 0.65 * phase.sin() + 0.35 * (2.0 * phase).sin(),
            KineticSfxSynthMode::DescendingSweep => 0.75 * phase.sin() + 0.25 * (1.5 * phase).sin(),
            KineticSfxSynthMode::TransientFlash => {
                0.5 * phase.sin() + 0.3 * (2.5 * phase).sin() + 0.2 * (3.0 * phase).sin()
            }
        };

        // Deterministic xorshift64-derived noise in [-1.0, 1.0].
        noise_state ^= noise_state >> 12;
        noise_state ^= noise_state << 25;
        noise_state ^= noise_state >> 27;
        let noise_bits = noise_state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        let noise = ((noise_bits >> 40) as f32 / ((1_u32 << 24) as f32)) * 2.0 - 1.0;

        let mono = (tone * (1.0 - trig.noise_mix) + noise * trig.noise_mix)
            * env
            * cue.effective_linear_gain;

        let left = soft_knee_limit(mono * cue.left_gain);
        let right = soft_knee_limit(mono * cue.right_gain);

        for (idx, sample) in [left, right].into_iter().enumerate() {
            if !sample.is_finite() {
                nan_or_inf_samples += 1;
            } else if sample.abs() >= 1.0 {
                clipped_samples += 1;
            }
            let clamped = sample.clamp(-1.0, 1.0);
            peak_amplitude = peak_amplitude.max(clamped.abs());
            if idx == 0 {
                sum_sq_l += f64::from(clamped) * f64::from(clamped);
            } else {
                sum_sq_r += f64::from(clamped) * f64::from(clamped);
            }
            pcm_f32.push(clamped);
            pcm_i16.push((clamped * f32::from(i16::MAX)).round() as i16);
        }
    }

    let wav_bytes = encode_wav_pcm_s16le(&pcm_i16, trig.sample_rate_hz, DEFAULT_CHANNELS)?;
    let _header = parse_and_verify_wav_header(&wav_bytes)?;
    let wav_fnv1a_checksum = fnv1a_bytes(&wav_bytes);
    let denom = frames.max(1) as f64;
    let left_rms = (sum_sq_l / denom).sqrt() as f32;
    let right_rms = (sum_sq_r / denom).sqrt() as f32;

    Ok(RenderedKineticSfx {
        cue: cue.clone(),
        pcm_f32,
        pcm_i16,
        wav_bytes,
        wav_fnv1a_checksum,
        peak_amplitude,
        left_rms,
        right_rms,
        clipped_samples,
        nan_or_inf_samples,
    })
}
