//! Exhaustive deterministic property tests for `bevy-wesl-hosiery`.
//!
//! Validates every invariant modeled in `formal_proofs` across hundreds of
//! deterministic grid inputs directly against the live production evaluators.

use bevy_wesl_hosiery::formal_proofs::{
    WESL_HOSIERY_KANI_HARNESS_COUNT, abyssal_effective_time, beer_lambert_optical_depth,
    beer_lambert_rational_bound, clamp_unit_opacity, clamp_unit_transmittance,
    compression_bunching_from_ripple,
};
use bevy_wesl_hosiery::{
    ABYSSAL_REDUCED_MOTION_SCALE, AbyssalVoidParams, evaluate_abyssal_layer_sample,
    evaluate_compression_bunching, evaluate_opacity, evaluate_parallax_uv_offset,
    evaluate_transmittance, evaluate_wetness_albedo,
};

#[test]
fn beer_lambert_transmittance_and_opacity_grid_monotonic() {
    assert_eq!(WESL_HOSIERY_KANI_HARNESS_COUNT, 5);

    let sigmas = [0.0_f32, 0.5, 2.2, 8.0, 25.0];
    let thicknesses = [0.0_f32, 0.2, 0.45, 1.2, 3.0];
    let deniers = [5.0_f32, 10.0, 15.0, 20.0, 40.0, 60.0, 80.0];
    let stretches = [0.45_f32, 1.0, 2.0, 4.0];
    let cosines = [0.05_f32, 0.25, 0.5, 1.0];

    let mut tested = 0usize;
    for &sigma in &sigmas {
        for &stretch in &stretches {
            for &cos_v in &cosines {
                for &thick in &thicknesses {
                    let mut prev_t = 1.0_f32;
                    let mut prev_o = 0.0_f32;
                    for &denier in &deniers {
                        let t = evaluate_transmittance(sigma, thick, denier, stretch, cos_v);
                        let o = evaluate_opacity(sigma, thick, denier, stretch, cos_v);
                        let tau = beer_lambert_optical_depth(sigma, thick, denier, stretch, cos_v);
                        let rb = beer_lambert_rational_bound(tau);

                        assert!(t.is_finite() && (0.0..=1.0).contains(&t));
                        assert!(o.is_finite() && (0.0..=1.0).contains(&o));
                        assert!((t + o - 1.0).abs() <= 1.0e-6);
                        assert!(t <= prev_t + 1.0e-6, "non-monotone in denier");
                        assert!(o + 1.0e-6 >= prev_o, "opacity dropped in denier");
                        assert!(t <= rb + 1.0e-6, "exp(-tau) exceeded 1/(1+tau): {t} > {rb}");
                        assert_eq!(clamp_unit_transmittance(t), t);
                        assert!((clamp_unit_opacity(t) - o).abs() <= 1.0e-6);
                        prev_t = t;
                        prev_o = o;
                        tested += 1;
                    }
                }
            }
        }
    }

    // Verify monotonicity across thickness for each denier.
    for &denier in &deniers {
        let mut prev_t = 1.0_f32;
        for &thick in &thicknesses {
            let t = evaluate_transmittance(2.2, thick, denier, 1.0, 1.0);
            assert!(t <= prev_t + 1.0e-6, "non-monotone in thickness");
            prev_t = t;
        }
    }
    assert!(tested >= 2000);
}

#[test]
fn compression_bunching_grid_finite_and_bounded() {
    let stretches = [
        -0.5_f32, 0.0, 0.25, 0.35, 0.5, 0.75, 0.9, 1.0, 1.25, 2.0, 4.0,
    ];
    let mut tested = 0usize;
    for &s in &stretches {
        for iv in 0..=40 {
            let uv_v = (iv as f32) * 0.25;
            let live = evaluate_compression_bunching(s, uv_v);
            let ripple = (uv_v * 3.8).sin();
            let model = compression_bunching_from_ripple(s, ripple);

            assert!(live.wrinkle_slope.is_finite());
            assert!(live.opacity_boost.is_finite());
            assert!((live.wrinkle_slope - model.wrinkle_slope).abs() <= 1.0e-6);
            assert!((live.opacity_boost - model.opacity_boost).abs() <= 1.0e-6);
            assert!((0.0..=0.65).contains(&model.compression_factor));
            assert!(model.compression_factor <= 1.0);
            assert!(live.wrinkle_slope.abs() <= 0.182 + 1.0e-6);
            assert!(live.wrinkle_slope.abs() <= 1.0);
            assert!((1.0..=1.4225 + 1.0e-6).contains(&live.opacity_boost));
            assert!(model.excess_opacity_boost <= 1.0);
            if s >= 1.0 {
                assert_eq!(live.wrinkle_slope, 0.0);
                assert_eq!(live.opacity_boost, 1.0);
            }
            tested += 1;
        }
    }
    assert!(tested >= 400);
}

#[test]
fn wetness_darkening_grid_monotonic_and_unit_bounded() {
    let bases = [
        [0.0_f32, 0.0, 0.0],
        [0.06, 0.055, 0.065],
        [0.45, 0.22, 0.78],
        [0.88, 0.69, 0.60],
        [1.0, 1.0, 1.0],
    ];
    let mut tested = 0usize;
    for &base in &bases {
        let mut prev_diffuse = base;
        let mut prev_sheen = 1.0_f32;
        let mut prev_trans = 1.0_f32;
        for iw in 0..=50 {
            let w = (iw as f32) / 50.0;
            let wet = evaluate_wetness_albedo(base, w, true);
            let dry = evaluate_wetness_albedo(base, w, false);
            assert_eq!(dry.diffuse_albedo, base);

            for c in 0..3 {
                assert!(wet.diffuse_albedo[c].is_finite());
                assert!((0.0..=1.0).contains(&wet.diffuse_albedo[c]));
                assert!(wet.diffuse_albedo[c] <= prev_diffuse[c] + 1.0e-6);
                assert!(wet.diffuse_albedo[c] <= base[c] + 1.0e-6);
                assert!(wet.diffuse_albedo[c] + 1.0e-6 >= base[c] * 0.36);
            }
            assert!(wet.sheen_multiplier + 1.0e-6 >= prev_sheen);
            assert!(wet.sheen_multiplier <= 1.18 + 1.0e-6);
            assert!(wet.transmittance_multiplier <= prev_trans + 1.0e-6);
            assert!(wet.transmittance_multiplier + 1.0e-6 >= 0.72);

            prev_diffuse = wet.diffuse_albedo;
            prev_sheen = wet.sheen_multiplier;
            prev_trans = wet.transmittance_multiplier;
            tested += 1;
        }
    }
    assert_eq!(tested, 255);
}

#[test]
fn abyssal_parallax_uv_offset_and_reduced_motion_grid() {
    let view_comps = [-2.0_f32, -0.5, 0.0, 0.5, 2.0];
    let vz_vals = [-1.0_f32, -0.05, 0.0, 0.05, 0.12, 1.0];
    let layer_depths = [0.0_f32, 0.25, 0.5, 1.0];
    let parallax_depths = [0.0_f32, 0.14, 0.8, 2.0];

    let mut tested = 0usize;
    for &vx in &view_comps {
        for &vy in &view_comps {
            for &vz in &vz_vals {
                for &ld in &layer_depths {
                    for &pd in &parallax_depths {
                        let off = evaluate_parallax_uv_offset([vx, vy, vz], ld, pd);
                        assert!(off[0].is_finite() && off[1].is_finite());
                        let bound_x = (vx.abs() / 0.12) * ld * pd + 1.0e-5;
                        let bound_y = (vy.abs() / 0.12) * ld * pd + 1.0e-5;
                        assert!(off[0].abs() <= bound_x);
                        assert!(off[1].abs() <= bound_y);
                        if ld == 0.0 || pd == 0.0 {
                            assert_eq!(off, [0.0, 0.0]);
                        }
                        tested += 1;
                    }
                }
            }
        }
    }
    assert_eq!(tested, 2400);

    // Cross-check reduced motion clamping against live layer sampler.
    let params = AbyssalVoidParams::default();
    for it in 0..20 {
        let t = (it as f32) * 3.5;
        let full =
            evaluate_abyssal_layer_sample([0.3, 0.7], [0.4, -0.2, 0.8], 2, t, &params, false);
        let reduced =
            evaluate_abyssal_layer_sample([0.3, 0.7], [0.4, -0.2, 0.8], 2, t, &params, true);
        let model_full = abyssal_effective_time(t, params.drift_speed, false);
        let model_red = abyssal_effective_time(t, params.drift_speed, true);

        assert!(full.uv_offset[0].is_finite() && full.uv_offset[1].is_finite());
        assert_eq!(full.uv_offset, reduced.uv_offset);
        assert!((full.effective_time - model_full).abs() <= 1.0e-6);
        assert!((reduced.effective_time - model_red).abs() <= 1.0e-6);
        assert!(reduced.effective_time.abs() <= full.effective_time.abs() + 1.0e-6);
        assert!(
            reduced.effective_time.abs()
                <= full.effective_time.abs() * ABYSSAL_REDUCED_MOTION_SCALE + 1.0e-5
        );
    }
}
