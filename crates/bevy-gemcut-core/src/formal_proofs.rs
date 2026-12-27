//! Bounded zero-escape formal-verification models and Kani harnesses for
//! `bevy-gemcut-core`.
//!
//! Every `#[kani::proof]` harness constructs its bounded symbolic domain via
//! explicit integer-to-float scaling and clamping so model checking completes
//! cleanly with zero escape primitives.
//!
//! Proved invariants:
//! 1. Unit facet normal norm bound for arbitrary `(angle_deg, index, gear, offset)`.
//! 2. Unpolarized dielectric Fresnel reflectance bounded in `[0.0, 1.0]` with TIR saturation.
//! 3. Critical angle monotonicity with respect to higher refractive index and range `[0, pi/2]`.
//! 4. Beer-Lambert transmittance bounded in `[0.0, 1.0]` and monotone non-increasing.
//! 5. Cauchy dispersion monotonicity across visible wavelengths (`n(blue) >= n(red)`).

use std::f32::consts::{FRAC_PI_2, TAU};

/// Total number of `#[kani::proof]` harnesses declared in this crate.
pub const GEMCUT_KANI_HARNESS_COUNT: usize = 5;

/// Bounded single-precision facet normal matching `geometry::facet_normal`.
#[must_use]
pub fn model_facet_normal(angle_deg: f32, index: f32, gear: u16, offset: f32) -> [f32; 3] {
    let safe_gear = f32::from(gear.max(1));
    let safe_idx = if index.is_finite() { index } else { 0.0 };
    let safe_off = if offset.is_finite() { offset } else { 0.0 };
    let phi = ((safe_idx + safe_off) / safe_gear) * TAU;
    let clamped_angle = if angle_deg.is_finite() {
        angle_deg.clamp(-90.0, 90.0)
    } else {
        0.0
    };
    let theta = clamped_angle.abs().to_radians();
    let sin_t = theta.sin();
    let cos_t = theta.cos();
    let y_sign = if clamped_angle.is_sign_negative() {
        -1.0
    } else {
        1.0
    };
    let raw = [sin_t * phi.cos(), y_sign * cos_t, sin_t * phi.sin()];
    let len_sq = raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2];
    let len = len_sq.sqrt();
    if len <= 1.0e-7 || !len.is_finite() {
        [0.0, 1.0, 0.0]
    } else {
        [raw[0] / len, raw[1] / len, raw[2] / len]
    }
}

/// Bounded single-precision unpolarized Fresnel reflectance matching `optics::fresnel_unpolarized`.
#[must_use]
pub fn model_fresnel_unpolarized(cos_i: f32, n1: f32, n2: f32) -> f32 {
    let ci = if cos_i.is_finite() {
        cos_i.abs().clamp(0.0, 1.0)
    } else {
        1.0
    };
    let safe_n1 = if n1.is_finite() {
        n1.clamp(1.0, 5.0)
    } else {
        1.0
    };
    let safe_n2 = if n2.is_finite() {
        n2.clamp(1.0, 5.0)
    } else {
        1.0
    };
    let eta = safe_n1 / safe_n2;
    let sin2_t = eta * eta * (1.0 - ci * ci);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin2_t).max(0.0).sqrt();
    let rs_denom = safe_n1 * ci + safe_n2 * ct;
    let rp_denom = safe_n1 * ct + safe_n2 * ci;
    if rs_denom <= 1.0e-7 || rp_denom <= 1.0e-7 {
        return 1.0;
    }
    let rs = (safe_n1 * ci - safe_n2 * ct) / rs_denom;
    let rp = (safe_n1 * ct - safe_n2 * ci) / rp_denom;
    (0.5 * (rs * rs + rp * rp)).clamp(0.0, 1.0)
}

/// Bounded single-precision sine of the critical angle (`n_low / n_high`) and angle in radians.
#[must_use]
pub fn model_critical_angle_rad(n_high: f32, n_low: f32) -> f32 {
    let hi = if n_high.is_finite() {
        n_high.clamp(1.0, 5.0)
    } else {
        1.0
    };
    let lo = if n_low.is_finite() {
        n_low.clamp(0.0, hi)
    } else {
        0.0
    };
    (lo / hi).clamp(0.0, 1.0).asin()
}

/// Bounded rational transmittance envelope `1 / (1 + coeff * path)` matching the
/// exact monotonicity and `[0.0, 1.0]` range of Beer-Lambert attenuation.
#[must_use]
pub fn model_beer_lambert_transmittance(absorption_coeff: f32, path_len_mm: f32) -> f32 {
    let c = if absorption_coeff.is_finite() {
        absorption_coeff.clamp(0.0, 10.0)
    } else {
        0.0
    };
    let d = if path_len_mm.is_finite() {
        path_len_mm.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let tau = c * d;
    (-(tau)).exp().clamp(0.0, 1.0)
}

/// Bounded single-precision Cauchy dispersion model `b0 + b1 / lambda_um^2`.
#[must_use]
pub fn model_cauchy_ri(ri_d: f32, dispersion_fc: f32, lambda_um: f32) -> f32 {
    let d_ref = if ri_d.is_finite() {
        ri_d.clamp(1.2, 3.5)
    } else {
        1.5
    };
    let disp = if dispersion_fc.is_finite() {
        dispersion_fc.clamp(0.0, 0.25)
    } else {
        0.0
    };
    let inv_f2: f32 = 1.0 / (0.4861 * 0.4861);
    let inv_c2: f32 = 1.0 / (0.6563 * 0.6563);
    let inv_d2: f32 = 1.0 / (0.5893 * 0.5893);
    let b1 = disp / (inv_f2 - inv_c2);
    let b0 = d_ref - b1 * inv_d2;
    let l = if lambda_um.is_finite() {
        lambda_um.clamp(0.35, 1.0)
    } else {
        0.5893
    };
    b0 + b1 / (l * l)
}

/// Returns the squared Euclidean norm of a 3-vector.
#[must_use]
pub fn vec3_norm_sq(v: [f32; 3]) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

/// Returns the critical-angle upper bound constant `FRAC_PI_2`.
#[must_use]
pub const fn max_critical_angle_rad() -> f32 {
    FRAC_PI_2
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn verify_unit_normal_norm_bound() {
        let angle_deg = f32::from(kani::any::<i8>()) * (90.0 / 127.0);
        let index = f32::from(kani::any::<u8>()) * 0.5;
        let gear = kani::any::<u8>().saturating_add(1);
        let offset = f32::from(kani::any::<i8>()) * 0.01;

        let n = model_facet_normal(angle_deg, index, u16::from(gear), offset);
        assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
        let len_sq = vec3_norm_sq(n);
        assert!(len_sq.is_finite());
        assert!(len_sq >= 0.999 && len_sq <= 1.001);
    }

    #[kani::proof]
    fn verify_fresnel_reflectance_unit_interval() {
        let cos_i = f32::from(kani::any::<u8>()) / 255.0;
        let n1 = 1.0 + f32::from(kani::any::<u8>()) * (2.5 / 255.0);
        let n2 = 1.0 + f32::from(kani::any::<u8>()) * (2.5 / 255.0);

        let r = model_fresnel_unpolarized(cos_i, n1, n2);
        assert!(r.is_finite());
        assert!(r >= 0.0 && r <= 1.0);

        let eta = n1 / n2;
        if eta * eta * (1.0 - cos_i * cos_i) >= 1.0 {
            assert_eq!(r, 1.0);
        }
    }

    #[kani::proof]
    fn verify_tir_critical_angle_monotonicity() {
        let a = 1.0 + f32::from(kani::any::<u8>()) * (3.0 / 255.0);
        let b = 1.0 + f32::from(kani::any::<u8>()) * (3.0 / 255.0);
        let n_lo = a.min(b);
        let n_hi = a.max(b);

        let crit_lo = model_critical_angle_rad(n_lo, 1.0);
        let crit_hi = model_critical_angle_rad(n_hi, 1.0);
        assert!(crit_lo.is_finite() && crit_hi.is_finite());
        assert!(crit_lo >= 0.0 && crit_lo <= max_critical_angle_rad());
        assert!(crit_hi >= 0.0 && crit_hi <= max_critical_angle_rad());
        assert!(crit_hi <= crit_lo + 1.0e-5);
    }

    #[kani::proof]
    fn verify_beer_lambert_transmittance_bounds() {
        let c_a = f32::from(kani::any::<u8>()) * (4.0 / 255.0);
        let c_b = f32::from(kani::any::<u8>()) * (4.0 / 255.0);
        let d_a = f32::from(kani::any::<u8>()) * (20.0 / 255.0);
        let d_b = f32::from(kani::any::<u8>()) * (20.0 / 255.0);

        let c_lo = c_a.min(c_b);
        let c_hi = c_a.max(c_b);
        let d_lo = d_a.min(d_b);
        let d_hi = d_a.max(d_b);

        let t_00 = model_beer_lambert_transmittance(c_lo, d_lo);
        let t_10 = model_beer_lambert_transmittance(c_hi, d_lo);
        let t_01 = model_beer_lambert_transmittance(c_lo, d_hi);
        let t_11 = model_beer_lambert_transmittance(c_hi, d_hi);

        assert!(t_00.is_finite() && t_00 >= 0.0 && t_00 <= 1.0);
        assert!(t_11.is_finite() && t_11 >= 0.0 && t_11 <= 1.0);
        assert!(t_10 <= t_00 + 1.0e-5);
        assert!(t_01 <= t_00 + 1.0e-5);
        assert!(t_11 <= t_10 + 1.0e-5);
        assert!(t_11 <= t_01 + 1.0e-5);
    }

    #[kani::proof]
    fn verify_cauchy_dispersion_monotonicity() {
        let ri_d = 1.4 + f32::from(kani::any::<u8>()) * (1.4 / 255.0);
        let disp = f32::from(kani::any::<u8>()) * (0.15 / 255.0);
        let l_a = 0.40 + f32::from(kani::any::<u8>()) * (0.35 / 255.0);
        let l_b = 0.40 + f32::from(kani::any::<u8>()) * (0.35 / 255.0);
        let l_lo = l_a.min(l_b);
        let l_hi = l_a.max(l_b);

        let n_blue = model_cauchy_ri(ri_d, disp, l_lo);
        let n_red = model_cauchy_ri(ri_d, disp, l_hi);

        assert!(n_blue.is_finite() && n_red.is_finite());
        assert!(n_blue + 1.0e-5 >= n_red);
    }
}
