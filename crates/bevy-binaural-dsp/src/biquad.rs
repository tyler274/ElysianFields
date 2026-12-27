//! Direct Form II Transposed biquad filters and passive TPT 3-band damping.

use std::f32::consts::PI;

use crate::sanitize_sample;

const DENORMAL_GUARD: f32 = 1.0e-24;
const MIN_FREQ_HZ: f32 = 20.0;
const MAX_NYQUIST_RATIO: f32 = 0.45;
const MIN_Q: f32 = 0.1;
const MAX_Q: f32 = 12.0;
const MIN_GAIN_DB: f32 = -36.0;
const MAX_GAIN_DB: f32 = 18.0;

/// Normalized biquad filter coefficients (`a0` folded into `b0..a2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BiquadCoeffs {
    pub b0: f32,
    pub b1: f32,
    pub b2: f32,
    pub a1: f32,
    pub a2: f32,
}

impl Default for BiquadCoeffs {
    fn default() -> Self {
        Self::identity()
    }
}

impl BiquadCoeffs {
    /// Unity pass-through coefficients.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        }
    }

    fn clamp_freq(freq_hz: f32, sample_rate_hz: f32) -> f32 {
        let max_hz = (sample_rate_hz * MAX_NYQUIST_RATIO).max(MIN_FREQ_HZ + 1.0);
        let f = if freq_hz.is_finite() { freq_hz } else { max_hz };
        f.clamp(MIN_FREQ_HZ, max_hz)
    }

    fn clamp_q(q: f32) -> f32 {
        if q.is_finite() {
            q.clamp(MIN_Q, MAX_Q)
        } else {
            core::f32::consts::FRAC_1_SQRT_2
        }
    }

    fn clamp_db(gain_db: f32) -> f32 {
        if gain_db.is_finite() {
            gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB)
        } else {
            0.0
        }
    }

    fn normalize(b0: f32, b1: f32, b2: f32, a0: f32, a1: f32, a2: f32) -> Self {
        if !a0.is_finite() || a0.abs() < 1.0e-12 {
            return Self::identity();
        }
        let inv = 1.0 / a0;
        let coeffs = Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
        };
        if coeffs.b0.is_finite()
            && coeffs.b1.is_finite()
            && coeffs.b2.is_finite()
            && coeffs.a1.is_finite()
            && coeffs.a2.is_finite()
        {
            coeffs
        } else {
            Self::identity()
        }
    }

    fn valid_sample_rate(sample_rate_hz: f32) -> bool {
        sample_rate_hz.is_finite() && sample_rate_hz > 0.0
    }

    /// Second-order low-pass filter (RBJ Audio EQ Cookbook).
    #[must_use]
    pub fn low_pass(sample_rate_hz: f32, freq_hz: f32, q: f32) -> Self {
        if !Self::valid_sample_rate(sample_rate_hz) {
            return Self::identity();
        }
        let f = Self::clamp_freq(freq_hz, sample_rate_hz);
        let q = Self::clamp_q(q);
        let w0 = 2.0 * PI * f / sample_rate_hz;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        let one_minus_cos = 1.0 - cos_w;
        Self::normalize(
            one_minus_cos * 0.5,
            one_minus_cos,
            one_minus_cos * 0.5,
            1.0 + alpha,
            -2.0 * cos_w,
            1.0 - alpha,
        )
    }

    /// Second-order high-shelf filter (RBJ Audio EQ Cookbook).
    #[must_use]
    pub fn high_shelf(sample_rate_hz: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if !Self::valid_sample_rate(sample_rate_hz) {
            return Self::identity();
        }
        let db = Self::clamp_db(gain_db);
        if db.abs() < 1.0e-4 {
            return Self::identity();
        }
        let f = Self::clamp_freq(freq_hz, sample_rate_hz);
        let q = Self::clamp_q(q);
        let a = 10.0_f32.powf(db / 40.0);
        let w0 = 2.0 * PI * f / sample_rate_hz;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        Self::normalize(
            a * ((a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w),
            a * ((a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha),
            (a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha,
            2.0 * ((a - 1.0) - (a + 1.0) * cos_w),
            (a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha,
        )
    }

    /// Second-order low-shelf filter (RBJ Audio EQ Cookbook).
    #[must_use]
    pub fn low_shelf(sample_rate_hz: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if !Self::valid_sample_rate(sample_rate_hz) {
            return Self::identity();
        }
        let db = Self::clamp_db(gain_db);
        if db.abs() < 1.0e-4 {
            return Self::identity();
        }
        let f = Self::clamp_freq(freq_hz, sample_rate_hz);
        let q = Self::clamp_q(q);
        let a = 10.0_f32.powf(db / 40.0);
        let w0 = 2.0 * PI * f / sample_rate_hz;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;
        Self::normalize(
            a * ((a + 1.0) - (a - 1.0) * cos_w + two_sqrt_a_alpha),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w),
            a * ((a + 1.0) - (a - 1.0) * cos_w - two_sqrt_a_alpha),
            (a + 1.0) + (a - 1.0) * cos_w + two_sqrt_a_alpha,
            -2.0 * ((a - 1.0) + (a + 1.0) * cos_w),
            (a + 1.0) + (a - 1.0) * cos_w - two_sqrt_a_alpha,
        )
    }

    /// Second-order peaking EQ filter (RBJ Audio EQ Cookbook).
    #[must_use]
    pub fn peaking(sample_rate_hz: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        if !Self::valid_sample_rate(sample_rate_hz) {
            return Self::identity();
        }
        let db = Self::clamp_db(gain_db);
        if db.abs() < 1.0e-4 {
            return Self::identity();
        }
        let f = Self::clamp_freq(freq_hz, sample_rate_hz);
        let q = Self::clamp_q(q);
        let a = 10.0_f32.powf(db / 40.0);
        let w0 = 2.0 * PI * f / sample_rate_hz;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * q);
        Self::normalize(
            1.0 + alpha * a,
            -2.0 * cos_w,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cos_w,
            1.0 - alpha / a,
        )
    }

    /// Smoothly interpolates filter coefficients toward `target` by factor `alpha`,
    /// keeping the result strictly inside the 2nd-order Jury stability triangle.
    #[inline]
    pub fn smooth_toward(&mut self, target: &Self, alpha: f32) {
        let a = if alpha.is_finite() {
            alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let b0 = self.b0 + (target.b0 - self.b0) * a;
        let b1 = self.b1 + (target.b1 - self.b1) * a;
        let b2 = self.b2 + (target.b2 - self.b2) * a;
        let a1 = self.a1 + (target.a1 - self.a1) * a;
        let a2 = self.a2 + (target.a2 - self.a2) * a;
        let stable = a2 < 1.0 && a1.abs() < 1.0 + a2;
        if stable
            && b0.is_finite()
            && b1.is_finite()
            && b2.is_finite()
            && a1.is_finite()
            && a2.is_finite()
        {
            self.b0 = b0;
            self.b1 = b1;
            self.b2 = b2;
            self.a1 = a1;
            self.a2 = a2;
        } else {
            *self = *target;
        }
    }

    /// Evaluates the complex magnitude response `|H(e^{j w})|` at `freq_hz`.
    #[must_use]
    pub fn magnitude_at(&self, freq_hz: f32, sample_rate_hz: f32) -> f32 {
        if !freq_hz.is_finite() || !Self::valid_sample_rate(sample_rate_hz) {
            return 0.0;
        }
        let w = 2.0 * PI * freq_hz / sample_rate_hz;
        let (s1, c1) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let num_re = self.b0 + self.b1 * c1 + self.b2 * c2;
        let num_im = -(self.b1 * s1 + self.b2 * s2);
        let den_re = 1.0 + self.a1 * c1 + self.a2 * c2;
        let den_im = -(self.a1 * s1 + self.a2 * s2);
        let num_mag = (num_re * num_re + num_im * num_im).sqrt();
        let den_mag = (den_re * den_re + den_im * den_im).sqrt().max(1.0e-12);
        let mag = num_mag / den_mag;
        if mag.is_finite() { mag } else { 0.0 }
    }
}

/// Direct Form II Transposed biquad state.
#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    /// Clears internal delay state to zero.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Processes a single sample through `coeffs`.
    #[inline]
    pub fn process(&mut self, coeffs: &BiquadCoeffs, input: f32) -> f32 {
        let x = sanitize_sample(input);
        let y = coeffs.b0 * x + self.z1;
        let mut z1 = coeffs.b1 * x - coeffs.a1 * y + self.z2;
        let mut z2 = coeffs.b2 * x - coeffs.a2 * y;
        if z1.abs() < DENORMAL_GUARD {
            z1 = 0.0;
        }
        if z2.abs() < DENORMAL_GUARD {
            z2 = 0.0;
        }
        if !z1.is_finite() || !z2.is_finite() || !y.is_finite() {
            self.z1 = 0.0;
            self.z2 = 0.0;
            return 0.0;
        }
        self.z1 = z1;
        self.z2 = z2;
        y
    }
}

/// One-pole topology-preserving transform (TPT) low-pass filter.
///
/// Matches the exact bilinear transform of `1 / (1 + s / w_c)`, so the
/// discrete-time 3-band convex combination built from two TPT stages has
/// strictly bounded magnitude `<= max(g_low, g_mid, g_high)` at every frequency.
#[derive(Debug, Clone, Copy, Default)]
pub struct TptOnePole {
    g: f32,
    z1: f32,
}

impl TptOnePole {
    /// Creates a new one-pole TPT low-pass filter.
    #[must_use]
    pub fn new(sample_rate_hz: f32, cutoff_hz: f32) -> Self {
        let mut filter = Self::default();
        filter.set_cutoff(sample_rate_hz, cutoff_hz);
        filter
    }

    /// Updates the cutoff frequency in Hz.
    pub fn set_cutoff(&mut self, sample_rate_hz: f32, cutoff_hz: f32) {
        if !sample_rate_hz.is_finite() || sample_rate_hz <= 0.0 {
            self.g = 1.0e-5;
            return;
        }
        let max_hz = (sample_rate_hz * MAX_NYQUIST_RATIO).max(MIN_FREQ_HZ + 1.0);
        let f = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(MIN_FREQ_HZ, max_hz)
        } else {
            max_hz
        };
        let t = (PI * f / sample_rate_hz).tan();
        let raw_g = if t.is_finite() && t > 0.0 {
            t / (1.0 + t)
        } else if t.is_infinite() && t.is_sign_positive() {
            0.9999
        } else {
            1.0e-5
        };
        self.g = if raw_g.is_finite() {
            raw_g.clamp(1.0e-5, 0.9999)
        } else {
            1.0e-5
        };
    }

    /// Clears internal filter state.
    pub fn reset(&mut self) {
        self.z1 = 0.0;
    }

    /// Processes a single sample and returns the low-pass output.
    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let x = sanitize_sample(input);
        let v = (x - self.z1) * self.g;
        let lp = v + self.z1;
        let mut next = lp + v;
        if next.abs() < DENORMAL_GUARD || !next.is_finite() {
            next = 0.0;
        }
        self.z1 = next;
        sanitize_sample(lp)
    }

    /// Returns the bilinear tangent coefficient `g`.
    #[cfg(test)]
    #[must_use]
    pub fn coeff_g(&self) -> f32 {
        self.g
    }
}

/// Passive 3-band gain / damping filter constructed from two TPT one-pole splits.
///
/// Output is `g_low * H1 + g_mid * (H2 - H1) + g_high * (1 - H2)`.
/// For any non-negative gains `[g_low, g_mid, g_high]` in `[0, G]`, the
/// magnitude response is provably `<= G` at every discrete frequency `0..pi`.
#[derive(Debug, Clone, Copy)]
pub struct PassiveThreeBandFilter {
    lp_low: TptOnePole,
    lp_high: TptOnePole,
    gains: [f32; 3],
}

impl PassiveThreeBandFilter {
    /// Crossover between low and mid bands in Hz.
    pub const LOW_CROSSOVER_HZ: f32 = 350.0;
    /// Crossover between mid and high bands in Hz.
    pub const HIGH_CROSSOVER_HZ: f32 = 3200.0;

    /// Constructs a new 3-band passive filter with unity gains.
    #[must_use]
    pub fn new(sample_rate_hz: f32) -> Self {
        Self {
            lp_low: TptOnePole::new(sample_rate_hz, Self::LOW_CROSSOVER_HZ),
            lp_high: TptOnePole::new(sample_rate_hz, Self::HIGH_CROSSOVER_HZ),
            gains: [1.0, 1.0, 1.0],
        }
    }

    /// Updates band gains `[low, mid, high]`, clamping each into `[0.0, max_gain]`.
    pub fn set_gains(&mut self, gains: [f32; 3], max_gain: f32) {
        let cap = if max_gain.is_finite() {
            max_gain.max(0.0)
        } else {
            1.0
        };
        for (slot, &g) in self.gains.iter_mut().zip(gains.iter()) {
            *slot = if g.is_finite() {
                g.clamp(0.0, cap)
            } else {
                0.0
            };
        }
    }

    /// Clears internal filter states.
    pub fn reset(&mut self) {
        self.lp_low.reset();
        self.lp_high.reset();
    }

    /// Processes a single sample.
    #[inline]
    pub fn process(&mut self, input: f32) -> f32 {
        let x = sanitize_sample(input);
        let low = self.lp_low.process(x);
        let lp_high = self.lp_high.process(x);
        let mid = lp_high - low;
        let high = x - lp_high;
        sanitize_sample(self.gains[0] * low + self.gains[1] * mid + self.gains[2] * high)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_three_band_respects_all_corner_magnitude_bounds() {
        let fs = 48_000.0_f32;
        let g_max = 0.9985_f32;
        let lp1 = TptOnePole::new(fs, PassiveThreeBandFilter::LOW_CROSSOVER_HZ);
        let lp2 = TptOnePole::new(fs, PassiveThreeBandFilter::HIGH_CROSSOVER_HZ);
        let t1 = lp1.coeff_g() / (1.0 - lp1.coeff_g());
        let t2 = lp2.coeff_g() / (1.0 - lp2.coeff_g());

        // Check all 8 extreme vertices of [0, g_max]^3 across log-spaced frequencies.
        let mut worst = 0.0_f32;
        for mask in 0..8_u8 {
            let gl = if mask & 1 != 0 { g_max } else { 0.0 };
            let gm = if mask & 2 != 0 { g_max } else { 0.0 };
            let gh = if mask & 4 != 0 { g_max } else { 0.0 };
            for step in 0..=400 {
                let frac = step as f32 / 400.0;
                let w = PI * (frac * frac) * 0.999;
                let tw = (w * 0.5).tan();
                let u1 = tw / t1;
                let u2 = tw / t2;
                let d1 = 1.0 + u1 * u1;
                let d2 = 1.0 + u2 * u2;
                let h1 = (1.0 / d1, -u1 / d1);
                let h2 = (1.0 / d2, -u2 / d2);
                let mid = (h2.0 - h1.0, h2.1 - h1.1);
                let high = (1.0 - h2.0, -h2.1);
                let re = gl * h1.0 + gm * mid.0 + gh * high.0;
                let im = gl * h1.1 + gm * mid.1 + gh * high.1;
                let mag = (re * re + im * im).sqrt();
                worst = worst.max(mag);
                assert!(
                    mag <= g_max + 1.0e-5,
                    "mask={mask} w={w} mag={mag} > g_max={g_max}"
                );
            }
        }
        assert!(worst <= g_max + 1.0e-5);
    }
}
