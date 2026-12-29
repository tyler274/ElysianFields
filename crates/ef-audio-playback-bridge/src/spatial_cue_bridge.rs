//! Deterministic 3D spatialized gameplay and weather audio cue playback bridge.
//!
//! Synthesizes stereo 16-bit PCM/WAV audio cues for:
//! - `CardPlay`
//! - `ManaTap`
//! - `CombatAttack`
//! - `CombatBlock`
//! - `SpellStackResolve`
//! - `LightningThunder { distance_meters }`
//!
//! Enforces:
//! - Exact speed-of-sound propagation delay (`delta_t = distance_meters / 343.0`,
//!   clamped to finite physical range).
//! - Monotonic distance low-pass rolloff (`[250.0, 20_000.0]` Hz).
//! - Analytic Woodworth spherical-head ITD + constant-power ILD stereo panning.
//! - Soft-knee limited output (`peak_abs <= 1.0`, zero `NaN`/`Inf`).
//! - Verified RIFF/WAVE PCM encoding and deterministic FNV-1a digest.

use std::f32::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;
use crate::kinetic_sfx::constant_power_pan_gains;
use crate::mixer::{
    DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, encode_wav_pcm_s16le, parse_and_verify_wav_header,
    soft_knee_limit,
};
use crate::weather_audio::{
    MAX_THUNDER_DISTANCE_M, MIN_THUNDER_DISTANCE_M, SPEED_OF_SOUND_MPS, ThunderAudioEvent,
    synthesize_thunder_pcm,
};

/// Average human spherical-head radius (meters) for Woodworth ITD calculation.
pub const DEFAULT_SPATIAL_HEAD_RADIUS_M: f32 = 0.0875;

/// Minimum distance-rolled-off low-pass cutoff frequency in Hz.
pub const MIN_SPATIAL_LPF_HZ: f32 = 250.0;

/// Maximum distance-rolled-off low-pass cutoff frequency in Hz.
pub const MAX_SPATIAL_LPF_HZ: f32 = 20_000.0;

/// Maximum gameplay cue distance in meters before clamping.
pub const MAX_SPATIAL_DISTANCE_M: f32 = MAX_THUNDER_DISTANCE_M;

/// Gameplay and weather cues routed through the 3D spatial cue playback bridge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialGameplayCue {
    /// Placing or casting a card from hand.
    CardPlay,
    /// Tapping a mana source / land.
    ManaTap,
    /// Declaring an attacker across the tabletop.
    CombatAttack,
    /// Declaring a blocker intercept.
    CombatBlock,
    /// Resolving a spell or ability from the stack.
    SpellStackResolve,
    /// Atmospheric lightning strike arriving at `distance_meters / 343.0` seconds.
    LightningThunder {
        /// Distance from listener to lightning bolt in meters.
        distance_meters: f32,
    },
}

impl SpatialGameplayCue {
    /// Pure-ASCII identifier label for diagnostics and manifests.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CardPlay => "card_play",
            Self::ManaTap => "mana_tap",
            Self::CombatAttack => "combat_attack",
            Self::CombatBlock => "combat_block",
            Self::SpellStackResolve => "spell_stack_resolve",
            Self::LightningThunder { .. } => "lightning_thunder",
        }
    }

    const fn base_duration_ms(self) -> u32 {
        match self {
            Self::CardPlay => 140,
            Self::ManaTap => 90,
            Self::CombatAttack => 180,
            Self::CombatBlock => 150,
            Self::SpellStackResolve => 220,
            Self::LightningThunder { .. } => 800,
        }
    }
}

/// Deterministic input descriptor for [`synthesize_spatial_gameplay_cue`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpatialCueRequest {
    /// Gameplay or weather cue kind to synthesize.
    pub cue: SpatialGameplayCue,
    /// Source world-space position `[x, y, z]` in meters.
    pub source_pos: [f32; 3],
    /// Listener world-space position `[x, y, z]` in meters.
    pub listener_pos: [f32; 3],
    /// Listener forward unit direction `[x, y, z]` (right-handed, `+Y` up).
    pub listener_forward: [f32; 3],
    /// Target output sample rate in Hz (clamped to `[8_000, 96_000]`).
    pub sample_rate_hz: u32,
    /// When `true`, softens sharp transients and thunder crack energy.
    pub reduced_motion: bool,
    /// Deterministic PRNG seed for noise/texture layers.
    pub seed: u64,
}

impl SpatialCueRequest {
    /// Builds a default 24 kHz request for `cue` at `source_pos` with listener at origin
    /// facing `-Z`.
    #[must_use]
    pub const fn new(cue: SpatialGameplayCue, source_pos: [f32; 3]) -> Self {
        Self {
            cue,
            source_pos,
            listener_pos: [0.0, 0.0, 0.0],
            listener_forward: [0.0, 0.0, -1.0],
            sample_rate_hz: DEFAULT_SAMPLE_RATE_HZ,
            reduced_motion: false,
            seed: 0x00C0_FFEE_2026_0147,
        }
    }
}

/// Deterministic output artifact produced by [`synthesize_spatial_gameplay_cue`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialCueSynthesisResult {
    /// Cue descriptor rendered.
    pub cue: SpatialGameplayCue,
    /// Effective finite distance in meters (`<= MAX_SPATIAL_DISTANCE_M`).
    pub distance_meters: f32,
    /// Exact speed-of-sound propagation delay in seconds (`distance_meters / 343.0`).
    pub propagation_delay_s: f32,
    /// Integer sample delay corresponding to `propagation_delay_s` at `sample_rate_hz`.
    pub delay_samples: usize,
    /// Distance-attenuated low-pass filter cutoff frequency in Hz.
    pub lowpass_cutoff_hz: f32,
    /// Left-ear Woodworth ITD delay in samples.
    pub itd_left_samples: f32,
    /// Right-ear Woodworth ITD delay in samples.
    pub itd_right_samples: f32,
    /// Effective left-channel gain (`>= 0.0`, finite).
    pub gain_left: f32,
    /// Effective right-channel gain (`>= 0.0`, finite).
    pub gain_right: f32,
    /// Output sample rate in Hz.
    pub sample_rate_hz: u32,
    /// Peak absolute amplitude across all samples (`<= 1.0`).
    pub peak_abs: f32,
    /// Stereo normalized sample frames (`[left, right]`), guaranteed finite in `[-1.0, 1.0]`.
    pub pcm_samples: Vec<[f32; 2]>,
    /// Verified 44-byte-header RIFF/WAVE 16-bit signed stereo PCM bytes.
    pub wav_bytes: Vec<u8>,
    /// Deterministic 64-bit FNV-1a digest over `wav_bytes` and cue metadata.
    pub digest_fnv1a64: u64,
}

/// Computes exact clamped speed-of-sound propagation delay in seconds (`distance / 343.0`).
#[must_use]
pub fn spatial_propagation_delay_s(distance_meters: f32) -> f32 {
    let d = sanitize_distance_m(distance_meters);
    d / SPEED_OF_SOUND_MPS
}

/// Computes monotonic distance-based low-pass rolloff cutoff frequency in `[250, 20_000]` Hz.
#[must_use]
pub fn spatial_distance_lowpass_hz(distance_meters: f32) -> f32 {
    let d = sanitize_distance_m(distance_meters);
    let cutoff = MAX_SPATIAL_LPF_HZ / (1.0 + (d / 18.0).powf(0.85));
    if cutoff.is_finite() {
        cutoff.clamp(MIN_SPATIAL_LPF_HZ, MAX_SPATIAL_LPF_HZ)
    } else {
        MIN_SPATIAL_LPF_HZ
    }
}

fn sanitize_distance_m(distance_m: f32) -> f32 {
    if distance_m.is_finite() {
        distance_m.clamp(0.0, MAX_SPATIAL_DISTANCE_M)
    } else {
        0.0
    }
}

fn sanitize_pos(p: [f32; 3]) -> [f64; 3] {
    [
        if p[0].is_finite() {
            f64::from(p[0])
        } else {
            0.0
        },
        if p[1].is_finite() {
            f64::from(p[1])
        } else {
            0.0
        },
        if p[2].is_finite() {
            f64::from(p[2])
        } else {
            0.0
        },
    ]
}

fn normalize_f64(v: [f64; 3], fallback: [f64; 3]) -> [f64; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if !len_sq.is_finite() || len_sq < 1.0e-18 {
        return fallback;
    }
    let inv = len_sq.sqrt().recip();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

fn cross_f64(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot_f64(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Computes listener-relative distance, signed pan `[-1, 1]`, and Woodworth ITD delays.
fn compute_spatial_geometry(req: &SpatialCueRequest, sample_rate_hz: u32) -> (f32, f32, f32, f32) {
    let src = sanitize_pos(req.source_pos);
    let lst = sanitize_pos(req.listener_pos);
    let delta = [src[0] - lst[0], src[1] - lst[1], src[2] - lst[2]];
    let dist_f64 = (delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]).sqrt();
    let distance_m = match req.cue {
        SpatialGameplayCue::LightningThunder { distance_meters } => {
            if distance_meters.is_finite() {
                distance_meters.clamp(MIN_THUNDER_DISTANCE_M, MAX_THUNDER_DISTANCE_M)
            } else {
                1_000.0
            }
        }
        _ => {
            if dist_f64.is_finite() {
                (dist_f64 as f32).clamp(0.0, MAX_SPATIAL_DISTANCE_M)
            } else {
                0.0
            }
        }
    };

    let dir = normalize_f64(delta, [0.0, 0.0, -1.0]);
    let fwd = normalize_f64(sanitize_pos(req.listener_forward), [0.0, 0.0, -1.0]);
    let right = normalize_f64(cross_f64(fwd, [0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
    let pan = dot_f64(dir, right).clamp(-1.0, 1.0) as f32;

    let theta = pan.abs().asin().clamp(0.0, FRAC_PI_2);
    let itd_s = (DEFAULT_SPATIAL_HEAD_RADIUS_M / SPEED_OF_SOUND_MPS) * (theta + theta.sin());
    let itd_samples = itd_s * (sample_rate_hz as f32);
    // Source on right (+pan): right ear leads, left ear delayed.
    let (itd_l, itd_r) = if pan >= 0.0 {
        (itd_samples, 0.0)
    } else {
        (0.0, itd_samples)
    };
    (distance_m, pan, itd_l, itd_r)
}

fn read_delay_linear(buf: &[f32], index: usize, delay_samples: f32) -> f32 {
    if buf.is_empty() {
        return 0.0;
    }
    let d = if delay_samples.is_finite() {
        delay_samples.max(0.0)
    } else {
        0.0
    };
    let pos = (index as f32) - d;
    if pos < 0.0 {
        return 0.0;
    }
    let i0 = pos.floor() as usize;
    let frac = pos - (i0 as f32);
    let s0 = buf.get(i0).copied().unwrap_or(0.0);
    let s1 = buf.get(i0 + 1).copied().unwrap_or(s0);
    let v = s0 + (s1 - s0) * frac;
    if v.is_finite() { v } else { 0.0 }
}

fn cue_mono_sample(cue: SpatialGameplayCue, t_s: f32, dur_s: f32, seed: u64) -> f32 {
    let phase_norm = (t_s / dur_s.max(0.001)).clamp(0.0, 1.0);
    let env = (1.0 - phase_norm).powf(2.2) * (t_s / 0.004).clamp(0.0, 1.0);
    let noise_bits = seed
        .wrapping_add((t_s * 48_000.0) as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let noise = (((noise_bits >> 40) as f32) / ((1u32 << 24) as f32)) * 2.0 - 1.0;

    let raw = match cue {
        SpatialGameplayCue::CardPlay => {
            (TAU * 320.0 * t_s).sin() * 0.45 + noise * 0.35 * (1.0 - phase_norm)
        }
        SpatialGameplayCue::ManaTap => {
            let f = 660.0 + 180.0 * (1.0 - phase_norm);
            (TAU * f * t_s).sin() * 0.55 + (TAU * f * 2.0 * t_s).sin() * 0.2
        }
        SpatialGameplayCue::CombatAttack => {
            let sweep = 210.0 - 120.0 * phase_norm;
            (TAU * sweep * t_s).sin() * 0.6 + noise * 0.4
        }
        SpatialGameplayCue::CombatBlock => {
            (TAU * 155.0 * t_s).sin() * 0.55 + (TAU * 410.0 * t_s).sin() * 0.25 + noise * 0.35
        }
        SpatialGameplayCue::SpellStackResolve => {
            let f1 = 440.0 + 220.0 * phase_norm;
            let f2 = 660.0 + 110.0 * (1.0 - phase_norm);
            (TAU * f1 * t_s).sin() * 0.4 + (TAU * f2 * t_s).sin() * 0.35
        }
        SpatialGameplayCue::LightningThunder { .. } => 0.0,
    };
    raw * env
}

/// Synthesizes a deterministic 3D spatialized gameplay or weather cue with exact
/// speed-of-sound propagation delay, distance low-pass rolloff, binaural Woodworth ITD+ILD
/// panning, soft-knee peak limiting (`<= 1.0`), and verified RIFF/WAVE PCM encoding.
pub fn synthesize_spatial_gameplay_cue(
    req: &SpatialCueRequest,
) -> Result<SpatialCueSynthesisResult, AudioPlaybackError> {
    let sample_rate_hz = req.sample_rate_hz.clamp(8_000, 96_000);
    let (distance_m, pan, itd_l, itd_r) = compute_spatial_geometry(req, sample_rate_hz);
    let propagation_delay_s = distance_m / SPEED_OF_SOUND_MPS;
    let delay_samples = (propagation_delay_s * (sample_rate_hz as f32)).round() as usize;
    let lowpass_cutoff_hz = spatial_distance_lowpass_hz(distance_m);

    let (base_gl, base_gr) = constant_power_pan_gains(pan);
    let ild_atten = 1.0 - 0.35 * pan.abs();
    let (gain_left, gain_right) = if pan >= 0.0 {
        ((base_gl * ild_atten).max(0.0), base_gr.max(0.0))
    } else {
        (base_gl.max(0.0), (base_gr * ild_atten).max(0.0))
    };

    let (pcm_samples, wav_bytes, actual_sr, peak_abs) = match req.cue {
        SpatialGameplayCue::LightningThunder { .. } => {
            let ev = ThunderAudioEvent::from_distance(distance_m, 0.9, pan);
            let rendered = synthesize_thunder_pcm(
                &ev,
                req.cue.base_duration_ms(),
                req.reduced_motion,
                req.seed,
            )?;
            let mut frames = Vec::with_capacity(rendered.frame_count);
            let mut peak = 0.0_f32;
            for &[pl, pr] in rendered.pcm_f32.as_chunks::<2>().0 {
                let l = soft_knee_limit(pl).clamp(-1.0, 1.0);
                let r = soft_knee_limit(pr).clamp(-1.0, 1.0);
                peak = peak.max(l.abs()).max(r.abs());
                frames.push([l, r]);
            }
            (frames, rendered.wav_bytes, rendered.sample_rate_hz, peak)
        }
        _ => {
            let dur_ms = req.cue.base_duration_ms();
            let frame_count = ((sample_rate_hz as u64) * (dur_ms as u64) / 1_000).max(1) as usize;
            let dur_s = (frame_count as f32) / (sample_rate_hz as f32);
            let dist_atten = 1.0 / (1.0 + distance_m / 25.0);
            let motion_scale = if req.reduced_motion { 0.70 } else { 1.0 };

            // First-order RC low-pass coefficient from distance cutoff.
            let dt = 1.0 / (sample_rate_hz as f32);
            let rc = 1.0 / (TAU * lowpass_cutoff_hz.max(MIN_SPATIAL_LPF_HZ));
            let alpha = (dt / (rc + dt)).clamp(0.01, 1.0);
            let mut lpf = 0.0_f32;

            let mut mono = Vec::with_capacity(frame_count);
            for i in 0..frame_count {
                let t_s = (i as f32) / (sample_rate_hz as f32);
                let raw =
                    cue_mono_sample(req.cue, t_s, dur_s, req.seed) * dist_atten * motion_scale;
                lpf += alpha * (raw - lpf);
                mono.push(if lpf.is_finite() { lpf } else { 0.0 });
            }

            let mut frames = Vec::with_capacity(frame_count);
            let mut pcm_i16 = Vec::with_capacity(frame_count * 2);
            let mut peak = 0.0_f32;
            for i in 0..frame_count {
                let l_raw = read_delay_linear(&mono, i, itd_l) * gain_left;
                let r_raw = read_delay_linear(&mono, i, itd_r) * gain_right;
                let l = soft_knee_limit(l_raw).clamp(-1.0, 1.0);
                let r = soft_knee_limit(r_raw).clamp(-1.0, 1.0);
                peak = peak.max(l.abs()).max(r.abs());
                frames.push([l, r]);
                pcm_i16.push((l * 32_767.0).round() as i16);
                pcm_i16.push((r * 32_767.0).round() as i16);
            }
            let wav = encode_wav_pcm_s16le(&pcm_i16, sample_rate_hz, DEFAULT_CHANNELS)?;
            let _ = parse_and_verify_wav_header(&wav)?;
            (frames, wav, sample_rate_hz, peak)
        }
    };

    let mut digest_input = Vec::with_capacity(wav_bytes.len() + 32);
    digest_input.extend_from_slice(req.cue.label().as_bytes());
    digest_input.extend_from_slice(&distance_m.to_le_bytes());
    digest_input.extend_from_slice(&propagation_delay_s.to_le_bytes());
    digest_input.extend_from_slice(&lowpass_cutoff_hz.to_le_bytes());
    digest_input.extend_from_slice(&wav_bytes);
    let digest_fnv1a64 = ef_core::digest::fnv1a_64(&digest_input);

    Ok(SpatialCueSynthesisResult {
        cue: req.cue,
        distance_meters: distance_m,
        propagation_delay_s,
        delay_samples,
        lowpass_cutoff_hz,
        itd_left_samples: itd_l,
        itd_right_samples: itd_r,
        gain_left,
        gain_right,
        sample_rate_hz: actual_sr,
        peak_abs,
        pcm_samples,
        wav_bytes,
        digest_fnv1a64,
    })
}
