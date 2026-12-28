//! Analytic Woodworth spherical-head ITD, head-shadow ILD, and pinna EQ.

use std::f32::consts::{FRAC_PI_2, SQRT_2};

use serde::{Deserialize, Serialize};

use crate::biquad::{BiquadCoeffs, BiquadState};
use crate::delay::FractionalDelayLine;
use crate::{
    DEFAULT_HEAD_RADIUS_M, MAX_SAMPLE_RATE_HZ, MIN_SAMPLE_RATE_HZ, SPEED_OF_SOUND_M_S,
    sanitize_sample,
};

/// Base common sample offset applied to both ears so 4-point Hermite reads stay causal.
const BASE_DELAY_SAMPLES: f32 = 2.0;
/// Maximum expected ITD headroom for buffer pre-allocation (~2 ms).
const MAX_ITD_BUFFER_S: f32 = 0.002;
/// Minimum smoothing time constant for click-free delay updates (seconds).
const DELAY_SMOOTH_TIME_S: f32 = 0.004;
/// Q factor for Butterworth-style shelving filters.
const SHELF_Q: f32 = std::f32::consts::FRAC_1_SQRT_2;

/// Target playback monitoring configuration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ListeningMode {
    /// Full headphone binaural rendering (Woodworth ITD + head-shadow ILD + pinna cues).
    #[default]
    HeadphonesBinaural,
    /// Constant-power stereo loudspeaker panning without cross-ear headphone delay.
    SpeakersStereo,
}

/// Spherical listener-local directional angles.
///
/// Uses right-handed listener coordinates: `+X` right, `+Y` up, `-Z` forward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HrtfAngles {
    /// Lateral angle from the median plane in `[0, pi/2]` radians.
    pub lateral_rad: f32,
    /// Elevation angle from the horizontal plane in `[-pi/2, +pi/2]` radians.
    pub elevation_rad: f32,
    /// Signed front/back projection (`+1.0` directly ahead, `-1.0` directly behind).
    pub front_back: f32,
    /// Signed lateral pan (`-1.0` hard left, `+1.0` hard right).
    pub pan: f32,
}

impl HrtfAngles {
    /// Normalizes a listener-local direction vector and extracts spherical angles.
    ///
    /// Zero or non-finite vectors fall back safely to straight ahead `[0, 0, -1]`.
    #[must_use]
    pub fn from_direction(direction_local: [f32; 3]) -> Self {
        let dir = normalize_direction(direction_local);
        let pan = dir[0].clamp(-1.0, 1.0);
        let lateral_rad = pan.abs().asin();
        let elevation_rad = dir[1].clamp(-1.0, 1.0).asin();
        let front_back = (-dir[2]).clamp(-1.0, 1.0);
        Self {
            lateral_rad,
            elevation_rad,
            front_back,
            pan,
        }
    }
}

/// Sanitizes and normalizes a direction vector; defaults to forward `[0, 0, -1]`.
#[must_use]
pub fn normalize_direction(direction_local: [f32; 3]) -> [f32; 3] {
    let x = sanitize_sample(direction_local[0]);
    let y = sanitize_sample(direction_local[1]);
    let z = sanitize_sample(direction_local[2]);
    let len_sq = x * x + y * y + z * z;
    if !len_sq.is_finite() || len_sq < 1.0e-12 {
        return [0.0, 0.0, -1.0];
    }
    let inv_len = len_sq.sqrt().recip();
    [x * inv_len, y * inv_len, z * inv_len]
}

/// Computes analytic Woodworth spherical-head interaural time difference in seconds.
///
/// Formula for `0 <= theta <= pi/2`:
/// `dt = (a / c) * (theta + sin(theta))`, symmetric between front and rear hemispheres.
#[must_use]
pub fn woodworth_itd_seconds(lateral_rad: f32, head_radius_m: f32) -> f32 {
    let theta = if lateral_rad.is_finite() {
        lateral_rad.abs().clamp(0.0, FRAC_PI_2)
    } else {
        0.0
    };
    let max_radius_m = (crate::hrtf_delay_and_gain_bounds::MAX_HEAD_RADIUS_MM as f32) * 0.001;
    let radius = if head_radius_m.is_finite() && head_radius_m > 0.0 {
        head_radius_m.min(max_radius_m)
    } else {
        DEFAULT_HEAD_RADIUS_M
    };
    (radius / SPEED_OF_SOUND_M_S) * (theta + theta.sin())
}

/// Computes per-ear `(left_delay_s, right_delay_s)` from a listener-local direction.
///
/// The ipsilateral ear has delay `0.0` and the contralateral ear receives the full
/// Woodworth ITD delay.
#[must_use]
pub fn woodworth_itd_pair(direction_local: [f32; 3], head_radius_m: f32) -> (f32, f32) {
    let angles = HrtfAngles::from_direction(direction_local);
    let dt = woodworth_itd_seconds(angles.lateral_rad, head_radius_m);
    if angles.pan >= 0.0 {
        // Source on right (+X): right ear leads, left ear is contralateral.
        (dt, 0.0)
    } else {
        // Source on left (-X): left ear leads, right ear is contralateral.
        (0.0, dt)
    }
}

/// Computes constant-power stereo gains `(left, right)` for loudspeaker panning.
#[must_use]
pub fn constant_power_gains(pan: f32) -> (f32, f32) {
    let p = if pan.is_finite() {
        pan.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let angle = (p + 1.0) * 0.5 * FRAC_PI_2;
    (angle.cos().max(0.0), angle.sin().max(0.0))
}

/// Computes head-shadow shelf coefficients and broadband attenuation for one ear.
#[must_use]
pub fn head_shadow_filter(
    sample_rate_hz: f32,
    lateral_amount: f32,
    is_contralateral: bool,
) -> (BiquadCoeffs, f32) {
    let amt = if lateral_amount.is_finite() {
        lateral_amount.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if amt < 1.0e-4 {
        return (BiquadCoeffs::identity(), 1.0);
    }
    if is_contralateral {
        // Contralateral high-frequency shadow above ~1 kHz; low frequencies remain near flat.
        let shelf = BiquadCoeffs::high_shelf(sample_rate_hz, 1050.0, SHELF_Q, -11.0 * amt);
        let broad = 10.0_f32.powf((-1.5 * amt) / 20.0);
        (shelf, broad)
    } else {
        // Subtle ipsilateral pinna/head diffraction lift.
        let shelf = BiquadCoeffs::high_shelf(sample_rate_hz, 1350.0, SHELF_Q, 1.5 * amt);
        (shelf, 1.0)
    }
}

/// Characteristic pinna notch center frequency in Hz for a normalized elevation `[-1, 1]`.
///
/// Shifts smoothly from ~5.0 kHz below the listener to ~10.5 kHz overhead.
#[must_use]
pub fn pinna_notch_freq_hz(elevation_rad: f32) -> f32 {
    let elev_norm = if elevation_rad.is_finite() {
        (elevation_rad / FRAC_PI_2).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    5000.0 + (elev_norm * 0.5 + 0.5) * 5500.0
}

/// Pre-allocated binaural HRTF filter bank for one spatialized mono source.
#[derive(Debug, Clone)]
pub struct HrtfProcessor {
    sample_rate_hz: f32,
    head_radius_m: f32,
    mode: ListeningMode,
    delay_line: FractionalDelayLine,
    delay_smooth_alpha: f32,
    gain_smooth_alpha: f32,
    current_delay_l: f32,
    current_delay_r: f32,
    target_delay_l: f32,
    target_delay_r: f32,
    current_gain_l: f32,
    current_gain_r: f32,
    target_gain_l: f32,
    target_gain_r: f32,
    shadow_coeffs_l: BiquadCoeffs,
    shadow_coeffs_r: BiquadCoeffs,
    target_shadow_coeffs_l: BiquadCoeffs,
    target_shadow_coeffs_r: BiquadCoeffs,
    shadow_state_l: BiquadState,
    shadow_state_r: BiquadState,
    pinna_notch_coeffs: BiquadCoeffs,
    pinna_elev_coeffs: BiquadCoeffs,
    front_back_peak_coeffs: BiquadCoeffs,
    front_back_shelf_coeffs: BiquadCoeffs,
    target_pinna_notch_coeffs: BiquadCoeffs,
    target_pinna_elev_coeffs: BiquadCoeffs,
    target_front_back_peak_coeffs: BiquadCoeffs,
    target_front_back_shelf_coeffs: BiquadCoeffs,
    pinna_notch_state: BiquadState,
    pinna_elev_state: BiquadState,
    front_back_peak_state: BiquadState,
    front_back_shelf_state: BiquadState,
}

impl HrtfProcessor {
    /// Creates a new HRTF processor initialized for straight-ahead headphone rendering.
    ///
    /// Non-finite or non-positive sample rates fall back to `48_000.0` Hz; finite
    /// positive rates are clamped to `[MIN_SAMPLE_RATE_HZ, MAX_SAMPLE_RATE_HZ]`.
    #[must_use]
    pub fn new(sample_rate_hz: f32) -> Self {
        let sr = if sample_rate_hz.is_finite() && sample_rate_hz > 0.0 {
            sample_rate_hz.clamp(MIN_SAMPLE_RATE_HZ as f32, MAX_SAMPLE_RATE_HZ as f32)
        } else {
            48_000.0
        };
        let max_itd_samples = (MAX_ITD_BUFFER_S * sr).ceil() as usize + 8;
        let delay_smooth_alpha = 1.0 - (-1.0 / (DELAY_SMOOTH_TIME_S * sr)).exp();
        let gain_smooth_alpha = delay_smooth_alpha;
        let mut proc = Self {
            sample_rate_hz: sr,
            head_radius_m: DEFAULT_HEAD_RADIUS_M,
            mode: ListeningMode::HeadphonesBinaural,
            delay_line: FractionalDelayLine::new(max_itd_samples),
            delay_smooth_alpha: delay_smooth_alpha.clamp(0.001, 1.0),
            gain_smooth_alpha: gain_smooth_alpha.clamp(0.001, 1.0),
            current_delay_l: BASE_DELAY_SAMPLES,
            current_delay_r: BASE_DELAY_SAMPLES,
            target_delay_l: BASE_DELAY_SAMPLES,
            target_delay_r: BASE_DELAY_SAMPLES,
            current_gain_l: 1.0,
            current_gain_r: 1.0,
            target_gain_l: 1.0,
            target_gain_r: 1.0,
            shadow_coeffs_l: BiquadCoeffs::identity(),
            shadow_coeffs_r: BiquadCoeffs::identity(),
            target_shadow_coeffs_l: BiquadCoeffs::identity(),
            target_shadow_coeffs_r: BiquadCoeffs::identity(),
            shadow_state_l: BiquadState::default(),
            shadow_state_r: BiquadState::default(),
            pinna_notch_coeffs: BiquadCoeffs::identity(),
            pinna_elev_coeffs: BiquadCoeffs::identity(),
            front_back_peak_coeffs: BiquadCoeffs::identity(),
            front_back_shelf_coeffs: BiquadCoeffs::identity(),
            target_pinna_notch_coeffs: BiquadCoeffs::identity(),
            target_pinna_elev_coeffs: BiquadCoeffs::identity(),
            target_front_back_peak_coeffs: BiquadCoeffs::identity(),
            target_front_back_shelf_coeffs: BiquadCoeffs::identity(),
            pinna_notch_state: BiquadState::default(),
            pinna_elev_state: BiquadState::default(),
            front_back_peak_state: BiquadState::default(),
            front_back_shelf_state: BiquadState::default(),
        };
        proc.set_direction_immediate([0.0, 0.0, -1.0]);
        proc
    }

    /// Sets the spherical head radius used for Woodworth ITD (meters).
    pub fn set_head_radius_m(&mut self, radius_m: f32) {
        if radius_m.is_finite() && radius_m > 0.01 && radius_m < 0.3 {
            self.head_radius_m = radius_m;
        }
    }

    /// Selects headphone binaural vs loudspeaker constant-power stereo mode.
    pub fn set_mode(&mut self, mode: ListeningMode) {
        self.mode = mode;
    }

    /// Returns the active listening mode.
    #[must_use]
    pub fn mode(&self) -> ListeningMode {
        self.mode
    }

    /// Clears all delay lines and biquad states.
    pub fn reset(&mut self) {
        self.delay_line.reset();
        self.shadow_state_l.reset();
        self.shadow_state_r.reset();
        self.pinna_notch_state.reset();
        self.pinna_elev_state.reset();
        self.front_back_peak_state.reset();
        self.front_back_shelf_state.reset();
    }

    /// Updates target direction with click-free delay and gain smoothing.
    pub fn set_direction(&mut self, direction_local: [f32; 3]) {
        let angles = HrtfAngles::from_direction(direction_local);
        match self.mode {
            ListeningMode::HeadphonesBinaural => {
                let (itd_l_s, itd_r_s) = woodworth_itd_pair(direction_local, self.head_radius_m);
                let max_extra =
                    (self.delay_line.max_delay_samples() - BASE_DELAY_SAMPLES - 2.0).max(0.0);
                self.target_delay_l =
                    BASE_DELAY_SAMPLES + (itd_l_s * self.sample_rate_hz).clamp(0.0, max_extra);
                self.target_delay_r =
                    BASE_DELAY_SAMPLES + (itd_r_s * self.sample_rate_hz).clamp(0.0, max_extra);

                let lateral_amt = angles.lateral_rad.sin().clamp(0.0, 1.0);
                let right_side = angles.pan >= 0.0;
                let (sl, gl) = head_shadow_filter(self.sample_rate_hz, lateral_amt, right_side);
                let (sr, gr) = head_shadow_filter(self.sample_rate_hz, lateral_amt, !right_side);
                self.target_shadow_coeffs_l = sl;
                self.target_shadow_coeffs_r = sr;
                self.target_gain_l = gl;
                self.target_gain_r = gr;

                let notch_hz = pinna_notch_freq_hz(angles.elevation_rad);
                let elev_norm = (angles.elevation_rad / FRAC_PI_2).clamp(-1.0, 1.0);
                self.target_pinna_notch_coeffs =
                    BiquadCoeffs::peaking(self.sample_rate_hz, notch_hz, 3.2, -12.0);
                self.target_pinna_elev_coeffs =
                    BiquadCoeffs::high_shelf(self.sample_rate_hz, 7500.0, SHELF_Q, 4.0 * elev_norm);

                let fb = angles.front_back;
                if fb >= 0.0 {
                    // Front hemisphere: presence boost and gentle upper air.
                    self.target_front_back_peak_coeffs =
                        BiquadCoeffs::peaking(self.sample_rate_hz, 3200.0, 1.4, 3.5 * fb);
                    self.target_front_back_shelf_coeffs =
                        BiquadCoeffs::high_shelf(self.sample_rate_hz, 7200.0, SHELF_Q, 2.0 * fb);
                } else {
                    // Rear hemisphere: pinna shadow scoop and high-frequency rolloff.
                    let back = -fb;
                    self.target_front_back_peak_coeffs =
                        BiquadCoeffs::peaking(self.sample_rate_hz, 3800.0, 1.2, -4.5 * back);
                    self.target_front_back_shelf_coeffs =
                        BiquadCoeffs::high_shelf(self.sample_rate_hz, 5800.0, SHELF_Q, -5.5 * back);
                }
            }
            ListeningMode::SpeakersStereo => {
                // Equal delay on both ears avoids headphone cross-ear comb artifacts on speakers.
                self.target_delay_l = BASE_DELAY_SAMPLES;
                self.target_delay_r = BASE_DELAY_SAMPLES;

                // Scale constant-power gains by sqrt(2) so center pan preserves unity amplitude.
                let (gl, gr) = constant_power_gains(angles.pan);
                let norm = SQRT_2;
                self.target_gain_l = gl * norm;
                self.target_gain_r = gr * norm;

                self.target_shadow_coeffs_l = BiquadCoeffs::identity();
                self.target_shadow_coeffs_r = BiquadCoeffs::identity();
                self.target_pinna_notch_coeffs = BiquadCoeffs::identity();
                self.target_pinna_elev_coeffs = BiquadCoeffs::identity();
                self.target_front_back_peak_coeffs = BiquadCoeffs::identity();
                self.target_front_back_shelf_coeffs = BiquadCoeffs::identity();
            }
        }
    }

    /// Updates target direction and snaps smoothers immediately (useful on voice spawn/reset).
    pub fn set_direction_immediate(&mut self, direction_local: [f32; 3]) {
        self.set_direction(direction_local);
        self.snap_smoothing();
    }

    /// Snaps internal delay, gain, and biquad coefficient smoothers to their targets.
    pub fn snap_smoothing(&mut self) {
        self.current_delay_l = self.target_delay_l;
        self.current_delay_r = self.target_delay_r;
        self.current_gain_l = self.target_gain_l;
        self.current_gain_r = self.target_gain_r;
        self.shadow_coeffs_l = self.target_shadow_coeffs_l;
        self.shadow_coeffs_r = self.target_shadow_coeffs_r;
        self.pinna_notch_coeffs = self.target_pinna_notch_coeffs;
        self.pinna_elev_coeffs = self.target_pinna_elev_coeffs;
        self.front_back_peak_coeffs = self.target_front_back_peak_coeffs;
        self.front_back_shelf_coeffs = self.target_front_back_shelf_coeffs;
    }

    /// Processes a single mono input sample and returns a binaural/stereo `[left, right]` frame.
    #[inline]
    pub fn process_sample(&mut self, mono_in: f32) -> [f32; 2] {
        let x = sanitize_sample(mono_in);

        // Smooth fractional delays, gains, and biquad coefficients to prevent zipper noise.
        self.current_delay_l +=
            (self.target_delay_l - self.current_delay_l) * self.delay_smooth_alpha;
        self.current_delay_r +=
            (self.target_delay_r - self.current_delay_r) * self.delay_smooth_alpha;
        self.current_gain_l += (self.target_gain_l - self.current_gain_l) * self.gain_smooth_alpha;
        self.current_gain_r += (self.target_gain_r - self.current_gain_r) * self.gain_smooth_alpha;
        self.shadow_coeffs_l
            .smooth_toward(&self.target_shadow_coeffs_l, self.gain_smooth_alpha);
        self.shadow_coeffs_r
            .smooth_toward(&self.target_shadow_coeffs_r, self.gain_smooth_alpha);
        self.pinna_notch_coeffs
            .smooth_toward(&self.target_pinna_notch_coeffs, self.gain_smooth_alpha);
        self.pinna_elev_coeffs
            .smooth_toward(&self.target_pinna_elev_coeffs, self.gain_smooth_alpha);
        self.front_back_peak_coeffs
            .smooth_toward(&self.target_front_back_peak_coeffs, self.gain_smooth_alpha);
        self.front_back_shelf_coeffs
            .smooth_toward(&self.target_front_back_shelf_coeffs, self.gain_smooth_alpha);

        let shaped = match self.mode {
            ListeningMode::HeadphonesBinaural => {
                let s = self.pinna_notch_state.process(&self.pinna_notch_coeffs, x);
                let s = self.pinna_elev_state.process(&self.pinna_elev_coeffs, s);
                let s = self
                    .front_back_peak_state
                    .process(&self.front_back_peak_coeffs, s);
                self.front_back_shelf_state
                    .process(&self.front_back_shelf_coeffs, s)
            }
            ListeningMode::SpeakersStereo => x,
        };

        self.delay_line.push(shaped);
        let dl = self.delay_line.read_hermite(self.current_delay_l);
        let dr = self.delay_line.read_hermite(self.current_delay_r);

        let left = match self.mode {
            ListeningMode::HeadphonesBinaural => {
                self.shadow_state_l.process(&self.shadow_coeffs_l, dl) * self.current_gain_l
            }
            ListeningMode::SpeakersStereo => dl * self.current_gain_l,
        };
        let right = match self.mode {
            ListeningMode::HeadphonesBinaural => {
                self.shadow_state_r.process(&self.shadow_coeffs_r, dr) * self.current_gain_r
            }
            ListeningMode::SpeakersStereo => dr * self.current_gain_r,
        };

        [sanitize_sample(left), sanitize_sample(right)]
    }
}
