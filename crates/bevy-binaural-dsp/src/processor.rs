//! End-to-end zero-allocation binaural spatializer combining direct path,
//! occlusion/absorption filtering, up to 16 directional early reflections,
//! FDN-8 dynamic late reverb, and soft-knee output limiting.

use serde::{Deserialize, Serialize};

use crate::biquad::{BiquadCoeffs, BiquadState, PassiveThreeBandFilter};
use crate::delay::FractionalDelayLine;
use crate::hrtf::{
    HrtfAngles, HrtfProcessor, ListeningMode, head_shadow_filter, woodworth_itd_pair,
};
use crate::reverb::Fdn8Reverb;
use crate::{
    DEFAULT_HEAD_RADIUS_M, DspError, MAX_EARLY_TAPS, MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ,
    sanitize_sample, soft_limit,
};

const MAX_PROPAGATION_DELAY_S: f32 = 0.5;
const DOPPLER_HEADROOM_S: f32 = 0.08;
const MAX_EARLY_DELAY_S: f32 = 0.45;
const MIN_MUFFLE_HZ: f32 = 80.0;
const MAX_BAND_GAIN: f32 = 4.0;
const MIN_DOPPLER_RATIO: f32 = 0.5;
const MAX_DOPPLER_RATIO: f32 = 2.0;
const EARLY_SEND_GAIN: f32 = 0.85;
const REVERB_SEND_GAIN: f32 = 0.55;
const BUTTERWORTH_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Single directional early-reflection tap mirror DTO.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EarlyTapDsp {
    /// Arrival delay in seconds relative to source emission.
    pub delay_s: f32,
    /// Listener-local unit direction vector (`+X` right, `+Y` up, `-Z` forward).
    pub direction_local: [f32; 3],
    /// Per-band linear reflection gains `[low, mid, high]`.
    pub gain: [f32; 3],
}

impl Default for EarlyTapDsp {
    fn default() -> Self {
        Self {
            delay_s: 0.0,
            direction_local: [0.0, 0.0, -1.0],
            gain: [0.0, 0.0, 0.0],
        }
    }
}

/// Complete spatial acoustic parameter frame for one sound source.
///
/// Self-contained mirror DTO with zero dependency on external audio or engine crates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialDspParams {
    /// Listener-local direction vector (`+X` right, `+Y` up, `-Z` forward).
    pub direction_local: [f32; 3],
    /// Direct-path per-band linear gain `[low, mid, high]`.
    pub direct_gain: [f32; 3],
    /// Occlusion low-pass cutoff frequency in Hz.
    pub muffle_cutoff_hz: f32,
    /// Direct-path propagation delay in seconds.
    pub propagation_delay_s: f32,
    /// Instantaneous Doppler playback ratio (`1.0` = stationary).
    pub doppler_ratio: f32,
    /// Directional early-reflection taps (capped at [`MAX_EARLY_TAPS`] = 16).
    pub early_taps: Vec<EarlyTapDsp>,
    /// Reverberation decay times `[low, mid, high]` in seconds.
    pub rt60_s: [f32; 3],
    /// Enclosed room volume in cubic meters.
    pub room_volume_m3: f32,
    /// Open-air crossfade factor in `[0.0, 1.0]` (`1.0` = completely dry outdoor field).
    pub outdoor_factor: f32,
}

impl Default for SpatialDspParams {
    fn default() -> Self {
        Self {
            direction_local: [0.0, 0.0, -1.0],
            direct_gain: [1.0, 1.0, 1.0],
            muffle_cutoff_hz: 20_000.0,
            propagation_delay_s: 0.0,
            doppler_ratio: 1.0,
            early_taps: Vec::new(),
            rt60_s: [0.45, 0.40, 0.30],
            room_volume_m3: 180.0,
            outdoor_factor: 0.0,
        }
    }
}

/// Pre-allocated directional early-reflection tap state.
#[derive(Debug, Clone, Copy)]
struct EarlyTapProcessor {
    active: bool,
    delay_l_samples: f32,
    delay_r_samples: f32,
    gain_l: f32,
    gain_r: f32,
    broad_gain: f32,
    shadow_coeffs_l: BiquadCoeffs,
    shadow_coeffs_r: BiquadCoeffs,
    shadow_state_l: BiquadState,
    shadow_state_r: BiquadState,
    tilt_coeffs: BiquadCoeffs,
    tilt_state: BiquadState,
}

impl Default for EarlyTapProcessor {
    fn default() -> Self {
        Self {
            active: false,
            delay_l_samples: 0.0,
            delay_r_samples: 0.0,
            gain_l: 0.0,
            gain_r: 0.0,
            broad_gain: 0.0,
            shadow_coeffs_l: BiquadCoeffs::identity(),
            shadow_coeffs_r: BiquadCoeffs::identity(),
            shadow_state_l: BiquadState::default(),
            shadow_state_r: BiquadState::default(),
            tilt_coeffs: BiquadCoeffs::identity(),
            tilt_state: BiquadState::default(),
        }
    }
}

impl EarlyTapProcessor {
    fn reset(&mut self) {
        self.shadow_state_l.reset();
        self.shadow_state_r.reset();
        self.tilt_state.reset();
    }

    fn configure(
        &mut self,
        tap: EarlyTapDsp,
        sample_rate_hz: f32,
        max_delay_samples: f32,
        mode: ListeningMode,
    ) {
        let base_delay_s = if tap.delay_s.is_finite() {
            tap.delay_s.clamp(0.0, MAX_EARLY_DELAY_S)
        } else {
            0.0
        };
        let low = clamp_gain(tap.gain[0]);
        let mid = clamp_gain(tap.gain[1]);
        let high = clamp_gain(tap.gain[2]);
        let broad = (low * 0.25 + mid * 0.5 + high * 0.25).clamp(0.0, MAX_BAND_GAIN);
        if broad < 1.0e-5 {
            self.active = false;
            return;
        }
        self.active = true;
        self.broad_gain = broad;

        // Compact high-shelf spectral tilt preserving low/high reflection energy ratio.
        let ratio = (high.max(1.0e-4) / low.max(1.0e-4)).clamp(0.03, 4.0);
        let tilt_db = 20.0 * ratio.log10();
        self.tilt_coeffs = BiquadCoeffs::high_shelf(sample_rate_hz, 2400.0, BUTTERWORTH_Q, tilt_db);

        let safe_max_delay = if max_delay_samples.is_finite() {
            max_delay_samples.max(0.0)
        } else {
            0.0
        };
        let base_samples = base_delay_s * sample_rate_hz;
        match mode {
            ListeningMode::HeadphonesBinaural => {
                let angles = HrtfAngles::from_direction(tap.direction_local);
                let (itd_l_s, itd_r_s) =
                    woodworth_itd_pair(tap.direction_local, DEFAULT_HEAD_RADIUS_M);
                self.delay_l_samples =
                    (base_samples + itd_l_s * sample_rate_hz).clamp(0.0, safe_max_delay);
                self.delay_r_samples =
                    (base_samples + itd_r_s * sample_rate_hz).clamp(0.0, safe_max_delay);

                let lateral_amt = angles.lateral_rad.sin().clamp(0.0, 1.0);
                let right_side = angles.pan >= 0.0;
                let (sl, gl) = head_shadow_filter(sample_rate_hz, lateral_amt, right_side);
                let (sr, gr) = head_shadow_filter(sample_rate_hz, lateral_amt, !right_side);
                self.shadow_coeffs_l = sl;
                self.shadow_coeffs_r = sr;
                self.gain_l = gl;
                self.gain_r = gr;
            }
            ListeningMode::SpeakersStereo => {
                let angles = HrtfAngles::from_direction(tap.direction_local);
                let (gl, gr) = crate::hrtf::constant_power_gains(angles.pan);
                let norm = std::f32::consts::SQRT_2;
                self.delay_l_samples = base_samples.clamp(0.0, safe_max_delay);
                self.delay_r_samples = self.delay_l_samples;
                self.shadow_coeffs_l = BiquadCoeffs::identity();
                self.shadow_coeffs_r = BiquadCoeffs::identity();
                self.gain_l = gl * norm;
                self.gain_r = gr * norm;
            }
        }
    }
}

/// Real-time, zero-allocation binaural spatial audio processor.
#[derive(Debug, Clone)]
pub struct BinauralSpatialProcessor {
    sample_rate_hz: f32,
    direct_delay: FractionalDelayLine,
    early_delay: FractionalDelayLine,
    direct_lpf_coeffs: BiquadCoeffs,
    target_lpf_coeffs: BiquadCoeffs,
    current_lpf_mix: f32,
    target_lpf_mix: f32,
    direct_lpf_state_1: BiquadState,
    direct_lpf_state_2: BiquadState,
    direct_eq: PassiveThreeBandFilter,
    direct_eq_scale: f32,
    hrtf: HrtfProcessor,
    taps: [EarlyTapProcessor; MAX_EARLY_TAPS],
    active_tap_count: usize,
    reverb: Fdn8Reverb,
    target_prop_delay_samples: f32,
    current_prop_delay_samples: f32,
    prop_delay_smooth_alpha: f32,
    doppler_ratio: f32,
    doppler_center_samples: f32,
    doppler_offset_samples: f32,
    doppler_headroom_samples: f32,
    outdoor_factor: f32,
    max_prop_delay_samples: f32,
}

impl BinauralSpatialProcessor {
    /// Initializes all scratch, delay, HRTF, early-reflection, and FDN-8 buffers.
    ///
    /// Typical sample rates are `24_000` Hz and `48_000` Hz.
    pub fn new(sample_rate_hz: u32) -> Result<Self, DspError> {
        if !(MIN_SAMPLE_RATE_HZ..=MAX_SAMPLE_RATE_HZ).contains(&sample_rate_hz) {
            return Err(DspError::UnsupportedSampleRate(sample_rate_hz));
        }
        let fs = sample_rate_hz as f32;
        let max_prop_samples = (MAX_PROPAGATION_DELAY_S * fs).ceil() as usize + 16;
        let max_early_samples = ((MAX_EARLY_DELAY_S + 0.002) * fs).ceil() as usize + 16;
        let prop_smooth = (1.0 - (-1.0 / (0.005 * fs)).exp()).clamp(0.0005, 1.0);

        let mut proc = Self {
            sample_rate_hz: fs,
            direct_delay: FractionalDelayLine::new(max_prop_samples),
            early_delay: FractionalDelayLine::new(max_early_samples),
            direct_lpf_coeffs: BiquadCoeffs::identity(),
            target_lpf_coeffs: BiquadCoeffs::identity(),
            current_lpf_mix: 0.0,
            target_lpf_mix: 0.0,
            direct_lpf_state_1: BiquadState::default(),
            direct_lpf_state_2: BiquadState::default(),
            direct_eq: PassiveThreeBandFilter::new(fs),
            direct_eq_scale: 1.0,
            hrtf: HrtfProcessor::new(fs),
            taps: [EarlyTapProcessor::default(); MAX_EARLY_TAPS],
            active_tap_count: 0,
            reverb: Fdn8Reverb::new(fs),
            target_prop_delay_samples: 0.0,
            current_prop_delay_samples: 0.0,
            prop_delay_smooth_alpha: prop_smooth,
            doppler_ratio: 1.0,
            doppler_center_samples: 0.0,
            doppler_offset_samples: 0.0,
            doppler_headroom_samples: (DOPPLER_HEADROOM_S * fs)
                .min(MAX_PROPAGATION_DELAY_S * fs * 0.4),
            outdoor_factor: 0.0,
            max_prop_delay_samples: (MAX_PROPAGATION_DELAY_S * fs).max(4.0),
        };
        proc.set_params_immediate(&SpatialDspParams::default());
        Ok(proc)
    }

    /// Returns the configured sample rate in Hz.
    #[must_use]
    pub fn sample_rate_hz(&self) -> u32 {
        self.sample_rate_hz as u32
    }

    /// Returns the active listening mode (`HeadphonesBinaural` or `SpeakersStereo`).
    #[must_use]
    pub fn listening_mode(&self) -> ListeningMode {
        self.hrtf.mode()
    }

    /// Switches between binaural headphone rendering and constant-power stereo panning.
    pub fn set_listening_mode(&mut self, mode: ListeningMode) {
        self.hrtf.set_mode(mode);
    }

    /// Returns the number of active early-reflection taps (`<= MAX_EARLY_TAPS`).
    #[must_use]
    pub fn active_tap_count(&self) -> usize {
        self.active_tap_count
    }

    /// Clears all internal delay lines and filter states.
    pub fn reset(&mut self) {
        self.direct_delay.reset();
        self.early_delay.reset();
        self.direct_lpf_state_1.reset();
        self.direct_lpf_state_2.reset();
        self.direct_eq.reset();
        self.hrtf.reset();
        for tap in &mut self.taps {
            tap.reset();
        }
        self.reverb.reset();
        self.doppler_offset_samples = 0.0;
        self.doppler_center_samples = 0.0;
    }

    /// Updates spatial parameters without allocating heap memory.
    pub fn set_params(&mut self, params: &SpatialDspParams) {
        self.apply_params(params, false);
    }

    /// Updates spatial parameters and snaps delay/gain smoothers immediately.
    pub fn set_params_immediate(&mut self, params: &SpatialDspParams) {
        self.apply_params(params, true);
    }

    fn apply_params(&mut self, params: &SpatialDspParams, immediate: bool) {
        // Occlusion low-pass (4th-order cascaded Butterworth) with smooth bypass crossfade.
        let open_threshold = self.sample_rate_hz * 0.43;
        let cutoff = if params.muffle_cutoff_hz.is_finite() {
            params.muffle_cutoff_hz
        } else {
            open_threshold
        };
        if cutoff >= open_threshold {
            self.target_lpf_mix = 0.0;
            self.target_lpf_coeffs =
                BiquadCoeffs::low_pass(self.sample_rate_hz, open_threshold, BUTTERWORTH_Q);
        } else {
            let clamped = cutoff.clamp(MIN_MUFFLE_HZ, open_threshold);
            self.target_lpf_mix = 1.0;
            self.target_lpf_coeffs =
                BiquadCoeffs::low_pass(self.sample_rate_hz, clamped, BUTTERWORTH_Q);
        }
        if immediate {
            self.current_lpf_mix = self.target_lpf_mix;
            self.direct_lpf_coeffs = self.target_lpf_coeffs;
        }

        // Direct 3-band EQ normalized into the passive [0, 1] filter range.
        let g = [
            clamp_gain(params.direct_gain[0]),
            clamp_gain(params.direct_gain[1]),
            clamp_gain(params.direct_gain[2]),
        ];
        let peak = g[0].max(g[1]).max(g[2]);
        if peak < 1.0e-6 {
            self.direct_eq_scale = 0.0;
            self.direct_eq.set_gains([0.0, 0.0, 0.0], 1.0);
        } else {
            self.direct_eq_scale = peak;
            let inv = 1.0 / peak;
            self.direct_eq
                .set_gains([g[0] * inv, g[1] * inv, g[2] * inv], 1.0);
        }

        // Propagation delay & Doppler ratio.
        let prop_s = if params.propagation_delay_s.is_finite() {
            params
                .propagation_delay_s
                .clamp(0.0, MAX_PROPAGATION_DELAY_S)
        } else {
            0.0
        };
        self.target_prop_delay_samples =
            (prop_s * self.sample_rate_hz).clamp(0.0, self.max_prop_delay_samples);
        self.doppler_ratio = if params.doppler_ratio.is_finite() {
            params
                .doppler_ratio
                .clamp(MIN_DOPPLER_RATIO, MAX_DOPPLER_RATIO)
        } else {
            1.0
        };
        if immediate {
            self.current_prop_delay_samples = self.target_prop_delay_samples;
            self.doppler_offset_samples = 0.0;
            self.doppler_center_samples = if (self.doppler_ratio - 1.0).abs() > 1.0e-5 {
                self.doppler_headroom_samples * 0.5
            } else {
                0.0
            };
        }

        // Direct HRTF direction.
        if immediate {
            self.hrtf.set_direction_immediate(params.direction_local);
        } else {
            self.hrtf.set_direction(params.direction_local);
        }

        // Copy up to MAX_EARLY_TAPS into fixed pre-allocated slots.
        let count = params.early_taps.len().min(MAX_EARLY_TAPS);
        let max_early_samples = self.early_delay.max_delay_samples() - 2.0;
        let mode = self.hrtf.mode();
        for i in 0..count {
            self.taps[i].configure(
                params.early_taps[i],
                self.sample_rate_hz,
                max_early_samples,
                mode,
            );
        }
        for i in count..MAX_EARLY_TAPS {
            self.taps[i].active = false;
        }
        self.active_tap_count = count;

        // Dynamic FDN-8 reverb.
        self.outdoor_factor = if params.outdoor_factor.is_finite() {
            params.outdoor_factor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if immediate {
            self.reverb.update_params_immediate(
                params.rt60_s,
                params.room_volume_m3,
                self.outdoor_factor,
            );
        } else {
            self.reverb
                .update_params(params.rt60_s, params.room_volume_m3, self.outdoor_factor);
        }
    }

    /// Processes a block of mono input samples into interleaved `[left, right]` stereo frames.
    ///
    /// Performs **zero heap allocations**. Non-finite inputs are sanitized to `0.0` and all
    /// outputs are soft-knee limited strictly inside `[-1.0, 1.0]`.
    pub fn process_block(&mut self, mono_in: &[f32], stereo_out: &mut [[f32; 2]]) {
        let frames = mono_in.len().min(stereo_out.len());
        let half_headroom = self.doppler_headroom_samples * 0.5;
        let taper_zone = (half_headroom * 0.25).max(1.0);

        for n in 0..frames {
            let dry = sanitize_sample(mono_in[n]);

            // Push into direct propagation buffer and advance symmetric Doppler slew.
            self.direct_delay.push(dry);
            self.current_prop_delay_samples += (self.target_prop_delay_samples
                - self.current_prop_delay_samples)
                * self.prop_delay_smooth_alpha;
            if (self.doppler_ratio - 1.0).abs() > 1.0e-5 {
                let delta = 1.0 - self.doppler_ratio;
                let base_delay = self.current_prop_delay_samples + self.doppler_center_samples;
                let current_total = (base_delay + self.doppler_offset_samples).max(0.0);
                let edge_taper = if delta < 0.0 {
                    (current_total / taper_zone).clamp(0.0, 1.0)
                } else {
                    let room_hi = (self.max_prop_delay_samples - current_total).max(0.0);
                    let offset_hi = (half_headroom - self.doppler_offset_samples).max(0.0);
                    (room_hi.min(offset_hi) / taper_zone).clamp(0.0, 1.0)
                };
                self.doppler_offset_samples = (self.doppler_offset_samples + delta * edge_taper)
                    .clamp(
                        -half_headroom - self.current_prop_delay_samples,
                        half_headroom,
                    );
            }
            let effective_delay = (self.current_prop_delay_samples
                + self.doppler_center_samples
                + self.doppler_offset_samples)
                .clamp(0.0, self.max_prop_delay_samples);
            let propagated = self.direct_delay.read_hermite(effective_delay);

            // Push propagated signal into shared early-reflection buffer.
            self.early_delay.push(propagated);

            // 4th-order occlusion / muffling low-pass with smooth coefficient & bypass crossfade.
            self.current_lpf_mix +=
                (self.target_lpf_mix - self.current_lpf_mix) * self.prop_delay_smooth_alpha;
            self.direct_lpf_coeffs
                .smooth_toward(&self.target_lpf_coeffs, self.prop_delay_smooth_alpha);
            let muffled = if self.current_lpf_mix < 1.0e-5 && self.target_lpf_mix < 1.0e-5 {
                propagated
            } else {
                let s1 = self
                    .direct_lpf_state_1
                    .process(&self.direct_lpf_coeffs, propagated);
                let filtered = self.direct_lpf_state_2.process(&self.direct_lpf_coeffs, s1);
                propagated + (filtered - propagated) * self.current_lpf_mix
            };
            let direct_mono = self.direct_eq.process(muffled) * self.direct_eq_scale;

            // Direct-path binaural HRTF or constant-power loudspeaker pan.
            let direct_lr = self.hrtf.process_sample(direct_mono);
            let mut out_l = direct_lr[0];
            let mut out_r = direct_lr[1];

            // Up to 16 directional binaural early-reflection taps.
            let mut early_energy_send = 0.0_f32;
            for i in 0..self.active_tap_count {
                let tap = &mut self.taps[i];
                if !tap.active {
                    continue;
                }
                let raw_l = self.early_delay.read_hermite(tap.delay_l_samples);
                let raw_r = self.early_delay.read_hermite(tap.delay_r_samples);
                let tap_mono = (raw_l + raw_r) * 0.5;
                let tilted_mono = tap.tilt_state.process(&tap.tilt_coeffs, tap_mono);
                let tl = tap.shadow_state_l.process(&tap.shadow_coeffs_l, raw_l);
                let tr = tap.shadow_state_r.process(&tap.shadow_coeffs_r, raw_r);
                // Blend tilt filter cleanly so each tap keeps distinct ITD timing and tonal color.
                let diff_l = (tilted_mono - tap_mono) * 0.5;
                let g = tap.broad_gain * EARLY_SEND_GAIN;
                out_l += (tl + diff_l) * tap.gain_l * g;
                out_r += (tr + diff_l) * tap.gain_r * g;
                early_energy_send += tap_mono * tap.broad_gain;
            }

            // Dynamic Hadamard FDN-8 late reverb send (direct + early diffuse energy).
            let reverb_in = (direct_mono + early_energy_send * 0.25) * REVERB_SEND_GAIN;
            let wet_lr = self.reverb.process_sample(reverb_in);
            out_l += wet_lr[0];
            out_r += wet_lr[1];

            stereo_out[n] = [soft_limit(out_l), soft_limit(out_r)];
        }

        // Zero any trailing frames when output slice exceeds input slice.
        for frame in stereo_out.iter_mut().skip(frames) {
            *frame = [0.0, 0.0];
        }
    }
}

#[inline]
fn clamp_gain(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, MAX_BAND_GAIN)
    } else {
        0.0
    }
}
