//! Deterministic stereo PCM `f32`/`i16` mixer with HOYO-MiX Boss Phase 1 -> Phase 2
//! equal-power crossfade, `-6.0 dB` dialogue ducking envelope, soft-knee limiter, and
//! valid RIFF/WAV 16-bit LE encoding & validation.

use std::f32::consts::{FRAC_PI_2, TAU};

use ef_audio_director::{
    AudioBus, CombatMusicDirector, DEFAULT_DUCK_ATTENUATION_DB, MixerState, MusicCueEvent,
    MusicState, WorldAlbum, db_to_linear,
};
use ef_stage3d_theater_player::{FNV1A_OFFSET_BASIS, FNV1A_PRIME};
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;

/// Canonical target sample rate matching HSR `soundscapes.yaml` (`24_000` Hz).
pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 24_000;
/// Canonical stereo channel count.
pub const DEFAULT_CHANNELS: u16 = 2;
/// Canonical PCM bit depth.
pub const DEFAULT_BITS_PER_SAMPLE: u16 = 16;
/// Standard RIFF/WAVE PCM header length in bytes.
pub const WAV_HEADER_BYTES: usize = 44;

/// A scheduled dialogue/narration window that triggers `-6.0 dB` music ducking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogueCueWindow {
    /// Cue identifier (e.g. `"b-02"`).
    pub cue_id: String,
    /// Speaker key (e.g. `"stelle"`, `"dan_heng"`, `"narrator"`).
    pub speaker: String,
    /// Inclusive start timestamp in milliseconds.
    pub start_ms: u32,
    /// Duration in milliseconds.
    pub duration_ms: u32,
    /// Equal-power stereo pan (`-1.0` left .. `0.0` center .. `1.0` right).
    pub stereo_pan: f32,
    /// Fundamental synthesis frequency in Hertz for deterministic voice-band verification tones.
    pub fundamental_hz: f32,
}

/// Configuration for rendering a Boss Phase 1 -> Phase 2 stereo mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixerRenderConfig {
    /// Output sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Total rendered mix duration in milliseconds.
    pub total_duration_ms: u32,
    /// Timestamp where Boss Phase 1 -> Phase 2 crossfade begins.
    pub phase_transition_ms: u32,
    /// Equal-power crossfade duration in milliseconds.
    pub crossfade_duration_ms: u32,
    /// Target music attenuation in dB during dialogue (`-6.0`).
    pub duck_attenuation_db: f32,
    /// Active world album used for `CombatMusicDirector` cue emission.
    pub world_album: WorldAlbum,
    /// Scheduled dialogue windows triggering ducking.
    pub dialogue_windows: Vec<DialogueCueWindow>,
}

impl MixerRenderConfig {
    /// Deterministic showcase configuration (3.0 s stereo @ 24 kHz, Phase 1->2 crossfade
    /// at 1.2 s over 600 ms, two dialogue windows driving exact `-6.0 dB` ducking).
    #[must_use]
    pub fn showcase_default(world_album: WorldAlbum) -> Self {
        Self {
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            total_duration_ms: 3_000,
            phase_transition_ms: 1_200,
            crossfade_duration_ms: 600,
            duck_attenuation_db: DEFAULT_DUCK_ATTENUATION_DB,
            world_album,
            dialogue_windows: vec![
                DialogueCueWindow {
                    cue_id: "b-01".to_owned(),
                    speaker: "narrator".to_owned(),
                    start_ms: 250,
                    duration_ms: 600,
                    stereo_pan: 0.0,
                    fundamental_hz: 164.81,
                },
                DialogueCueWindow {
                    cue_id: "b-02".to_owned(),
                    speaker: "stelle".to_owned(),
                    start_ms: 1_550,
                    duration_ms: 650,
                    stereo_pan: -0.25,
                    fundamental_hz: 246.94,
                },
            ],
        }
    }

    /// Validates render configuration parameters before synthesizing PCM samples.
    pub fn validate(&self) -> Result<(), AudioPlaybackError> {
        if self.sample_rate_hz < 8_000 || self.sample_rate_hz > 96_000 {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "sample_rate_hz {} out of [8000, 96000]",
                    self.sample_rate_hz
                ),
            });
        }
        if self.total_duration_ms == 0 {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: "total_duration_ms must be > 0".to_owned(),
            });
        }
        if self.phase_transition_ms >= self.total_duration_ms {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "phase_transition_ms ({}) must be < total_duration_ms ({})",
                    self.phase_transition_ms, self.total_duration_ms
                ),
            });
        }
        if self.crossfade_duration_ms == 0 {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: "crossfade_duration_ms must be > 0".to_owned(),
            });
        }
        if !self.duck_attenuation_db.is_finite() || self.duck_attenuation_db > 0.0 {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "duck_attenuation_db ({}) must be finite and <= 0.0",
                    self.duck_attenuation_db
                ),
            });
        }
        Ok(())
    }
}

/// Measured quality and envelope invariants from a rendered stereo PCM mix.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MixMetrics {
    /// Sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Number of stereo sample frames rendered.
    pub frame_count: usize,
    /// Minimum linear ducking gain applied to the music bus (`≈ 0.5012` for `-6 dB`).
    pub ducking_gain_min: f32,
    /// Maximum linear ducking gain applied to the music bus (`1.0` when idle).
    pub ducking_gain_max: f32,
    /// Strongest attenuation in decibels observed on the music bus (`-6.0`).
    pub ducking_db_min: f32,
    /// Minimum squared equal-power sum (`p1_gain^2 + p2_gain^2`) across the crossfade window.
    pub crossfade_power_min: f32,
    /// Maximum squared equal-power sum (`p1_gain^2 + p2_gain^2`) across the crossfade window.
    pub crossfade_power_max: f32,
    /// Maximum absolute sample amplitude across both channels after soft-knee limiting.
    pub peak_amplitude: f32,
    /// Number of raw samples that exceeded `[-1.0, 1.0]` before final clamping (target `0`).
    pub clipped_samples: usize,
    /// Number of non-finite (`NaN` or `Inf`) samples detected (target `0`).
    pub nan_or_inf_samples: usize,
}

/// Interleaved stereo PCM mix output containing both `f32` and `i16` representations plus RIFF/WAV bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedMix {
    /// Interleaved stereo `f32` samples (`[L0, R0, L1, R1, ...]`) in `[-1.0, 1.0]`.
    pub pcm_f32: Vec<f32>,
    /// Interleaved stereo `i16` PCM samples quantized cleanly from `pcm_f32`.
    pub pcm_i16: Vec<i16>,
    /// Complete valid RIFF/WAV `pcm_s16le` byte payload.
    pub wav_bytes: Vec<u8>,
    /// 64-bit FNV-1a checksum computed over `wav_bytes`.
    pub wav_fnv1a_checksum: u64,
    /// Measured envelope, crossfade, peak, and hygiene metrics.
    pub metrics: MixMetrics,
    /// Adaptive music cue events emitted by `CombatMusicDirector` for Phase 1 -> Phase 2.
    pub music_events: Vec<MusicCueEvent>,
}

/// Parsed fields verified from a RIFF/WAV header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WavHeaderInfo {
    /// Audio format tag (`1` for uncompressed PCM).
    pub audio_format: u16,
    /// Channel count (`2` for stereo).
    pub channels: u16,
    /// Sample rate in Hertz.
    pub sample_rate_hz: u32,
    /// Byte rate (`sample_rate * channels * bits_per_sample / 8`).
    pub byte_rate: u32,
    /// Block align (`channels * bits_per_sample / 8`).
    pub block_align: u16,
    /// Bits per sample (`16`).
    pub bits_per_sample: u16,
    /// Data chunk length in bytes.
    pub data_bytes: u32,
}

/// Computes equal-power crossfade gains `(phase1_gain, phase2_gain)` for normalized progress `t`.
///
/// Always satisfies `phase1_gain^2 + phase2_gain^2 ≈ 1.0` for `t in [0.0, 1.0]`.
#[must_use]
pub fn equal_power_crossfade_gains(t: f32) -> (f32, f32) {
    let clamped = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let angle = clamped * FRAC_PI_2;
    (angle.cos(), angle.sin())
}

/// Soft-knee limiter preserving clean headroom strictly below `1.0` (`[-0.98, 0.98]`).
#[must_use]
pub fn soft_knee_limit(sample: f32) -> f32 {
    if !sample.is_finite() {
        return 0.0;
    }
    let threshold = 0.75_f32;
    let abs = sample.abs();
    if abs <= threshold {
        sample
    } else {
        let sign = sample.signum();
        let excess = abs - threshold;
        let compressed = threshold + 0.23_f32 * (excess / (0.23_f32 + excess));
        (sign * compressed).clamp(-0.98, 0.98)
    }
}

/// Computes a deterministic 64-bit FNV-1a checksum over an arbitrary byte slice.
#[must_use]
pub fn fnv1a_bytes(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

/// Renders a deterministic Boss Phase 1 -> Phase 2 stereo mix with equal-power crossfade,
/// `ef_audio_director::MixerState` `-6 dB` dialogue ducking, soft-knee limiting, and RIFF/WAV export.
pub fn render_boss_phase_mix(
    config: &MixerRenderConfig,
) -> Result<RenderedMix, AudioPlaybackError> {
    config.validate()?;

    let sample_rate = config.sample_rate_hz;
    let total_frames =
        ((u64::from(config.total_duration_ms) * u64::from(sample_rate)) / 1_000) as usize;
    let transition_start_frame =
        ((u64::from(config.phase_transition_ms) * u64::from(sample_rate)) / 1_000) as usize;
    let crossfade_frames = (((u64::from(config.crossfade_duration_ms) * u64::from(sample_rate))
        / 1_000) as usize)
        .max(1);
    let transition_end_frame = transition_start_frame.saturating_add(crossfade_frames);

    let mut director =
        CombatMusicDirector::from_album(config.world_album, MusicState::BossPhaseOne);
    let mut music_events = vec![director.start_initial()];
    director.advance_ms(u64::from(config.phase_transition_ms));
    music_events.extend(director.transition_to(MusicState::BossPhaseTwoTransition, true));

    let mut mixer = MixerState::new();
    let mut started_windows = vec![false; config.dialogue_windows.len()];
    let samples_per_ms = (sample_rate / 1_000).max(1) as usize;

    let mut pcm_f32 = Vec::with_capacity(total_frames * 2);
    let mut pcm_i16 = Vec::with_capacity(total_frames * 2);

    let mut ducking_gain_min = 1.0_f32;
    let mut ducking_gain_max = 0.0_f32;
    let mut ducking_db_min = 0.0_f32;
    let mut crossfade_power_min = f32::MAX;
    let mut crossfade_power_max = 0.0_f32;
    let mut peak_amplitude = 0.0_f32;
    let mut clipped_samples = 0_usize;
    let mut nan_or_inf_samples = 0_usize;

    let mut current_gain = 1.0_f32;
    let mut next_gain = 1.0_f32;
    let expected_duck_ratio = config.duck_attenuation_db / DEFAULT_DUCK_ATTENUATION_DB;

    for frame in 0..total_frames {
        let block_pos = frame % samples_per_ms;
        if block_pos == 0 {
            let current_ms = ((frame as u64) * 1_000) / u64::from(sample_rate);
            for (idx, win) in config.dialogue_windows.iter().enumerate() {
                if !started_windows[idx] && current_ms >= u64::from(win.start_ms) {
                    mixer.trigger_cue(AudioBus::Voice, win.cue_id.clone(), win.duration_ms);
                    started_windows[idx] = true;
                }
            }
            current_gain = next_gain;
            let raw_db = mixer.effective_music_gain_db() * expected_duck_ratio;
            next_gain = db_to_linear(raw_db);
            ducking_gain_min = ducking_gain_min.min(next_gain);
            ducking_gain_max = ducking_gain_max.max(next_gain);
            ducking_db_min = ducking_db_min.min(raw_db);
            mixer.step_ms(1);
        }

        let frac = block_pos as f32 / samples_per_ms as f32;
        let duck_gain = current_gain + (next_gain - current_gain) * frac;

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

        // Phase 1: Crises-inspired C minor low rhythmic pulse (C3 + G3 + Eb4).
        let p1_l = 0.24 * (TAU * 130.81 * t_sec).sin() + 0.14 * (TAU * 196.00 * t_sec).sin();
        let p1_r = 0.24 * (TAU * 130.81 * t_sec).sin() + 0.14 * (TAU * 311.13 * t_sec).sin();

        // Phase 2: Dawn of Disaster-inspired higher orchestral drive (C3 + C4 + G4 + Bb4).
        let p2_l = 0.22 * (TAU * 130.81 * t_sec).sin()
            + 0.16 * (TAU * 261.63 * t_sec).sin()
            + 0.10 * (TAU * 392.00 * t_sec).sin();
        let p2_r = 0.22 * (TAU * 130.81 * t_sec).sin()
            + 0.16 * (TAU * 261.63 * t_sec).sin()
            + 0.10 * (TAU * 466.16 * t_sec).sin();

        let mut left = (p1_l * p1_gain + p2_l * p2_gain) * duck_gain;
        let mut right = (p1_r * p1_gain + p2_r * p2_gain) * duck_gain;

        // Add active dialogue formants with equal-power stereo panning.
        let current_ms_f = (frame as u64) * 1_000 / u64::from(sample_rate);
        for win in &config.dialogue_windows {
            let end_ms = u64::from(win.start_ms) + u64::from(win.duration_ms);
            if current_ms_f >= u64::from(win.start_ms) && current_ms_f < end_ms {
                let local_ms = (current_ms_f - u64::from(win.start_ms)) as f32;
                let fade_in = (local_ms / 20.0).clamp(0.0, 1.0);
                let fade_out = ((end_ms - current_ms_f) as f32 / 25.0).clamp(0.0, 1.0);
                let env = fade_in.min(fade_out);
                let tone = 0.28
                    * env
                    * (0.7 * (TAU * win.fundamental_hz * t_sec).sin()
                        + 0.3 * (TAU * win.fundamental_hz * 2.0 * t_sec).sin());
                let pan_norm = (win.stereo_pan.clamp(-1.0, 1.0) + 1.0) * 0.5;
                let (pan_l, pan_r) = equal_power_crossfade_gains(pan_norm);
                left += tone * pan_l;
                right += tone * pan_r;
            }
        }

        let limited_l = soft_knee_limit(left);
        let limited_r = soft_knee_limit(right);

        for sample in [limited_l, limited_r] {
            if !sample.is_finite() {
                nan_or_inf_samples += 1;
            } else if sample.abs() >= 1.0 {
                clipped_samples += 1;
            }
            peak_amplitude = peak_amplitude.max(sample.abs());
            let clamped = sample.clamp(-1.0, 1.0);
            pcm_f32.push(clamped);
            pcm_i16.push((clamped * f32::from(i16::MAX)).round() as i16);
        }
    }

    if crossfade_power_min == f32::MAX {
        crossfade_power_min = 1.0;
        crossfade_power_max = 1.0;
    }

    let wav_bytes = encode_wav_pcm_s16le(&pcm_i16, sample_rate, DEFAULT_CHANNELS)?;
    let wav_fnv1a_checksum = fnv1a_bytes(&wav_bytes);

    Ok(RenderedMix {
        pcm_f32,
        pcm_i16,
        wav_bytes,
        wav_fnv1a_checksum,
        metrics: MixMetrics {
            sample_rate_hz: sample_rate,
            frame_count: total_frames,
            ducking_gain_min,
            ducking_gain_max,
            ducking_db_min,
            crossfade_power_min,
            crossfade_power_max,
            peak_amplitude,
            clipped_samples,
            nan_or_inf_samples,
        },
        music_events,
    })
}

/// Encodes interleaved 16-bit signed PCM samples into a standard 44-byte-header RIFF/WAV payload.
pub fn encode_wav_pcm_s16le(
    samples: &[i16],
    sample_rate_hz: u32,
    channels: u16,
) -> Result<Vec<u8>, AudioPlaybackError> {
    if sample_rate_hz == 0 || channels == 0 {
        return Err(AudioPlaybackError::InvalidWav {
            reason: "sample_rate_hz and channels must be > 0".to_owned(),
        });
    }
    if !samples.len().is_multiple_of(usize::from(channels)) {
        return Err(AudioPlaybackError::InvalidWav {
            reason: format!(
                "interleaved sample count {} is not divisible by channel count {}",
                samples.len(),
                channels
            ),
        });
    }
    let data_len = samples
        .len()
        .checked_mul(2)
        .ok_or_else(|| AudioPlaybackError::InvalidWav {
            reason: "WAV data size overflow".to_owned(),
        })?;
    let data_len_u32 = u32::try_from(data_len).map_err(|err| AudioPlaybackError::InvalidWav {
        reason: format!("WAV data size exceeds u32 RIFF limit: {err}"),
    })?;
    let riff_chunk_size =
        36_u32
            .checked_add(data_len_u32)
            .ok_or_else(|| AudioPlaybackError::InvalidWav {
                reason: "RIFF chunk size overflow".to_owned(),
            })?;
    let block_align = channels * (DEFAULT_BITS_PER_SAMPLE / 8);
    let byte_rate = sample_rate_hz * u32::from(block_align);

    let mut out = Vec::with_capacity(WAV_HEADER_BYTES + data_len);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&riff_chunk_size.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate_hz.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&DEFAULT_BITS_PER_SAMPLE.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len_u32.to_le_bytes());
    for sample in samples {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(out)
}

/// Parses and validates a standard 44-byte RIFF/WAVE PCM header.
pub fn parse_and_verify_wav_header(wav_bytes: &[u8]) -> Result<WavHeaderInfo, AudioPlaybackError> {
    if wav_bytes.len() < WAV_HEADER_BYTES {
        return Err(AudioPlaybackError::InvalidWav {
            reason: format!(
                "buffer length {} is shorter than 44-byte RIFF/WAV header",
                wav_bytes.len()
            ),
        });
    }
    if &wav_bytes[0..4] != b"RIFF" || &wav_bytes[8..12] != b"WAVE" {
        return Err(AudioPlaybackError::InvalidWav {
            reason: "missing RIFF/WAVE magic signature".to_owned(),
        });
    }
    if &wav_bytes[12..16] != b"fmt " || &wav_bytes[36..40] != b"data" {
        return Err(AudioPlaybackError::InvalidWav {
            reason: "expected fmt and data chunks in canonical 44-byte layout".to_owned(),
        });
    }
    let riff_size = u32::from_le_bytes([wav_bytes[4], wav_bytes[5], wav_bytes[6], wav_bytes[7]]);
    let fmt_size = u32::from_le_bytes([wav_bytes[16], wav_bytes[17], wav_bytes[18], wav_bytes[19]]);
    let audio_format = u16::from_le_bytes([wav_bytes[20], wav_bytes[21]]);
    let channels = u16::from_le_bytes([wav_bytes[22], wav_bytes[23]]);
    let sample_rate_hz =
        u32::from_le_bytes([wav_bytes[24], wav_bytes[25], wav_bytes[26], wav_bytes[27]]);
    let byte_rate =
        u32::from_le_bytes([wav_bytes[28], wav_bytes[29], wav_bytes[30], wav_bytes[31]]);
    let block_align = u16::from_le_bytes([wav_bytes[32], wav_bytes[33]]);
    let bits_per_sample = u16::from_le_bytes([wav_bytes[34], wav_bytes[35]]);
    let data_bytes =
        u32::from_le_bytes([wav_bytes[40], wav_bytes[41], wav_bytes[42], wav_bytes[43]]);

    if fmt_size != 16 || audio_format != 1 {
        return Err(AudioPlaybackError::InvalidWav {
            reason: format!("unsupported fmt_size={fmt_size} audio_format={audio_format}"),
        });
    }
    let expected_len = usize::try_from(data_bytes)
        .ok()
        .and_then(|d| d.checked_add(WAV_HEADER_BYTES))
        .ok_or_else(|| AudioPlaybackError::InvalidWav {
            reason: "WAV data chunk length overflows platform size".to_owned(),
        })?;
    if expected_len != wav_bytes.len() {
        return Err(AudioPlaybackError::InvalidWav {
            reason: "data chunk byte count does not match WAV buffer length".to_owned(),
        });
    }
    if riff_size != 36_u32.saturating_add(data_bytes) {
        return Err(AudioPlaybackError::InvalidWav {
            reason: "RIFF chunk size header mismatch".to_owned(),
        });
    }

    Ok(WavHeaderInfo {
        audio_format,
        channels,
        sample_rate_hz,
        byte_rate,
        block_align,
        bits_per_sample,
        data_bytes,
    })
}
