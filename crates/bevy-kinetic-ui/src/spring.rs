//! Analytical harmonic spring solver and easing curves for frame-rate-independent
//! kinetic menu choreography.
//!
//! Uses closed-form solutions for underdamped (`0 <= zeta < 1`), critically damped
//! (`zeta == 1`), and overdamped (`zeta > 1`) regimes so large frame deltas never
//! diverge or oscillate unstably.

use std::f32::consts::PI;

use bevy::math::Vec3;
use serde::{Deserialize, Serialize};

use crate::theme::MotionMode;

const CRITICAL_EPSILON: f32 = 1.0e-4;
const SETTLE_THRESHOLD_DEFAULT: f32 = 1.0e-3;
const TWO_PERCENT_LN_INV: f32 = 4.0;

/// Compute the theoretical step-response overshoot ratio `M_p` for an underdamped
/// harmonic oscillator with damping ratio `zeta` (`0.0 <= zeta < 1.0`).
#[must_use]
pub fn overshoot_ratio(zeta: f32) -> f32 {
    if !zeta.is_finite() || zeta >= 1.0 {
        return 0.0;
    }
    let z = zeta.clamp(0.0, 0.999_9);
    (-PI * z / (1.0 - z * z).sqrt()).exp()
}

/// Invert the theoretical step-response overshoot ratio `M_p` (`0.0 <= M_p < 1.0`)
/// to obtain the exact damping ratio `zeta`.
#[must_use]
pub fn damping_ratio_from_overshoot(overshoot: f32) -> f32 {
    if !overshoot.is_finite() || overshoot <= 0.0 {
        return 1.0;
    }
    let mp = overshoot.clamp(1.0e-6, 0.999);
    let ln_mp = mp.ln();
    -ln_mp / (PI * PI + ln_mp * ln_mp).sqrt()
}

/// Estimate the 2% envelope settling time in milliseconds for `(omega_n, zeta)`.
#[must_use]
pub fn settle_time_ms(omega_n: f32, zeta: f32) -> f32 {
    if !omega_n.is_finite() || !zeta.is_finite() {
        return 0.0;
    }
    let w = omega_n.max(1.0e-4);
    let z = zeta.max(1.0e-4);
    let secs = if z <= 1.0 {
        TWO_PERCENT_LN_INV / (z * w)
    } else {
        let slow_pole = w * (z - (z * z - 1.0).sqrt());
        TWO_PERCENT_LN_INV / slow_pole.max(1.0e-4)
    };
    let ms = secs * 1000.0;
    if ms.is_finite() { ms } else { 0.0 }
}

/// Physical parameters of a unit-mass linear harmonic oscillator.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringParams {
    /// Spring stiffness `k = omega_n^2`.
    pub stiffness: f32,
    /// Viscous damping coefficient `c = 2 * zeta * omega_n`.
    pub damping: f32,
    /// Undamped angular natural frequency `omega_n` (rad/s).
    pub omega_n: f32,
    /// Dimensionless damping ratio `zeta`.
    pub damping_ratio: f32,
}

impl Default for SpringParams {
    fn default() -> Self {
        Self::critically_damped(180.0)
    }
}

impl SpringParams {
    /// Construct from stiffness `k` and damping `c` (unit mass `m = 1`).
    #[must_use]
    pub fn from_stiffness_damping(stiffness: f32, damping: f32) -> Self {
        let k = if stiffness.is_finite() {
            stiffness.max(1.0e-3)
        } else {
            1.0e-3
        };
        let c = if damping.is_finite() {
            damping.max(0.0)
        } else {
            0.0
        };
        let omega_n = k.sqrt();
        let damping_ratio = c / (2.0 * omega_n);
        Self {
            stiffness: k,
            damping: c,
            omega_n,
            damping_ratio,
        }
    }

    /// Construct a critically damped spring (`zeta = 1.0`) settling in roughly `settle_ms`.
    #[must_use]
    pub fn critically_damped(settle_ms: f32) -> Self {
        Self::from_overshoot_and_settle_ms(0.0, settle_ms)
    }

    /// Construct a spring tuned for an exact step-response `overshoot` ratio and
    /// 2% envelope settling time `settle_ms`.
    #[must_use]
    pub fn from_overshoot_and_settle_ms(overshoot: f32, settle_ms: f32) -> Self {
        let zeta = damping_ratio_from_overshoot(overshoot);
        let safe_ms = if settle_ms.is_finite() {
            settle_ms
        } else {
            180.0
        };
        let settle_s = (safe_ms / 1000.0).max(0.01);
        let omega_n = TWO_PERCENT_LN_INV / (zeta.max(0.05) * settle_s);
        let stiffness = omega_n * omega_n;
        let damping = 2.0 * zeta * omega_n;
        Self {
            stiffness,
            damping,
            omega_n,
            damping_ratio: zeta,
        }
    }

    /// Return the theoretical step-response overshoot ratio for these parameters.
    #[must_use]
    pub fn overshoot_ratio(self) -> f32 {
        overshoot_ratio(self.damping_ratio)
    }

    /// Return the estimated 2% settling time in milliseconds.
    #[must_use]
    pub fn settle_time_ms(self) -> f32 {
        settle_time_ms(self.omega_n, self.damping_ratio)
    }

    /// Advance a 1D relative displacement `disp = value - target` and `vel` analytically by `dt_secs`.
    #[must_use]
    pub fn step_relative(self, disp: f32, vel: f32, dt_secs: f32) -> (f32, f32) {
        if !disp.is_finite()
            || !vel.is_finite()
            || !self.omega_n.is_finite()
            || !self.damping_ratio.is_finite()
        {
            return (0.0, 0.0);
        }
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return (disp, vel);
        }
        let w = self.omega_n;
        let z = self.damping_ratio;
        let dt = dt_secs;

        let (next_disp, next_vel) = if z < 1.0 - CRITICAL_EPSILON {
            let wd = (w * (1.0 - z * z).sqrt()).max(1.0e-6);
            let decay = (-z * w * dt).exp();
            let a = disp;
            let b = (vel + z * w * disp) / wd;
            let cos_t = (wd * dt).cos();
            let sin_t = (wd * dt).sin();
            (
                decay * (a * cos_t + b * sin_t),
                decay * ((b * wd - z * w * a) * cos_t - (a * wd + z * w * b) * sin_t),
            )
        } else if z <= 1.0 + CRITICAL_EPSILON {
            let decay = (-w * dt).exp();
            let a = disp;
            let b = vel + w * disp;
            (decay * (a + b * dt), decay * (b - w * (a + b * dt)))
        } else {
            let s = w * (z * z - 1.0).sqrt();
            let r1 = -z * w + s;
            let r2 = -z * w - s;
            let denom = (r1 - r2).max(1.0e-6);
            let c1 = (vel - r2 * disp) / denom;
            let c2 = disp - c1;
            let e1 = (r1 * dt).exp();
            let e2 = (r2 * dt).exp();
            (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        };
        if next_disp.is_finite() && next_vel.is_finite() {
            (next_disp, next_vel)
        } else {
            (0.0, 0.0)
        }
    }
}

/// Scalar spring state with target tracking and `ReducedMotion` instant-snap support.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringScalar {
    /// Current animated value.
    pub value: f32,
    /// Target resting value.
    pub target: f32,
    /// Instantaneous velocity (units/sec).
    pub velocity: f32,
    /// Harmonic oscillator parameters.
    pub params: SpringParams,
}

impl SpringScalar {
    /// Create a spring initialized at rest at `initial`.
    #[must_use]
    pub const fn new(initial: f32, params: SpringParams) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            params,
        }
    }

    /// Snap immediately to finite `value` (defaulting non-finite to `0.0`) with zero velocity.
    pub fn snap_to(&mut self, value: f32) {
        let safe = if value.is_finite() { value } else { 0.0 };
        self.value = safe;
        self.target = safe;
        self.velocity = 0.0;
    }

    /// Set a new target (defaulting non-finite to `0.0`); under `MotionMode::ReducedMotion`, snaps instantly.
    pub fn set_target(&mut self, target: f32, motion_mode: MotionMode) {
        let safe = if target.is_finite() { target } else { 0.0 };
        self.target = safe;
        if motion_mode.is_reduced() {
            self.snap_to(safe);
        }
    }

    /// Advance the spring state by `dt_secs`. Under `ReducedMotion`, snaps instantly.
    pub fn step(&mut self, dt_secs: f32, motion_mode: MotionMode) -> f32 {
        if !self.target.is_finite() {
            self.target = 0.0;
        }
        if motion_mode.is_reduced() {
            self.snap_to(self.target);
            return self.value;
        }
        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap_to(self.target);
            return self.value;
        }
        let disp = self.value - self.target;
        let (next_disp, next_vel) = self.params.step_relative(disp, self.velocity, dt_secs);
        let next_val = self.target + next_disp;
        if next_val.is_finite() && next_vel.is_finite() {
            self.value = next_val;
            self.velocity = next_vel;
        } else {
            self.snap_to(self.target);
        }
        self.value
    }

    /// Returns `true` when position and velocity are finite and within `threshold` of rest.
    #[must_use]
    pub fn is_settled(&self, threshold: f32) -> bool {
        if !self.value.is_finite() || !self.target.is_finite() || !self.velocity.is_finite() {
            return false;
        }
        let eps = if threshold.is_finite() {
            threshold.max(1.0e-6)
        } else {
            SETTLE_THRESHOLD_DEFAULT
        };
        (self.value - self.target).abs() <= eps && self.velocity.abs() <= eps
    }

    /// Returns `true` using the default settling threshold (`1e-3`).
    #[must_use]
    pub fn is_settled_default(&self) -> bool {
        self.is_settled(SETTLE_THRESHOLD_DEFAULT)
    }
}

/// 3D vector harmonic spring composed of three synchronized scalar axes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpringVec3 {
    /// Current animated 3D value.
    pub value: Vec3,
    /// Target resting 3D value.
    pub target: Vec3,
    /// Instantaneous 3D velocity.
    pub velocity: Vec3,
    /// Harmonic oscillator parameters shared across axes.
    pub params: SpringParams,
}

impl SpringVec3 {
    /// Create a 3D spring initialized at rest at `initial`.
    #[must_use]
    pub const fn new(initial: Vec3, params: SpringParams) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: Vec3::ZERO,
            params,
        }
    }

    /// Snap immediately to finite `value` (non-finite components become `0.0`) with zero velocity.
    pub fn snap_to(&mut self, value: Vec3) {
        let safe = Vec3::new(
            if value.x.is_finite() { value.x } else { 0.0 },
            if value.y.is_finite() { value.y } else { 0.0 },
            if value.z.is_finite() { value.z } else { 0.0 },
        );
        self.value = safe;
        self.target = safe;
        self.velocity = Vec3::ZERO;
    }

    /// Set a new target (non-finite components become `0.0`); under `MotionMode::ReducedMotion`, snaps instantly.
    pub fn set_target(&mut self, target: Vec3, motion_mode: MotionMode) {
        let safe = Vec3::new(
            if target.x.is_finite() { target.x } else { 0.0 },
            if target.y.is_finite() { target.y } else { 0.0 },
            if target.z.is_finite() { target.z } else { 0.0 },
        );
        self.target = safe;
        if motion_mode.is_reduced() {
            self.snap_to(safe);
        }
    }

    /// Advance all three axes analytically by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32, motion_mode: MotionMode) -> Vec3 {
        if !self.target.is_finite() {
            self.target = Vec3::new(
                if self.target.x.is_finite() {
                    self.target.x
                } else {
                    0.0
                },
                if self.target.y.is_finite() {
                    self.target.y
                } else {
                    0.0
                },
                if self.target.z.is_finite() {
                    self.target.z
                } else {
                    0.0
                },
            );
        }
        if motion_mode.is_reduced() || !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap_to(self.target);
            return self.value;
        }
        let (dx, vx) =
            self.params
                .step_relative(self.value.x - self.target.x, self.velocity.x, dt_secs);
        let (dy, vy) =
            self.params
                .step_relative(self.value.y - self.target.y, self.velocity.y, dt_secs);
        let (dz, vz) =
            self.params
                .step_relative(self.value.z - self.target.z, self.velocity.z, dt_secs);
        let next_val = Vec3::new(self.target.x + dx, self.target.y + dy, self.target.z + dz);
        let next_vel = Vec3::new(vx, vy, vz);
        if next_val.is_finite() && next_vel.is_finite() {
            self.value = next_val;
            self.velocity = next_vel;
        } else {
            self.snap_to(self.target);
        }
        self.value
    }

    /// Returns `true` when distance and speed are finite and within `threshold` of rest.
    #[must_use]
    pub fn is_settled(&self, threshold: f32) -> bool {
        if !self.value.is_finite() || !self.target.is_finite() || !self.velocity.is_finite() {
            return false;
        }
        let eps = if threshold.is_finite() {
            threshold.max(1.0e-6)
        } else {
            SETTLE_THRESHOLD_DEFAULT
        };
        self.value.distance(self.target) <= eps && self.velocity.length() <= eps
    }
}

/// Exponential ease-out curve normalized cleanly so `f(0) = 0` and `f(1) = 1`.
#[must_use]
pub fn exp_ease_out(t: f32, sharpness: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let x = t.clamp(0.0, 1.0);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let k = if sharpness.is_finite() {
        sharpness.max(0.1)
    } else {
        1.0
    };
    let denom = 1.0 - (-k).exp();
    (1.0 - (-k * x).exp()) / denom
}

/// Standard CSS-style cubic Bezier easing evaluation with endpoints `(0, 0)` and `(1, 1)`.
///
/// Uses bounded Newton-Raphson iterations with bisection fallback for monotonicity safety.
#[must_use]
pub fn cubic_bezier_eval(t: f32, p1x: f32, p1y: f32, p2x: f32, p2y: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    let x_target = t.clamp(0.0, 1.0);
    if x_target <= 0.0 {
        return 0.0;
    }
    if x_target >= 1.0 {
        return 1.0;
    }
    let cx1 = if p1x.is_finite() {
        p1x.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cx2 = if p2x.is_finite() {
        p2x.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let cy1 = if p1y.is_finite() { p1y } else { 0.0 };
    let cy2 = if p2y.is_finite() { p2y } else { 1.0 };

    let bez = |u: f32, p1: f32, p2: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
    };
    let dbez = |u: f32, p1: f32, p2: f32| -> f32 {
        let inv = 1.0 - u;
        3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
    };

    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    let mut u = x_target;

    for _ in 0..8 {
        let x = bez(u, cx1, cx2);
        let err = x - x_target;
        if err.abs() < 1.0e-5 {
            break;
        }
        if err < 0.0 {
            lo = u;
        } else {
            hi = u;
        }
        let dx = dbez(u, cx1, cx2);
        if dx.abs() > 1.0e-5 {
            let candidate = u - err / dx;
            if candidate > lo && candidate < hi {
                u = candidate;
            } else {
                u = 0.5 * (lo + hi);
            }
        } else {
            u = 0.5 * (lo + hi);
        }
    }

    bez(u, cy1, cy2)
}

/// Shortest signed angular delta in degrees wrapped into `(-180.0, 180.0]`.
#[must_use]
pub fn shortest_angle_delta_deg(from_deg: f32, to_deg: f32) -> f32 {
    if !from_deg.is_finite() || !to_deg.is_finite() {
        return 0.0;
    }
    let mut delta = (to_deg - from_deg) % 360.0;
    if delta > 180.0 {
        delta -= 360.0;
    } else if delta <= -180.0 {
        delta += 360.0;
    }
    delta
}
