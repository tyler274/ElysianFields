use std::f32::consts::FRAC_PI_2;

use bevy_gemcut_core::formal_proofs::{
    GEMCUT_KANI_HARNESS_COUNT, max_critical_angle_rad, model_beer_lambert_transmittance,
    model_bilinear_relief_depth, model_cauchy_ri, model_clamp_relief_depth,
    model_critical_angle_rad, model_facet_normal, model_fresnel_unpolarized, model_intaglio_normal,
    model_intaglio_parallax, vec3_norm_sq,
};
use bevy_gemcut_core::geometry::GemVec3Ext;
use bevy_gemcut_core::{
    beer_lambert_transmittance, critical_angle_rad, facet_normal, fresnel_unpolarized,
    mineral_profiles,
};

#[test]
fn kani_harness_count_matches_contract() {
    assert_eq!(GEMCUT_KANI_HARNESS_COUNT, 8);
    assert!((max_critical_angle_rad() - FRAC_PI_2).abs() < 1.0e-6);
}

#[test]
fn property_unit_normal_norm_bound() {
    for angle_step in -90..=90 {
        if angle_step % 3 != 0 {
            continue;
        }
        let angle = angle_step as f32;
        for &gear in &[1u16, 16, 64, 96, 120] {
            for idx_step in 0..8 {
                let idx = (idx_step as f32 / 8.0) * f32::from(gear);
                for &offset in &[-0.5f32, 0.0, 0.25] {
                    let n = model_facet_normal(angle, idx, gear, offset);
                    assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
                    let len_sq = vec3_norm_sq(n);
                    assert!((0.999..=1.001).contains(&len_sq), "len_sq={len_sq}");

                    let n64 = facet_normal(
                        f64::from(angle),
                        f64::from(idx),
                        u32::from(gear),
                        f64::from(offset),
                    );
                    assert!((n64.len_sq() - 1.0).abs() < 1.0e-12);
                }
            }
        }
    }
}

#[test]
fn property_fresnel_reflectance_unit_interval() {
    let n_values = [1.0f32, 1.33, 1.544, 1.762, 2.15, 2.417, 2.65, 3.2];
    for c_step in 0..=40 {
        let cos_i = c_step as f32 / 40.0;
        for &n1 in &n_values {
            for &n2 in &n_values {
                let r = model_fresnel_unpolarized(cos_i, n1, n2);
                assert!(r.is_finite() && (0.0..=1.0).contains(&r), "r={r}");
                let eta = n1 / n2;
                if eta * eta * (1.0 - cos_i * cos_i) >= 1.0 {
                    assert_eq!(r, 1.0);
                }

                let r64 = fresnel_unpolarized(f64::from(cos_i), f64::from(n1), f64::from(n2));
                assert!(r64.is_finite() && (0.0..=1.0).contains(&r64));
            }
        }
    }
}

#[test]
fn property_tir_critical_angle_monotonicity() {
    let mut prev = FRAC_PI_2;
    for step in 0..=100 {
        let n = 1.0 + step as f32 * 0.03;
        let crit = model_critical_angle_rad(n, 1.0);
        assert!(crit.is_finite() && (0.0..=FRAC_PI_2).contains(&crit));
        assert!(crit <= prev + 1.0e-5);
        prev = crit;

        let crit64 = critical_angle_rad(f64::from(n), 1.0);
        assert!((crit64 - f64::from(crit)).abs() < 1.0e-5);
    }
}

#[test]
fn property_beer_lambert_transmittance_bounds_and_monotonicity() {
    for c_step in 0..=20 {
        let c = c_step as f32 * 0.25;
        let mut prev_t = 1.0f32;
        for d_step in 0..=20 {
            let d = d_step as f32 * 0.5;
            let t = model_beer_lambert_transmittance(c, d);
            assert!(t.is_finite() && (0.0..=1.0).contains(&t));
            assert!(t <= prev_t + 1.0e-5);
            prev_t = t;

            let t64 = beer_lambert_transmittance(f64::from(c), f64::from(d));
            assert!(t64.is_finite() && (0.0..=1.0).contains(&t64));
        }
    }
}

#[test]
fn property_cauchy_dispersion_monotonicity() {
    for profile in mineral_profiles() {
        let ri_d = profile.refractive_index as f32;
        let disp = profile.dispersion as f32;
        let mut prev_n = f32::INFINITY;
        for l_step in 0..=30 {
            let lambda = 0.40 + l_step as f32 * 0.01;
            let n = model_cauchy_ri(ri_d, disp, lambda);
            assert!(n.is_finite());
            assert!(n <= prev_n + 1.0e-5);
            prev_n = n;

            let n64 = profile.ri_at_wavelength(f64::from(lambda));
            assert!((n64 - f64::from(n)).abs() < 1.0e-4);
        }
    }
}

#[test]
fn property_intaglio_relief_depth_bounds() {
    assert_eq!(model_clamp_relief_depth(f32::NAN), 0.0);
    assert_eq!(model_clamp_relief_depth(f32::INFINITY), 0.0);
    assert_eq!(model_clamp_relief_depth(-2.5), 0.0);
    assert_eq!(model_clamp_relief_depth(3.5), 1.0);
    for a in [-0.2_f32, 0.0, 0.5, 1.0, 1.4] {
        for b in [0.0_f32, 0.3, 0.9, 1.2] {
            for t in [0.0_f32, 0.25, 0.5, 0.75, 1.0, f32::NAN] {
                let d = model_bilinear_relief_depth(a, b, b, a, t, 1.0 - t);
                assert!(d.is_finite() && (0.0..=1.0).contains(&d));
            }
        }
    }
}

#[test]
fn property_intaglio_normal_and_parallax_bounds() {
    for gx in [-4.0_f32, -1.0, 0.0, 1.0, 4.0, f32::NAN] {
        for gy in [-4.0_f32, 0.0, 2.0, f32::INFINITY] {
            let n = model_intaglio_normal(gx, gy, 1.5);
            assert!(n[0].is_finite() && n[1].is_finite() && n[2].is_finite());
            assert!(n[2] > 0.0);
            let len_sq = vec3_norm_sq(n);
            assert!((0.999..=1.001).contains(&len_sq));
        }
    }

    let p_quartz = model_intaglio_parallax(0.45, -0.25, 1.544, 0.5);
    let p_diamond = model_intaglio_parallax(0.45, -0.25, 2.417, 0.5);
    assert!(p_quartz[0].abs() <= 0.5 && p_quartz[1].abs() <= 0.5);
    assert!(p_diamond[0].abs() <= 0.5 && p_diamond[1].abs() <= 0.5);
    assert!(p_diamond[0].abs() < p_quartz[0].abs());
    assert!(p_diamond[1].abs() < p_quartz[1].abs());
}
