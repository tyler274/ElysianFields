//! Bounded formal-verification reference models and zero-escape Kani harnesses
//! for `bevy-wesl-hosiery`.
//!
//! Every `#[kani::proof]` harness constructs its bounded symbolic domain via
//! explicit clamping and integer-to-float scaling rather than assumption
//! predicates, ensuring zero proof escapes and fast bounded model checking.
//!
//! Proved invariants:
//! 1. Beer-Lambert optical path monotonicity with denier/thickness and unit-interval
//!    transmittance bounds (including rational upper bound `1 / (1 + tau)`).
//! 2. Beer-Lambert opacity complement closure and monotonicity in `[0.0, 1.0]`.
//! 3. Compression bunching factor, wrinkle slope, and excess opacity boost finite
//!    and bounded in `[0.0, 1.0]`.
//! 4. Wetness darkening monotonically reduces diffuse albedo within `[0.0, 1.0]`
//!    while preserving specular sheen and transmittance ordering.
//! 5. Abyssal parallax UV offset finiteness/boundedness (even at `vz == 0`) and
//!    `REDUCED_MOTION` drift clamping.

use crate::abyssal_material::ABYSSAL_REDUCED_MOTION_SCALE;

/// Number of `#[kani::proof]` harnesses declared in this module.
pub const WESL_HOSIERY_KANI_HARNESS_COUNT: usize = 5;

/// Output of the transcendental-free compression bunching model matching
/// `hosiery_material::evaluate_compression_bunching`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressionBunchingModel {
    /// Clamped normalized compression factor `(1 - area_stretch).clamp(0.0, 0.65)`.
    pub compression_factor: f32,
    /// Transverse micro-wrinkle slope (`comp * ripple * 0.28`).
    pub wrinkle_slope: f32,
    /// Optical-path opacity boost (`1.0 + comp * 0.65`).
    pub opacity_boost: f32,
    /// Excess opacity boost fraction (`comp * 0.65`, inside `[0.0, 1.0]`).
    pub excess_opacity_boost: f32,
}

/// Computes the exact Beer-Lambert optical path matching
/// `hosiery_material::evaluate_transmittance`.
#[must_use]
pub fn beer_lambert_optical_path(
    rest_thickness_mm: f32,
    denier: f32,
    area_stretch: f32,
    cos_theta_v: f32,
) -> f32 {
    let clamped_denier = if denier.is_finite() {
        denier.clamp(5.0, 80.0)
    } else {
        5.0
    };
    let safe_thickness = if rest_thickness_mm.is_finite() {
        rest_thickness_mm.max(0.0)
    } else {
        0.0
    };
    let safe_stretch = if area_stretch.is_finite() {
        area_stretch.max(0.05)
    } else {
        1.0
    };
    let safe_cos = if cos_theta_v.is_finite() {
        cos_theta_v.abs().clamp(0.05, 1.0)
    } else {
        1.0
    };
    let denier_factor = clamped_denier / 20.0;
    let path = (safe_thickness * denier_factor) / (safe_stretch * safe_cos);
    if path.is_finite() { path } else { 0.0 }
}

/// Computes the non-negative Beer-Lambert optical depth `tau = sigma * path`.
#[must_use]
pub fn beer_lambert_optical_depth(
    extinction_sigma: f32,
    rest_thickness_mm: f32,
    denier: f32,
    area_stretch: f32,
    cos_theta_v: f32,
) -> f32 {
    let safe_sigma = if extinction_sigma.is_finite() {
        extinction_sigma.max(0.0)
    } else {
        0.0
    };
    let depth = safe_sigma
        * beer_lambert_optical_path(rest_thickness_mm, denier, area_stretch, cos_theta_v);
    if depth.is_finite() { depth } else { 0.0 }
}

/// Rational monotone upper bound `1 / (1 + tau)` for `exp(-tau)` on `tau >= 0`.
#[must_use]
pub fn beer_lambert_rational_bound(optical_depth: f32) -> f32 {
    let tau = if optical_depth.is_finite() {
        optical_depth.max(0.0)
    } else {
        0.0
    };
    (1.0 / (1.0 + tau)).clamp(0.0, 1.0)
}

/// Clamps a raw transmittance sample into the closed unit interval `[0.0, 1.0]`.
#[must_use]
pub fn clamp_unit_transmittance(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Complementary opacity `1.0 - transmittance` clamped into `[0.0, 1.0]`.
#[must_use]
pub fn clamp_unit_opacity(transmittance: f32) -> f32 {
    (1.0 - clamp_unit_transmittance(transmittance)).clamp(0.0, 1.0)
}

/// Evaluates compression bunching using a bounded ripple factor in `[-1.0, 1.0]`
/// matching `hosiery_material::evaluate_compression_bunching`.
#[must_use]
pub fn compression_bunching_from_ripple(
    area_stretch: f32,
    ripple_unit: f32,
) -> CompressionBunchingModel {
    let stretch = if area_stretch.is_finite() {
        area_stretch
    } else {
        1.0
    };
    let ripple = if ripple_unit.is_finite() {
        ripple_unit.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let comp = (1.0 - stretch).clamp(0.0, 0.65);
    let excess = comp * 0.65;
    CompressionBunchingModel {
        compression_factor: comp,
        wrinkle_slope: comp * ripple * 0.28,
        opacity_boost: 1.0 + excess,
        excess_opacity_boost: excess,
    }
}

/// Computes the effective abyssal animation time matching
/// `abyssal_material::evaluate_abyssal_layer_sample`.
#[must_use]
pub fn abyssal_effective_time(time_secs: f32, drift_speed: f32, reduced_motion: bool) -> f32 {
    let safe_time = if time_secs.is_finite() {
        time_secs
    } else {
        0.0
    };
    let safe_speed = if drift_speed.is_finite() {
        drift_speed.max(0.0)
    } else {
        0.0
    };
    let scale = if reduced_motion {
        ABYSSAL_REDUCED_MOTION_SCALE
    } else {
        1.0
    };
    safe_time * safe_speed * scale
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;
    use crate::abyssal_material::evaluate_parallax_uv_offset;
    use crate::hosiery_material::evaluate_wetness_albedo;

    #[kani::proof]
    fn verify_beer_lambert_optical_depth_and_bound_monotonic() {
        let sigma = f32::from(kani::any::<u16>()) * 0.0005;
        let t_raw_a = f32::from(kani::any::<u8>()) * 0.02;
        let t_raw_b = f32::from(kani::any::<u8>()) * 0.02;
        let t_lo = t_raw_a.min(t_raw_b);
        let t_hi = t_raw_a.max(t_raw_b);

        let d_raw_a = 5.0 + f32::from(kani::any::<u8>()) * (75.0 / 255.0);
        let d_raw_b = 5.0 + f32::from(kani::any::<u8>()) * (75.0 / 255.0);
        let d_lo = d_raw_a.min(d_raw_b);
        let d_hi = d_raw_a.max(d_raw_b);

        let area_stretch = 0.05 + f32::from(kani::any::<u8>()) * (3.95 / 255.0);
        let cos_v = 0.05 + f32::from(kani::any::<u8>()) * (0.95 / 255.0);

        let tau_lo = beer_lambert_optical_depth(sigma, t_lo, d_lo, area_stretch, cos_v);
        let tau_hi = beer_lambert_optical_depth(sigma, t_hi, d_hi, area_stretch, cos_v);
        assert!(tau_lo.is_finite() && tau_lo >= 0.0);
        assert!(tau_hi.is_finite() && tau_hi >= 0.0);
        assert!(tau_hi >= tau_lo);

        // Since exp(-tau) is decreasing on [0, inf), higher denier/thickness lowers transmittance.
        let b_lo = beer_lambert_rational_bound(tau_lo);
        let b_hi = beer_lambert_rational_bound(tau_hi);
        assert!(b_lo >= 0.0 && b_lo <= 1.0);
        assert!(b_hi >= 0.0 && b_hi <= 1.0);
        assert!(b_hi <= b_lo);

        // Zero sigma or zero thickness yields unit transmittance upper bound.
        let b_zero = beer_lambert_rational_bound(beer_lambert_optical_depth(
            0.0,
            t_hi,
            d_hi,
            area_stretch,
            cos_v,
        ));
        assert_eq!(b_zero, 1.0);
    }

    #[kani::proof]
    fn verify_beer_lambert_opacity_complement_unit_interval() {
        let raw_a = f32::from(kani::any::<u16>()) * 0.0001;
        let raw_b = f32::from(kani::any::<u16>()) * 0.0001;
        let t_lo = clamp_unit_transmittance(raw_a.min(raw_b));
        let t_hi = clamp_unit_transmittance(raw_a.max(raw_b));

        assert!(t_lo >= 0.0 && t_lo <= 1.0);
        assert!(t_hi >= 0.0 && t_hi <= 1.0);

        let o_lo = clamp_unit_opacity(t_lo);
        let o_hi = clamp_unit_opacity(t_hi);
        assert!(o_lo >= 0.0 && o_lo <= 1.0);
        assert!(o_hi >= 0.0 && o_hi <= 1.0);
        // Complement closure and inverse monotonicity.
        assert!((t_lo + o_lo - 1.0).abs() <= 1.0e-6);
        assert!((t_hi + o_hi - 1.0).abs() <= 1.0e-6);
        assert!(o_lo >= o_hi);
    }

    #[kani::proof]
    fn verify_compression_bunching_finite_and_bounded() {
        let stretch_a = f32::from(kani::any::<u16>()) * 0.0001;
        let stretch_b = f32::from(kani::any::<u16>()) * 0.0001;
        let s_lo = stretch_a.min(stretch_b);
        let s_hi = stretch_a.max(stretch_b);
        let ripple = f32::from(kani::any::<i8>()) / 127.0;

        let m_lo = compression_bunching_from_ripple(s_lo, ripple);
        let m_hi = compression_bunching_from_ripple(s_hi, ripple);

        assert!(m_lo.compression_factor.is_finite());
        assert!(m_lo.wrinkle_slope.is_finite());
        assert!(m_lo.opacity_boost.is_finite());
        assert!(m_lo.excess_opacity_boost.is_finite());

        assert!(m_lo.compression_factor >= 0.0 && m_lo.compression_factor <= 0.65);
        assert!(m_lo.compression_factor <= 1.0);
        assert!(m_lo.wrinkle_slope.abs() <= 0.182001);
        assert!(m_lo.wrinkle_slope.abs() <= 1.0);
        assert!(m_lo.opacity_boost >= 1.0 && m_lo.opacity_boost <= 1.422501);
        assert!(m_lo.excess_opacity_boost >= 0.0 && m_lo.excess_opacity_boost <= 0.422501);
        assert!(m_lo.excess_opacity_boost <= 1.0);

        // Monotonicity: more stretch never increases compression bunching.
        assert!(m_hi.compression_factor <= m_lo.compression_factor);
        assert!(m_hi.opacity_boost <= m_lo.opacity_boost);

        if s_hi >= 1.0 {
            assert_eq!(m_hi.compression_factor, 0.0);
            assert_eq!(m_hi.wrinkle_slope, 0.0);
            assert_eq!(m_hi.opacity_boost, 1.0);
        }
    }

    #[kani::proof]
    fn verify_wetness_darkening_monotonic_unit_interval() {
        let base = [
            f32::from(kani::any::<u8>()) / 255.0,
            f32::from(kani::any::<u8>()) / 255.0,
            f32::from(kani::any::<u8>()) / 255.0,
        ];
        let w_a = f32::from(kani::any::<u8>()) / 255.0;
        let w_b = f32::from(kani::any::<u8>()) / 255.0;
        let w_lo = w_a.min(w_b);
        let w_hi = w_a.max(w_b);

        let dry = evaluate_wetness_albedo(base, w_hi, false);
        assert_eq!(dry.diffuse_albedo, base);
        assert_eq!(dry.sheen_multiplier, 1.0);
        assert_eq!(dry.transmittance_multiplier, 1.0);

        let wet_lo = evaluate_wetness_albedo(base, w_lo, true);
        let wet_hi = evaluate_wetness_albedo(base, w_hi, true);

        for c in 0..3 {
            assert!(wet_lo.diffuse_albedo[c].is_finite());
            assert!(wet_hi.diffuse_albedo[c].is_finite());
            assert!(wet_lo.diffuse_albedo[c] >= 0.0 && wet_lo.diffuse_albedo[c] <= 1.0);
            assert!(wet_hi.diffuse_albedo[c] >= 0.0 && wet_hi.diffuse_albedo[c] <= 1.0);
            assert!(wet_hi.diffuse_albedo[c] <= wet_lo.diffuse_albedo[c]);
            assert!(wet_lo.diffuse_albedo[c] <= base[c]);
            assert!(wet_hi.diffuse_albedo[c] + 1.0e-6 >= base[c] * 0.36);
        }

        assert!(wet_lo.sheen_multiplier.is_finite());
        assert!(wet_hi.sheen_multiplier.is_finite());
        assert!(wet_hi.sheen_multiplier >= wet_lo.sheen_multiplier);
        assert!(wet_lo.sheen_multiplier >= 1.0 && wet_hi.sheen_multiplier <= 1.180001);

        assert!(wet_lo.transmittance_multiplier.is_finite());
        assert!(wet_hi.transmittance_multiplier.is_finite());
        assert!(wet_hi.transmittance_multiplier <= wet_lo.transmittance_multiplier);
        assert!(wet_hi.transmittance_multiplier >= 0.719999);
        assert!(wet_lo.transmittance_multiplier <= 1.0);
    }

    #[kani::proof]
    fn verify_abyssal_parallax_uv_offset_and_reduced_motion_clamp() {
        let vx = f32::from(kani::any::<i8>()) * 0.02;
        let vy = f32::from(kani::any::<i8>()) * 0.02;
        let vz = f32::from(kani::any::<i8>()) * 0.02;
        let layer_depth = f32::from(kani::any::<u8>()) / 255.0;
        let parallax_depth = f32::from(kani::any::<u8>()) * (2.0 / 255.0);

        let offset = evaluate_parallax_uv_offset([vx, vy, vz], layer_depth, parallax_depth);
        assert!(offset[0].is_finite() && offset[1].is_finite());

        let max_ox = (vx.abs() / 0.12) * layer_depth * parallax_depth + 1.0e-5;
        let max_oy = (vy.abs() / 0.12) * layer_depth * parallax_depth + 1.0e-5;
        assert!(offset[0].abs() <= max_ox);
        assert!(offset[1].abs() <= max_oy);

        if layer_depth == 0.0 || parallax_depth == 0.0 {
            assert_eq!(offset, [0.0, 0.0]);
        }

        let time_secs = f32::from(kani::any::<u16>()) * 0.1;
        let drift_speed = f32::from(kani::any::<u8>()) * (10.0 / 255.0);
        let t_full = abyssal_effective_time(time_secs, drift_speed, false);
        let t_reduced = abyssal_effective_time(time_secs, drift_speed, true);
        assert!(t_full.is_finite() && t_reduced.is_finite());
        assert!(t_reduced.abs() <= t_full.abs());
        assert!(t_reduced.abs() <= t_full.abs() * ABYSSAL_REDUCED_MOTION_SCALE + 1.0e-5);
    }
}
