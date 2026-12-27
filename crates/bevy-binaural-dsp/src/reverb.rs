//! Unitary Hadamard FDN-8 dynamic late reverberation with passive 3-band damping.

use crate::biquad::PassiveThreeBandFilter;
use crate::delay::FractionalDelayLine;
use crate::{MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ, sanitize_sample};

/// Number of feedback delay network channels.
pub const FDN_CHANNELS: usize = 8;
/// Mutually prime delay lengths at 48 kHz for a medium reference room.
pub const BASE_DELAYS_48K: [usize; FDN_CHANNELS] = [1399, 1601, 1877, 2111, 2411, 2749, 3079, 3499];
/// Strict upper bound on per-band feedback gain (provably `< 0.999` for zero runaway).
pub const MAX_FEEDBACK_GAIN: f32 = 0.9985;

const INV_SQRT_8: f32 = core::f32::consts::FRAC_1_SQRT_2 * 0.5;
const DAMPING_REFRESH_INTERVAL: u32 = 32;
const REF_SAMPLE_RATE_HZ: f32 = 48_000.0;
const REF_ROOM_VOLUME_M3: f32 = 250.0;
const MIN_ROOM_VOLUME_M3: f32 = 8.0;
const MAX_ROOM_VOLUME_M3: f32 = 200_000.0;
const MIN_ROOM_SCALE: f32 = 0.45;
const MAX_ROOM_SCALE: f32 = 2.2;
const MIN_RT60_S: f32 = 0.05;
const MAX_RT60_S: f32 = 12.0;
const BASE_WET_GAIN: f32 = 0.42;
const DELAY_SMOOTH_TIME_S: f32 = 0.05;

/// Asymmetric unit-norm input distribution exciting all eight Hadamard eigenmodes.
const INPUT_WEIGHTS: [f32; FDN_CHANNELS] = [
    0.422_141, 0.358_820, -0.316_606, 0.379_927, -0.337_713, 0.295_499, 0.401_034, -0.274_392,
];

/// Applies the orthonormal 8x8 Walsh-Hadamard matrix `H_8 / sqrt(8)` in place.
///
/// Preserves Euclidean energy: `||H_8 x / sqrt(8)||_2 == ||x||_2`.
#[inline]
pub fn hadamard8_orthonormal(x: &mut [f32; FDN_CHANNELS]) {
    // Stage 1: stride 1
    let mut i = 0;
    while i < FDN_CHANNELS {
        let a = x[i];
        let b = x[i + 1];
        x[i] = a + b;
        x[i + 1] = a - b;
        i += 2;
    }
    // Stage 2: stride 2
    for base in [0usize, 4usize] {
        for k in 0..2 {
            let a = x[base + k];
            let b = x[base + k + 2];
            x[base + k] = a + b;
            x[base + k + 2] = a - b;
        }
    }
    // Stage 3: stride 4 with unitary normalization
    for k in 0..4 {
        let a = x[k];
        let b = x[k + 4];
        x[k] = (a + b) * INV_SQRT_8;
        x[k + 4] = (a - b) * INV_SQRT_8;
    }
}

/// Computes the feedback attenuation gain for a delay line length and target RT60.
///
/// Strictly bounded to `[0.0, MAX_FEEDBACK_GAIN]` (`< 0.999`).
#[must_use]
pub fn rt60_feedback_gain(delay_s: f32, rt60_s: f32) -> f32 {
    if !delay_s.is_finite() || !rt60_s.is_finite() || delay_s <= 0.0 || rt60_s <= 0.0 {
        return 0.0;
    }
    let rt = rt60_s.clamp(MIN_RT60_S, MAX_RT60_S);
    let g = 10.0_f32.powf((-3.0 * delay_s) / rt);
    if g.is_finite() {
        g.clamp(0.0, MAX_FEEDBACK_GAIN)
    } else {
        0.0
    }
}

/// Dynamic 8-channel feedback delay network late reverb.
#[derive(Debug, Clone)]
pub struct Fdn8Reverb {
    sample_rate_hz: f32,
    lines: Vec<FractionalDelayLine>,
    damping: [PassiveThreeBandFilter; FDN_CHANNELS],
    current_delays: [f32; FDN_CHANNELS],
    target_delays: [f32; FDN_CHANNELS],
    delay_smooth_alpha: f32,
    current_wet_gain: f32,
    target_wet_gain: f32,
    wet_smooth_alpha: f32,
    rt60_s: [f32; 3],
    outdoor_factor: f32,
    damping_refresh_countdown: u32,
}

impl Fdn8Reverb {
    /// Allocates all eight mutually prime delay lines for `sample_rate_hz`.
    ///
    /// Non-finite or non-positive sample rates fall back to `48_000.0` Hz; finite
    /// positive rates are clamped to `[MIN_SAMPLE_RATE_HZ, MAX_SAMPLE_RATE_HZ]`.
    #[must_use]
    pub fn new(sample_rate_hz: f32) -> Self {
        let sr = if sample_rate_hz.is_finite() && sample_rate_hz > 0.0 {
            sample_rate_hz.clamp(MIN_SAMPLE_RATE_HZ as f32, MAX_SAMPLE_RATE_HZ as f32)
        } else {
            REF_SAMPLE_RATE_HZ
        };
        let sr_scale = sr / REF_SAMPLE_RATE_HZ;
        let mut lines = Vec::with_capacity(FDN_CHANNELS);
        let mut current_delays = [0.0; FDN_CHANNELS];
        for (i, &base) in BASE_DELAYS_48K.iter().enumerate() {
            let max_len = ((base as f32) * sr_scale * MAX_ROOM_SCALE).ceil() as usize + 8;
            lines.push(FractionalDelayLine::new(max_len));
            current_delays[i] = ((base as f32) * sr_scale).max(4.0);
        }
        let delay_smooth_alpha =
            (1.0 - (-1.0 / (DELAY_SMOOTH_TIME_S * sr)).exp()).clamp(0.0001, 1.0);
        let wet_smooth_alpha = (1.0 - (-1.0 / (0.01 * sr)).exp()).clamp(0.0005, 1.0);

        let mut reverb = Self {
            sample_rate_hz: sr,
            lines,
            damping: [PassiveThreeBandFilter::new(sr); FDN_CHANNELS],
            current_delays,
            target_delays: current_delays,
            delay_smooth_alpha,
            current_wet_gain: BASE_WET_GAIN,
            target_wet_gain: BASE_WET_GAIN,
            wet_smooth_alpha,
            rt60_s: [0.45, 0.40, 0.30],
            outdoor_factor: 0.0,
            damping_refresh_countdown: 0,
        };
        reverb.update_params_immediate([0.45, 0.40, 0.30], REF_ROOM_VOLUME_M3, 0.0);
        reverb
    }

    /// Clears all delay buffers and damping filter states.
    pub fn reset(&mut self) {
        for line in &mut self.lines {
            line.reset();
        }
        for filter in &mut self.damping {
            filter.reset();
        }
    }

    /// Updates target reverb parameters smoothly from ray-traced acoustics.
    pub fn update_params(&mut self, rt60_s: [f32; 3], room_volume_m3: f32, outdoor_factor: f32) {
        let outdoor = if outdoor_factor.is_finite() {
            outdoor_factor.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.outdoor_factor = outdoor;

        let vol = if room_volume_m3.is_finite() {
            room_volume_m3.clamp(MIN_ROOM_VOLUME_M3, MAX_ROOM_VOLUME_M3)
        } else {
            REF_ROOM_VOLUME_M3
        };
        let room_scale = (vol / REF_ROOM_VOLUME_M3)
            .cbrt()
            .clamp(MIN_ROOM_SCALE, MAX_ROOM_SCALE);
        let sr_scale = self.sample_rate_hz / REF_SAMPLE_RATE_HZ;

        let indoor_mix = (1.0 - outdoor).clamp(0.0, 1.0);
        // Smooth outdoor crossfade: completely dry at outdoor_factor == 1.0.
        self.target_wet_gain = indoor_mix * indoor_mix.sqrt() * BASE_WET_GAIN;

        for (i, &base) in BASE_DELAYS_48K.iter().enumerate() {
            let max_d = (self.lines[i].max_delay_samples() - 2.0).max(4.0);
            let len = ((base as f32) * sr_scale * room_scale).clamp(4.0, max_d);
            self.target_delays[i] = len;
        }

        for (slot, &rt_raw) in self.rt60_s.iter_mut().zip(rt60_s.iter()) {
            let rt = if rt_raw.is_finite() {
                rt_raw.clamp(MIN_RT60_S, MAX_RT60_S)
            } else {
                MIN_RT60_S
            };
            // Scale effective RT60 down smoothly when transitioning outdoors.
            *slot = (rt * indoor_mix).max(MIN_RT60_S);
        }

        self.refresh_damping_gains();
    }

    /// Updates reverb parameters and snaps delay/wet smoothers immediately.
    pub fn update_params_immediate(
        &mut self,
        rt60_s: [f32; 3],
        room_volume_m3: f32,
        outdoor_factor: f32,
    ) {
        self.update_params(rt60_s, room_volume_m3, outdoor_factor);
        self.current_delays = self.target_delays;
        self.current_wet_gain = self.target_wet_gain;
        self.refresh_damping_gains();
    }

    /// Returns the currently configured effective RT60 values `[low, mid, high]`.
    #[must_use]
    pub fn effective_rt60_s(&self) -> [f32; 3] {
        self.rt60_s
    }

    fn refresh_damping_gains(&mut self) {
        for i in 0..FDN_CHANNELS {
            let delay_s = self.current_delays[i] / self.sample_rate_hz;
            let gains = [
                rt60_feedback_gain(delay_s, self.rt60_s[0]),
                rt60_feedback_gain(delay_s, self.rt60_s[1]),
                rt60_feedback_gain(delay_s, self.rt60_s[2]),
            ];
            self.damping[i].set_gains(gains, MAX_FEEDBACK_GAIN);
        }
    }

    /// Processes a single mono send sample and returns decorrelated stereo late reverb.
    #[inline]
    pub fn process_sample(&mut self, mono_send: f32) -> [f32; 2] {
        let send = sanitize_sample(mono_send);
        self.current_wet_gain +=
            (self.target_wet_gain - self.current_wet_gain) * self.wet_smooth_alpha;

        let mut raw = [0.0_f32; FDN_CHANNELS];
        let mut damped = [0.0_f32; FDN_CHANNELS];
        let mut delay_slewing = false;

        for i in 0..FDN_CHANNELS {
            let diff = self.target_delays[i] - self.current_delays[i];
            if diff.abs() > 0.5 {
                delay_slewing = true;
            }
            self.current_delays[i] += diff * self.delay_smooth_alpha;
            let r = self.lines[i].read_linear(self.current_delays[i]);
            raw[i] = r;
            damped[i] = self.damping[i].process(r);
        }

        if delay_slewing {
            if self.damping_refresh_countdown == 0 {
                self.refresh_damping_gains();
                self.damping_refresh_countdown = DAMPING_REFRESH_INTERVAL;
            } else {
                self.damping_refresh_countdown -= 1;
            }
        } else if self.damping_refresh_countdown != 0 {
            self.refresh_damping_gains();
            self.damping_refresh_countdown = 0;
        }

        hadamard8_orthonormal(&mut damped);

        let wet_send = send * self.current_wet_gain;
        for i in 0..FDN_CHANNELS {
            let next = wet_send * INPUT_WEIGHTS[i] + damped[i];
            self.lines[i].push(sanitize_sample(next));
        }

        // Mutually orthogonal unit-norm stereo readout vectors.
        let left =
            (raw[0] - raw[1] + raw[2] - raw[3] + raw[4] - raw[5] + raw[6] - raw[7]) * INV_SQRT_8;
        let right =
            (raw[0] + raw[1] - raw[2] - raw[3] + raw[4] + raw[5] - raw[6] - raw[7]) * INV_SQRT_8;

        // Output scale fades cleanly to exact 0.0 when fully outdoors.
        let out_gate = if self.outdoor_factor >= 0.9999 {
            0.0
        } else {
            1.0
        };
        [
            sanitize_sample(left * out_gate),
            sanitize_sample(right * out_gate),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hadamard8_is_strictly_orthonormal() {
        let input = [1.2, -0.5, 0.7, 2.1, -1.8, 0.3, -0.9, 1.4];
        let mut transformed = input;
        hadamard8_orthonormal(&mut transformed);

        let norm_in: f32 = input.iter().map(|v| v * v).sum();
        let norm_out: f32 = transformed.iter().map(|v| v * v).sum();
        assert!((norm_in - norm_out).abs() < 1.0e-4);

        // Involution property: H * H == I.
        hadamard8_orthonormal(&mut transformed);
        for (a, b) in input.iter().zip(transformed.iter()) {
            assert!((a - b).abs() < 1.0e-4);
        }
    }

    #[test]
    fn feedback_gain_strictly_bounded_below_limit() {
        assert!(rt60_feedback_gain(0.001, 100.0) <= MAX_FEEDBACK_GAIN);
        assert!(rt60_feedback_gain(0.001, f32::INFINITY) == 0.0);
        assert!(rt60_feedback_gain(0.05, -2.0) == 0.0);
        assert!(rt60_feedback_gain(f32::NAN, 1.0) == 0.0);
        const {
            assert!(MAX_FEEDBACK_GAIN < 0.999);
        }
    }
}
