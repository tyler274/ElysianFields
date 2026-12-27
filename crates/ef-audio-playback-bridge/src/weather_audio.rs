//! Deterministic 24 kHz stereo procedural dynamic weather audio synthesis.
//!
//! Provides pure-Rust, `wasm32`-clean, zero-unsafe synthesizers for:
//! - Filtered stochastic rain beds with droplet micro-transients and `fog_muffle` low-pass damping.
//! - Slowly modulated stereo wind gust resonators.
//! - Distance-attenuated lightning thunder validated against `343.0 m/s` propagation delay, with
//!   strict `REDUCED_MOTION` transient crack softening (`-9.0 dB`).
//! - Resonant water-drip foley ticks modeling runoff dripping from eaves, armor, or neckline
//!   into cloth or stone.

use std::f32::consts::TAU;

use ef_audio_director::db_to_linear;
use serde::{Deserialize, Serialize};

use crate::error::AudioPlaybackError;
use crate::kinetic_sfx::{constant_power_pan_gains, sanitize_intensity, sanitize_pan};
use crate::mixer::{
    DEFAULT_CHANNELS, DEFAULT_SAMPLE_RATE_HZ, encode_wav_pcm_s16le, fnv1a_bytes,
    parse_and_verify_wav_header, soft_knee_limit,
};

/// Standard speed of sound in dry air near sea level (meters per second).
pub const SPEED_OF_SOUND_MPS: f32 = 343.0;

/// Allowed absolute mismatch between `ThunderAudioEvent::delay_s` and `distance_m / 343.0`.
pub const THUNDER_DELAY_TOLERANCE_S: f32 = 0.05;

/// Minimum supported thunder strike distance in meters.
pub const MIN_THUNDER_DISTANCE_M: f32 = 1.0;

/// Maximum supported thunder strike distance in meters.
pub const MAX_THUNDER_DISTANCE_M: f32 = 20_000.0;

/// Minimum synthesis duration in milliseconds.
pub const MIN_WEATHER_DURATION_MS: u32 = 50;

/// Maximum synthesis duration in milliseconds.
pub const MAX_WEATHER_DURATION_MS: u32 = 60_000;

/// Attenuation applied to sharp thunder crack transients under `REDUCED_MOTION` (`>= 6 dB`).
pub const REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB: f32 = -9.0;

/// Attenuation applied to rolling thunder rumble under `REDUCED_MOTION`.
pub const REDUCED_MOTION_THUNDER_RUMBLE_ATTENUATION_DB: f32 = -6.0;

/// Attenuation applied to crisp droplet/drip micro-transients under `REDUCED_MOTION`.
pub const REDUCED_MOTION_DROPLET_ATTENUATION_DB: f32 = -6.0;

/// Attenuation applied to gust peak gain under `REDUCED_MOTION`.
pub const REDUCED_MOTION_WIND_ATTENUATION_DB: f32 = -3.0;

/// Continuous stereo weather ambience synthesis parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeatherAudioParams {
    /// Rain density and droplet rate in `[0.0, 1.0]`.
    pub rain_intensity: f32,
    /// Stereo wind gust strength and cutoff lift in `[0.0, 1.0]`.
    pub wind_strength: f32,
    /// Atmospheric fog low-pass damping in `[0.0, 1.0]` (`1.0` = heavily muffled).
    pub fog_muffle: f32,
    /// When `true`, softens sharp transients, gust sweep rates, and peak dynamics.
    pub reduced_motion: bool,
    /// Stereo center bias in `[-1.0, 1.0]` (`-1.0` left, `0.0` center, `+1.0` right).
    pub pan: f32,
}

impl Default for WeatherAudioParams {
    fn default() -> Self {
        Self::drizzle()
    }
}

impl WeatherAudioParams {
    /// Constructs sanitized weather audio parameters (`NaN`/`Inf` -> `0.0`).
    #[must_use]
    pub fn new(
        rain_intensity: f32,
        wind_strength: f32,
        fog_muffle: f32,
        reduced_motion: bool,
        pan: f32,
    ) -> Self {
        Self {
            rain_intensity: sanitize_intensity(rain_intensity),
            wind_strength: sanitize_intensity(wind_strength),
            fog_muffle: sanitize_intensity(fog_muffle),
            reduced_motion,
            pan: sanitize_pan(pan),
        }
    }

    /// Clear calm air (silent rain/wind beds).
    #[must_use]
    pub const fn clear() -> Self {
        Self {
            rain_intensity: 0.0,
            wind_strength: 0.0,
            fog_muffle: 0.0,
            reduced_motion: false,
            pan: 0.0,
        }
    }

    /// Light overcast drizzle preset.
    #[must_use]
    pub const fn drizzle() -> Self {
        Self {
            rain_intensity: 0.35,
            wind_strength: 0.25,
            fog_muffle: 0.20,
            reduced_motion: false,
            pan: 0.0,
        }
    }

    /// Heavy cobblestone downpour preset.
    #[must_use]
    pub const fn downpour() -> Self {
        Self {
            rain_intensity: 0.85,
            wind_strength: 0.65,
            fog_muffle: 0.30,
            reduced_motion: false,
            pan: 0.0,
        }
    }

    /// Full thunderstorm preset.
    #[must_use]
    pub const fn thunderstorm() -> Self {
        Self {
            rain_intensity: 0.95,
            wind_strength: 0.90,
            fog_muffle: 0.25,
            reduced_motion: false,
            pan: 0.0,
        }
    }

    /// Thick atmospheric fog preset with strong high-frequency damping.
    #[must_use]
    pub const fn dense_fog() -> Self {
        Self {
            rain_intensity: 0.45,
            wind_strength: 0.30,
            fog_muffle: 0.92,
            reduced_motion: false,
            pan: 0.0,
        }
    }

    /// Returns a sanitized copy with non-finite values replaced and ranges clamped.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        Self::new(
            self.rain_intensity,
            self.wind_strength,
            self.fog_muffle,
            self.reduced_motion,
            self.pan,
        )
    }

    /// Returns `true` when all numeric parameters are finite and within canonical bounds.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.rain_intensity.is_finite()
            && (0.0..=1.0).contains(&self.rain_intensity)
            && self.wind_strength.is_finite()
            && (0.0..=1.0).contains(&self.wind_strength)
            && self.fog_muffle.is_finite()
            && (0.0..=1.0).contains(&self.fog_muffle)
            && self.pan.is_finite()
            && (-1.0..=1.0).contains(&self.pan)
    }

    /// Validates all weather audio parameters, returning a typed error on invalid input.
    pub fn validate(&self) -> Result<(), AudioPlaybackError> {
        if !self.is_valid() {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "invalid weather audio params: rain={}, wind={}, fog_muffle={}, pan={}",
                    self.rain_intensity, self.wind_strength, self.fog_muffle, self.pan
                ),
            });
        }
        Ok(())
    }
}

/// Lightning-coupled thunder event validated against `SPEED_OF_SOUND_MPS` (`343.0 m/s`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThunderAudioEvent {
    /// Distance from listener to strike bolt in meters.
    pub distance_m: f32,
    /// Arrival delay in seconds (`distance_m / 343.0` within [`THUNDER_DELAY_TOLERANCE_S`]).
    pub delay_s: f32,
    /// Normalized strike energy in `[0.0, 1.0]`.
    pub peak_intensity: f32,
    /// Stereo horizontal direction in `[-1.0, 1.0]`.
    pub pan: f32,
}

impl ThunderAudioEvent {
    /// Constructs a physically timed thunder event using `343.0 m/s` propagation delay.
    #[must_use]
    pub fn from_distance(distance_m: f32, peak_intensity: f32, pan: f32) -> Self {
        let safe_distance = if distance_m.is_finite() {
            distance_m.clamp(MIN_THUNDER_DISTANCE_M, MAX_THUNDER_DISTANCE_M)
        } else {
            1_000.0
        };
        Self {
            distance_m: safe_distance,
            delay_s: safe_distance / SPEED_OF_SOUND_MPS,
            peak_intensity: sanitize_intensity(peak_intensity),
            pan: sanitize_pan(pan),
        }
    }

    /// Exact theoretical propagation delay in seconds at `343.0 m/s`.
    #[must_use]
    pub fn expected_delay_s(&self) -> f32 {
        if self.distance_m.is_finite() && self.distance_m >= 0.0 {
            self.distance_m / SPEED_OF_SOUND_MPS
        } else {
            0.0
        }
    }

    /// Validates numeric bounds and exact `343.0 m/s` propagation delay consistency.
    pub fn validate(&self) -> Result<(), AudioPlaybackError> {
        if !self.distance_m.is_finite()
            || !(MIN_THUNDER_DISTANCE_M..=MAX_THUNDER_DISTANCE_M).contains(&self.distance_m)
        {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "thunder distance_m {} out of [{MIN_THUNDER_DISTANCE_M}, {MAX_THUNDER_DISTANCE_M}]",
                    self.distance_m
                ),
            });
        }
        if !self.delay_s.is_finite() || self.delay_s < 0.0 {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!("thunder delay_s {} must be finite and >= 0.0", self.delay_s),
            });
        }
        let expected = self.distance_m / SPEED_OF_SOUND_MPS;
        if (self.delay_s - expected).abs() > THUNDER_DELAY_TOLERANCE_S {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "thunder delay_s ({:.4}) disagrees with distance_m / 343.0 ({:.4}) beyond tolerance {:.4}",
                    self.delay_s, expected, THUNDER_DELAY_TOLERANCE_S
                ),
            });
        }
        if !self.peak_intensity.is_finite() || !(0.0..=1.0).contains(&self.peak_intensity) {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!(
                    "thunder peak_intensity {} out of [0.0, 1.0]",
                    self.peak_intensity
                ),
            });
        }
        if !self.pan.is_finite() || !(-1.0..=1.0).contains(&self.pan) {
            return Err(AudioPlaybackError::InvalidMixerConfig {
                reason: format!("thunder pan {} out of [-1.0, 1.0]", self.pan),
            });
        }
        Ok(())
    }
}

/// Physical impact surface controlling resonant water-drip foley timbre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DripSurfaceKind {
    /// Crisp stone or cobblestone eave runoff.
    EaveStone,
    /// Brighter metallic armor or trim impact tick.
    ArmorPlate,
    /// Softer dampened runoff dripping off neckline into bodice fabric.
    NecklineCloth,
}

impl DripSurfaceKind {
    /// All canonical drip surface variants.
    pub const ALL: [Self; 3] = [Self::EaveStone, Self::ArmorPlate, Self::NecklineCloth];

    /// Pure-ASCII snake_case surface identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EaveStone => "eave_stone",
            Self::ArmorPlate => "armor_plate",
            Self::NecklineCloth => "neckline_cloth",
        }
    }
}

/// Rendered deterministic 24 kHz stereo weather PCM/WAV output with diagnostic metrics.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderedWeatherAudio {
    /// Pure-ASCII layer label (`"rain_bed"`, `"wind_gust"`, `"thunder"`, `"drip_foley"`).
    pub label: String,
    /// Output sample rate in Hertz (`24_000`).
    pub sample_rate_hz: u32,
    /// Number of stereo sample frames rendered.
    pub frame_count: usize,
    /// Interleaved stereo `f32` samples (`[L0, R0, ...]`) bounded in `[-1.0, 1.0]`.
    pub pcm_f32: Vec<f32>,
    /// Interleaved stereo 16-bit signed PCM samples.
    pub pcm_i16: Vec<i16>,
    /// Verified 44-byte-header RIFF/WAVE byte payload.
    pub wav_bytes: Vec<u8>,
    /// Deterministic 64-bit FNV-1a checksum over `wav_bytes`.
    pub wav_fnv1a_checksum: u64,
    /// Peak absolute sample amplitude across both channels.
    pub peak_amplitude: f32,
    /// Left-channel RMS energy.
    pub left_rms: f32,
    /// Right-channel RMS energy.
    pub right_rms: f32,
    /// High-frequency proxy RMS (scaled first-difference energy across mono signal).
    pub high_freq_rms: f32,
    /// Count of samples reaching `|sample| >= 1.0` (target `0`).
    pub clipped_samples: usize,
    /// Count of non-finite (`NaN`/`Inf`) samples (target `0`).
    pub nan_or_inf_samples: usize,
}

impl RenderedWeatherAudio {
    /// Combined stereo RMS energy.
    #[must_use]
    pub fn rms(&self) -> f32 {
        let l = f64::from(self.left_rms);
        let r = f64::from(self.right_rms);
        (((l * l) + (r * r)) * 0.5).sqrt() as f32
    }

    /// Ratio of high-frequency first-difference energy to overall RMS energy.
    #[must_use]
    pub fn high_freq_ratio(&self) -> f32 {
        let denom = self.rms();
        if denom <= 1.0e-7 {
            0.0
        } else {
            self.high_freq_rms / denom
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    fn new(seed: u64) -> Self {
        let mixed = seed ^ 0x9e37_79b9_7f4a_7c15;
        Self {
            state: if mixed == 0 {
                0xd1b5_4a32_d192_ed03
            } else {
                mixed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    /// Uniform float in `[0.0, 1.0)`.
    fn next_unit(&mut self) -> f32 {
        let bits = self.next_u64() >> 40;
        bits as f32 / ((1_u32 << 24) as f32)
    }

    /// Uniform white noise sample in `[-1.0, 1.0]`.
    fn next_bipolar(&mut self) -> f32 {
        self.next_unit() * 2.0 - 1.0
    }
}

#[derive(Debug, Clone, Copy)]
struct OnePoleLp {
    z: f32,
    alpha: f32,
}

impl OnePoleLp {
    fn new(cutoff_hz: f32, sample_rate_hz: f32) -> Self {
        let mut filter = Self { z: 0.0, alpha: 1.0 };
        filter.set_cutoff(cutoff_hz, sample_rate_hz);
        filter
    }

    fn set_cutoff(&mut self, cutoff_hz: f32, sample_rate_hz: f32) {
        let sr = sample_rate_hz.max(1.0);
        let fc = cutoff_hz.clamp(15.0, sr * 0.45);
        self.alpha = (1.0 - (-TAU * fc / sr).exp()).clamp(1.0e-4, 1.0);
    }

    fn process(&mut self, input: f32) -> f32 {
        self.z += self.alpha * (input - self.z);
        if !self.z.is_finite() {
            self.z = 0.0;
        }
        self.z
    }
}

#[derive(Debug, Clone, Copy)]
struct OnePoleHp {
    lp: OnePoleLp,
}

impl OnePoleHp {
    fn new(cutoff_hz: f32, sample_rate_hz: f32) -> Self {
        Self {
            lp: OnePoleLp::new(cutoff_hz, sample_rate_hz),
        }
    }

    fn process(&mut self, input: f32) -> f32 {
        input - self.lp.process(input)
    }
}

#[derive(Debug, Clone, Copy)]
struct DropletVoice {
    active: bool,
    age_frames: usize,
    life_frames: usize,
    attack_frames: usize,
    phase: f32,
    start_freq_hz: f32,
    end_freq_hz: f32,
    harmonic_mix: f32,
    amp: f32,
    left_gain: f32,
    right_gain: f32,
}

impl DropletVoice {
    const fn inactive() -> Self {
        Self {
            active: false,
            age_frames: 0,
            life_frames: 1,
            attack_frames: 1,
            phase: 0.0,
            start_freq_hz: 1_000.0,
            end_freq_hz: 1_500.0,
            harmonic_mix: 0.0,
            amp: 0.0,
            left_gain: 0.0,
            right_gain: 0.0,
        }
    }

    fn sample(&mut self, sample_rate_hz: f32) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }
        let t = self.age_frames as f32 / self.life_frames.max(1) as f32;
        let freq = self.start_freq_hz + (self.end_freq_hz - self.start_freq_hz) * t.sqrt();
        self.phase += TAU * freq / sample_rate_hz;
        if self.phase > TAU * 64.0 {
            self.phase -= TAU * 64.0;
        }

        let attack = (self.age_frames as f32 / self.attack_frames.max(1) as f32).clamp(0.0, 1.0);
        let decay = (1.0 - t).powi(2);
        let env = attack * decay;

        let body = self.phase.sin() * (1.0 - self.harmonic_mix)
            + (self.phase * 1.58).sin() * self.harmonic_mix;
        let mono = body * env * self.amp;

        self.age_frames += 1;
        if self.age_frames >= self.life_frames {
            self.active = false;
        }

        (mono * self.left_gain, mono * self.right_gain)
    }
}

fn validate_duration_ms(duration_ms: u32) -> Result<usize, AudioPlaybackError> {
    if !(MIN_WEATHER_DURATION_MS..=MAX_WEATHER_DURATION_MS).contains(&duration_ms) {
        return Err(AudioPlaybackError::InvalidMixerConfig {
            reason: format!(
                "weather duration_ms {duration_ms} out of [{MIN_WEATHER_DURATION_MS}, {MAX_WEATHER_DURATION_MS}]"
            ),
        });
    }
    let frames = (u64::from(duration_ms) * u64::from(DEFAULT_SAMPLE_RATE_HZ)) / 1_000;
    Ok((frames as usize).max(1))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn finalize_weather_audio(
    label: &str,
    sample_rate_hz: u32,
    raw_interleaved: Vec<f32>,
) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
    let frame_count = raw_interleaved.len() / 2;
    let mut pcm_f32 = Vec::with_capacity(raw_interleaved.len());
    let mut pcm_i16 = Vec::with_capacity(raw_interleaved.len());

    let mut peak_amplitude = 0.0_f32;
    let mut sum_sq_l = 0.0_f64;
    let mut sum_sq_r = 0.0_f64;
    let mut sum_sq_hf = 0.0_f64;
    let mut prev_mono = 0.0_f32;
    let mut clipped_samples = 0_usize;
    let mut nan_or_inf_samples = 0_usize;

    for frame in 0..frame_count {
        let raw_l = raw_interleaved[frame * 2];
        let raw_r = raw_interleaved[frame * 2 + 1];

        let mut pair = [0.0_f32; 2];
        for (ch, raw) in [raw_l, raw_r].into_iter().enumerate() {
            let limited = if raw.is_finite() {
                soft_knee_limit(raw)
            } else {
                nan_or_inf_samples += 1;
                0.0
            };
            if !limited.is_finite() {
                nan_or_inf_samples += 1;
            } else if limited.abs() >= 1.0 {
                clipped_samples += 1;
            }
            let clamped = limited.clamp(-1.0, 1.0);
            peak_amplitude = peak_amplitude.max(clamped.abs());
            pair[ch] = clamped;
            pcm_f32.push(clamped);
            pcm_i16.push((clamped * f32::from(i16::MAX)).round() as i16);
        }

        sum_sq_l += f64::from(pair[0]) * f64::from(pair[0]);
        sum_sq_r += f64::from(pair[1]) * f64::from(pair[1]);

        let mono = 0.5 * (pair[0] + pair[1]);
        if frame > 0 {
            let diff = 0.5 * (mono - prev_mono);
            sum_sq_hf += f64::from(diff) * f64::from(diff);
        }
        prev_mono = mono;
    }

    let wav_bytes = encode_wav_pcm_s16le(&pcm_i16, sample_rate_hz, DEFAULT_CHANNELS)?;
    let _verified = parse_and_verify_wav_header(&wav_bytes)?;
    let wav_fnv1a_checksum = fnv1a_bytes(&wav_bytes);

    let denom = frame_count.max(1) as f64;
    let hf_denom = frame_count.saturating_sub(1).max(1) as f64;

    Ok(RenderedWeatherAudio {
        label: label.to_owned(),
        sample_rate_hz,
        frame_count,
        pcm_f32,
        pcm_i16,
        wav_bytes,
        wav_fnv1a_checksum,
        peak_amplitude,
        left_rms: (sum_sq_l / denom).sqrt() as f32,
        right_rms: (sum_sq_r / denom).sqrt() as f32,
        high_freq_rms: (sum_sq_hf / hf_denom).sqrt() as f32,
        clipped_samples,
        nan_or_inf_samples,
    })
}

/// Synthesizes a deterministic 24 kHz stereo rain bed with filtered stochastic hiss,
/// droplet micro-transients, and `fog_muffle` low-pass damping.
pub fn synthesize_rain_bed_pcm(
    params: &WeatherAudioParams,
    duration_ms: u32,
    seed: u64,
) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
    params.validate()?;
    let frames = validate_duration_ms(duration_ms)?;
    let sr = DEFAULT_SAMPLE_RATE_HZ as f32;

    let mut out = vec![0.0_f32; frames * 2];
    if params.rain_intensity <= 0.0 {
        return finalize_weather_audio("rain_bed", DEFAULT_SAMPLE_RATE_HZ, out);
    }

    let mut rng_l = Xorshift64::new(seed ^ fnv1a_bytes(b"rain_l"));
    let mut rng_r = Xorshift64::new(seed ^ fnv1a_bytes(b"rain_r"));
    let mut rng_drop = Xorshift64::new(seed ^ fnv1a_bytes(b"rain_drop"));

    // Fog smoothly sweeps upper cutoff downward from crisp open air to heavy veil.
    let fog_cutoff_hz = lerp(9_200.0, 950.0, params.fog_muffle.powf(0.85));
    let hiss_hp_hz = lerp(260.0, 140.0, params.fog_muffle);

    let mut hp_l = OnePoleHp::new(hiss_hp_hz, sr);
    let mut hp_r = OnePoleHp::new(hiss_hp_hz, sr);
    let mut lp_l = OnePoleLp::new(fog_cutoff_hz, sr);
    let mut lp_r = OnePoleLp::new(fog_cutoff_hz, sr);
    let mut body_l = OnePoleLp::new(lerp(1_800.0, 620.0, params.fog_muffle), sr);
    let mut body_r = OnePoleLp::new(lerp(1_800.0, 620.0, params.fog_muffle), sr);

    let (pan_l, pan_r) = constant_power_pan_gains(params.pan);
    let rain_gain = 0.06 + 0.34 * params.rain_intensity.powf(1.05);
    let droplet_prob = (6.0 + 52.0 * params.rain_intensity) / sr;
    let droplet_rm_gain = if params.reduced_motion {
        db_to_linear(REDUCED_MOTION_DROPLET_ATTENUATION_DB)
    } else {
        1.0
    };

    let mut voices = [DropletVoice::inactive(); 8];
    let mut next_voice = 0_usize;

    for frame in 0..frames {
        let nl = rng_l.next_bipolar();
        let nr = rng_r.next_bipolar();

        // Layer broad rain hiss with warm mid-body shower density.
        let hiss_l = hp_l.process(nl) * 0.65 + body_l.process(nl) * 0.35;
        let hiss_r = hp_r.process(nr) * 0.65 + body_r.process(nr) * 0.35;

        if rng_drop.next_unit() < droplet_prob {
            let local_pan = sanitize_pan(params.pan * 0.5 + rng_drop.next_bipolar() * 0.85);
            let (dl, dr) = constant_power_pan_gains(local_pan);
            let dur_ms = 4.0 + rng_drop.next_unit() * 10.0;
            let start_hz = 1_100.0 + rng_drop.next_unit() * 2_200.0;
            let life = ((dur_ms * sr) / 1_000.0) as usize;
            let atk_ms = if params.reduced_motion { 2.5 } else { 0.8 };
            voices[next_voice] = DropletVoice {
                active: true,
                age_frames: 0,
                life_frames: life.max(8),
                attack_frames: (((atk_ms * sr) / 1_000.0) as usize).max(2),
                phase: 0.0,
                start_freq_hz: start_hz,
                end_freq_hz: start_hz * (1.2 + 0.35 * rng_drop.next_unit()),
                harmonic_mix: 0.15,
                amp: (0.04 + 0.10 * params.rain_intensity) * droplet_rm_gain,
                left_gain: dl,
                right_gain: dr,
            };
            next_voice = (next_voice + 1) % voices.len();
        }

        let mut drop_l = 0.0_f32;
        let mut drop_r = 0.0_f32;
        for voice in &mut voices {
            let (vl, vr) = voice.sample(sr);
            drop_l += vl;
            drop_r += vr;
        }

        let dry_l =
            (hiss_l * rain_gain + drop_l) * (0.55 + 0.45 * pan_l * std::f32::consts::SQRT_2);
        let dry_r =
            (hiss_r * rain_gain + drop_r) * (0.55 + 0.45 * pan_r * std::f32::consts::SQRT_2);

        out[frame * 2] = lp_l.process(dry_l);
        out[frame * 2 + 1] = lp_r.process(dry_r);
    }

    finalize_weather_audio("rain_bed", DEFAULT_SAMPLE_RATE_HZ, out)
}

/// Synthesizes slowly modulated deterministic 24 kHz stereo wind gusts scaling with
/// `wind_strength` and damped by `fog_muffle`.
pub fn synthesize_wind_gust_pcm(
    params: &WeatherAudioParams,
    duration_ms: u32,
    seed: u64,
) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
    params.validate()?;
    let frames = validate_duration_ms(duration_ms)?;
    let sr = DEFAULT_SAMPLE_RATE_HZ as f32;

    let mut out = vec![0.0_f32; frames * 2];
    if params.wind_strength <= 0.0 {
        return finalize_weather_audio("wind_gust", DEFAULT_SAMPLE_RATE_HZ, out);
    }

    let mut rng_l = Xorshift64::new(seed ^ fnv1a_bytes(b"wind_l"));
    let mut rng_r = Xorshift64::new(seed ^ fnv1a_bytes(b"wind_r"));

    let mut roar_lp_l = OnePoleLp::new(220.0, sr);
    let mut roar_lp_r = OnePoleLp::new(220.0, sr);
    let mut air_hp_l = OnePoleHp::new(140.0, sr);
    let mut air_hp_r = OnePoleHp::new(140.0, sr);
    let mut air_lp_l = OnePoleLp::new(820.0, sr);
    let mut air_lp_r = OnePoleLp::new(820.0, sr);

    let (pan_l, pan_r) = constant_power_pan_gains(params.pan);
    let rm_scale = if params.reduced_motion {
        db_to_linear(REDUCED_MOTION_WIND_ATTENUATION_DB)
    } else {
        1.0
    };
    let rate_scale = if params.reduced_motion { 0.55 } else { 1.0 };
    let base_gain = (0.08 + 0.42 * params.wind_strength.powf(1.1)) * rm_scale;
    let whistle_max_hz = lerp(1_050.0, 420.0, params.fog_muffle);

    for frame in 0..frames {
        let t = frame as f32 / sr;
        // Two slow decorrelated gust envelopes sweeping across stereo field.
        let gust_l = 0.5
            + 0.30 * (TAU * 0.23 * rate_scale * t).sin()
            + 0.20 * (TAU * 0.41 * rate_scale * t + 0.9).sin();
        let gust_r = 0.5
            + 0.30 * (TAU * 0.21 * rate_scale * t + 1.4).sin()
            + 0.20 * (TAU * 0.37 * rate_scale * t + 2.3).sin();

        let env_l = (0.45 + 0.55 * gust_l.clamp(0.0, 1.0)).powf(1.25);
        let env_r = (0.45 + 0.55 * gust_r.clamp(0.0, 1.0)).powf(1.25);

        // Update filter cutoffs smoothly every 32 frames to stay lightweight on wasm32.
        if frame % 32 == 0 {
            let roar_hz_l = lerp(110.0, 320.0, params.wind_strength * env_l);
            let roar_hz_r = lerp(110.0, 320.0, params.wind_strength * env_r);
            roar_lp_l.set_cutoff(roar_hz_l, sr);
            roar_lp_r.set_cutoff(roar_hz_r, sr);

            let air_hz_l = lerp(280.0, whistle_max_hz, params.wind_strength * env_l);
            let air_hz_r = lerp(280.0, whistle_max_hz, params.wind_strength * env_r);
            air_lp_l.set_cutoff(air_hz_l, sr);
            air_lp_r.set_cutoff(air_hz_r, sr);
        }

        let nl = rng_l.next_bipolar();
        let nr = rng_r.next_bipolar();

        let roar_l = roar_lp_l.process(nl) * 1.15;
        let roar_r = roar_lp_r.process(nr) * 1.15;
        let air_l =
            air_lp_l.process(air_hp_l.process(nl)) * (0.42 * (1.0 - 0.5 * params.fog_muffle));
        let air_r =
            air_lp_r.process(air_hp_r.process(nr)) * (0.42 * (1.0 - 0.5 * params.fog_muffle));

        let stereo_l = (roar_l + air_l) * env_l * base_gain;
        let stereo_r = (roar_r + air_r) * env_r * base_gain;

        out[frame * 2] = stereo_l * (0.55 + 0.45 * pan_l * std::f32::consts::SQRT_2);
        out[frame * 2 + 1] = stereo_r * (0.55 + 0.45 * pan_r * std::f32::consts::SQRT_2);
    }

    finalize_weather_audio("wind_gust", DEFAULT_SAMPLE_RATE_HZ, out)
}

/// Synthesizes a 24 kHz stereo lightning thunder event: a sharp initial crack (attenuated
/// and low-pass filtered with distance) transitioning into a deep rolling stereo rumble.
///
/// Enforces `REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB` (`-9.0 dB`, strictly `>= 6 dB`)
/// on the initial crack transient when `reduced_motion` is `true`.
pub fn synthesize_thunder_pcm(
    event: &ThunderAudioEvent,
    duration_ms: u32,
    reduced_motion: bool,
    seed: u64,
) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
    event.validate()?;
    let frames = validate_duration_ms(duration_ms)?;
    let sr = DEFAULT_SAMPLE_RATE_HZ as f32;

    let mut out = vec![0.0_f32; frames * 2];
    if event.peak_intensity <= 0.0 {
        return finalize_weather_audio("thunder", DEFAULT_SAMPLE_RATE_HZ, out);
    }

    let mut rng_crack = Xorshift64::new(seed ^ fnv1a_bytes(b"thunder_crack"));
    let mut rng_l = Xorshift64::new(seed ^ fnv1a_bytes(b"thunder_l"));
    let mut rng_r = Xorshift64::new(seed ^ fnv1a_bytes(b"thunder_r"));

    // Air absorption: crisp close strikes preserve high snap; distant strikes darken sharply.
    let crack_dist_atten = 1.0 / (1.0 + (event.distance_m / 140.0).powf(1.30));
    let rumble_dist_atten = 1.0 / (1.0 + (event.distance_m / 1_200.0).powf(0.82));
    let base_crack_hz = (7_500.0 / (1.0 + event.distance_m / 240.0)).max(320.0);
    let crack_cutoff_hz = if reduced_motion {
        base_crack_hz.min(1_250.0)
    } else {
        base_crack_hz
    };
    let rumble_cutoff_hz = lerp(240.0, 92.0, (event.distance_m / 4_000.0).clamp(0.0, 1.0));

    let mut crack_lp = OnePoleLp::new(crack_cutoff_hz, sr);
    let mut rumble_lp_l = OnePoleLp::new(rumble_cutoff_hz, sr);
    let mut rumble_lp_r = OnePoleLp::new(rumble_cutoff_hz, sr);

    let crack_rm_gain = if reduced_motion {
        db_to_linear(REDUCED_MOTION_THUNDER_CRACK_ATTENUATION_DB)
    } else {
        1.0
    };
    let rumble_rm_gain = if reduced_motion {
        db_to_linear(REDUCED_MOTION_THUNDER_RUMBLE_ATTENUATION_DB)
    } else {
        1.0
    };

    let (pan_l, pan_r) = constant_power_pan_gains(event.pan);
    let crack_attack_s = if reduced_motion { 0.022 } else { 0.0025 };
    let crack_decay_tau_s = 0.075 + 0.055 * (event.distance_m / 1_500.0).clamp(0.0, 1.0);
    let total_s = (frames as f32 / sr).max(0.05);
    let rumble_attack_s = if reduced_motion {
        (0.11 + 0.06 * (event.distance_m / 1_000.0).clamp(0.0, 1.0)).min(0.45)
    } else {
        (0.045 + 0.06 * (event.distance_m / 1_000.0).clamp(0.0, 1.0)).min(0.4)
    };
    let rumble_decay_tau_s = (total_s * 0.42).max(0.25);

    for frame in 0..frames {
        let t = frame as f32 / sr;

        // Sharp initial crack (snaps tightly on close strikes, darkens and fades far away).
        let crack_atk = (t / crack_attack_s).clamp(0.0, 1.0);
        let crack_dec = (-t / crack_decay_tau_s).exp();
        let crack_env = crack_atk * crack_dec;
        let crack_noise = rng_crack.next_bipolar();
        let crack_snap = (TAU * (240.0 * (-t * 14.0).exp() + 58.0) * t).sin() * 0.35;
        let crack_mono = crack_lp.process(crack_noise * 0.95 + crack_snap)
            * crack_env
            * crack_dist_atten
            * crack_rm_gain
            * event.peak_intensity
            * 0.85;

        // Deep rolling stereo rumble with secondary atmospheric echo pockets.
        let r_atk = ((t - 0.015).max(0.0) / rumble_attack_s).clamp(0.0, 1.0);
        let r_dec = (-t / rumble_decay_tau_s).exp();
        let roll_mod_l =
            0.65 + 0.25 * (TAU * 1.35 * t + 0.4).sin() + 0.15 * (TAU * 2.9 * t + 1.1).sin();
        let roll_mod_r =
            0.65 + 0.25 * (TAU * 1.18 * t + 1.9).sin() + 0.15 * (TAU * 2.6 * t + 0.2).sin();

        let sub_l = (TAU * 46.0 * t).sin() * 0.22 + (TAU * 69.0 * t + 0.7).sin() * 0.12;
        let sub_r = (TAU * 44.0 * t + 0.5).sin() * 0.22 + (TAU * 66.0 * t + 1.2).sin() * 0.12;

        let rumble_l = rumble_lp_l.process(rng_l.next_bipolar() * 1.45 + sub_l)
            * r_atk
            * r_dec
            * roll_mod_l.clamp(0.25, 1.15)
            * rumble_dist_atten
            * rumble_rm_gain
            * event.peak_intensity
            * 0.72;
        let rumble_r = rumble_lp_r.process(rng_r.next_bipolar() * 1.45 + sub_r)
            * r_atk
            * r_dec
            * roll_mod_r.clamp(0.25, 1.15)
            * rumble_dist_atten
            * rumble_rm_gain
            * event.peak_intensity
            * 0.72;

        // Crack tightly tracks strike direction; rumble blooms wider across stereo image.
        let spread_l = 0.55 + 0.45 * pan_l * std::f32::consts::SQRT_2;
        let spread_r = 0.55 + 0.45 * pan_r * std::f32::consts::SQRT_2;

        out[frame * 2] = crack_mono * pan_l + rumble_l * spread_l;
        out[frame * 2 + 1] = crack_mono * pan_r + rumble_r * spread_r;
    }

    finalize_weather_audio("thunder", DEFAULT_SAMPLE_RATE_HZ, out)
}

/// Synthesizes subtle resonant 24 kHz stereo water-drip foley ticks modeling runoff
/// dripping off eaves, armor plates, or neckline lace into cloth or stone.
pub fn synthesize_drip_foley_pcm(
    params: &WeatherAudioParams,
    surface: DripSurfaceKind,
    duration_ms: u32,
    seed: u64,
) -> Result<RenderedWeatherAudio, AudioPlaybackError> {
    params.validate()?;
    let frames = validate_duration_ms(duration_ms)?;
    let sr = DEFAULT_SAMPLE_RATE_HZ as f32;

    let mut out = vec![0.0_f32; frames * 2];
    if params.rain_intensity <= 0.0 {
        return finalize_weather_audio("drip_foley", DEFAULT_SAMPLE_RATE_HZ, out);
    }

    let mut rng =
        Xorshift64::new(seed ^ fnv1a_bytes(b"drip") ^ fnv1a_bytes(surface.as_str().as_bytes()));
    let fog_cutoff_hz = lerp(8_000.0, 950.0, params.fog_muffle.powf(0.85));
    let mut lp_l = OnePoleLp::new(fog_cutoff_hz, sr);
    let mut lp_r = OnePoleLp::new(fog_cutoff_hz, sr);

    let rm_gain = if params.reduced_motion {
        db_to_linear(REDUCED_MOTION_DROPLET_ATTENUATION_DB)
    } else {
        1.0
    };

    // Deterministic drip rate proportional to rain intensity (guarantees >= 1 tick for >= 1 s).
    let drips_per_sec = 1.5 + 4.5 * params.rain_intensity;
    let avg_interval_frames = (sr / drips_per_sec).max(sr * 0.09);
    let mut next_drip_frame = (avg_interval_frames * 0.25) as usize;
    let mut voices = [DropletVoice::inactive(); 6];
    let mut next_voice = 0_usize;

    for frame in 0..frames {
        if frame >= next_drip_frame {
            let local_pan = sanitize_pan(params.pan * 0.7 + rng.next_bipolar() * 0.35);
            let (dl, dr) = constant_power_pan_gains(local_pan);

            let (f0, ratio, dur_ms, harm, base_amp) = match surface {
                DripSurfaceKind::EaveStone => {
                    (920.0 + rng.next_unit() * 240.0, 1.72, 34.0, 0.08, 0.30)
                }
                DripSurfaceKind::ArmorPlate => {
                    (1_320.0 + rng.next_unit() * 340.0, 1.68, 46.0, 0.32, 0.28)
                }
                DripSurfaceKind::NecklineCloth => {
                    (420.0 + rng.next_unit() * 140.0, 1.48, 26.0, 0.04, 0.22)
                }
            };

            let life = ((dur_ms * (0.85 + 0.35 * rng.next_unit()) * sr) / 1_000.0) as usize;
            let atk_ms = if params.reduced_motion { 4.5 } else { 1.2 };
            voices[next_voice] = DropletVoice {
                active: true,
                age_frames: 0,
                life_frames: life.max(16),
                attack_frames: (((atk_ms * sr) / 1_000.0) as usize).max(2),
                phase: 0.0,
                start_freq_hz: f0,
                end_freq_hz: f0 * ratio,
                harmonic_mix: harm,
                amp: base_amp * (0.45 + 0.55 * params.rain_intensity) * rm_gain,
                left_gain: dl,
                right_gain: dr,
            };
            next_voice = (next_voice + 1) % voices.len();

            let jitter = 0.65 + 0.7 * rng.next_unit();
            next_drip_frame = frame.saturating_add((avg_interval_frames * jitter) as usize);
        }

        let mut dry_l = 0.0_f32;
        let mut dry_r = 0.0_f32;
        for voice in &mut voices {
            let (vl, vr) = voice.sample(sr);
            dry_l += vl;
            dry_r += vr;
        }

        out[frame * 2] = lp_l.process(dry_l);
        out[frame * 2 + 1] = lp_r.process(dry_r);
    }

    finalize_weather_audio("drip_foley", DEFAULT_SAMPLE_RATE_HZ, out)
}
