#![forbid(unsafe_code)]
//! End-to-end invariant tests for `bevy-wesl-hosiery`:
//! sheer/fishnet transmission bounds across extreme inputs, `f32::MAX` skin RGB
//! overflow/NaN regression guard, compression bunching, wetness response,
//! abyssal parallax bounds, and uniform validation.

use bevy_wesl_hosiery::{
    AbyssalVoidParams, HOSIERY_UNIFORM_BYTES, HosieryOpticalProfile, HosieryUniforms,
    SkindentationParams, evaluate_abyssal_layer_sample, evaluate_compression_bunching,
    evaluate_dual_lobe_sheen, evaluate_opacity, evaluate_parallax_uv_offset,
    evaluate_rift_border_glow, evaluate_skindentation_profile, evaluate_transmittance,
    evaluate_wetness_albedo,
};

#[test]
fn sheer_and_fishnet_transmission_bounds_hold_for_extreme_inputs() {
    assert_eq!(HosieryUniforms::byte_size(), HOSIERY_UNIFORM_BYTES);

    let presets = [
        HosieryOpticalProfile::sheer_5d(),
        HosieryOpticalProfile::sheer_15d(),
        HosieryOpticalProfile::semi_opaque_40d(),
        HosieryOpticalProfile::matte_80d(),
        HosieryOpticalProfile::diamond_fishnet(),
        HosieryOpticalProfile::hex_fishnet(),
        HosieryOpticalProfile::scalloped_lace(),
    ];

    for p in presets {
        p.validate().expect("built-in preset validates");
        for (sigma, thick, denier, stretch, cos_v) in [
            (p.extinction_sigma, p.rest_thickness_mm, p.denier, 1.0, 0.8),
            (1.0e25, 1.0e25, 1.0e25, 1.0e-30, 0.0),
            (-5.0, -2.0, -10.0, -1.0, -0.5),
            (f32::MAX, f32::MAX, f32::NAN, f32::INFINITY, f32::NAN),
            (0.0, 0.0, 5.0, 1.0, 1.0),
        ] {
            let t = evaluate_transmittance(sigma, thick, denier, stretch, cos_v);
            let o = evaluate_opacity(sigma, thick, denier, stretch, cos_v);
            assert!(t.is_finite() && (0.0..=1.0).contains(&t));
            assert!(o.is_finite() && (0.0..=1.0).contains(&o));
            assert!((t + o - 1.0).abs() <= 1.0e-5);
        }
    }

    // Ultra-sheer 5D must be strictly more transmissive than opaque 80D at rest.
    let t_5d = evaluate_transmittance(2.2, 0.45, 5.0, 1.0, 0.85);
    let t_80d = evaluate_transmittance(2.2, 0.45, 80.0, 1.0, 0.85);
    assert!(t_5d > t_80d);
}

#[test]
fn skindentation_and_wetness_prevent_f32_max_overflow_to_nan() {
    let skindent = SkindentationParams::default();
    skindent.validate().expect("default skindent valid");

    // Regression guard: f32::MAX skin albedo must not overflow * 1.12 into Inf/NaN.
    for uv_v in [0.5_f32, 0.62, 1.0e25, f32::NAN] {
        let sample = evaluate_skindentation_profile(
            uv_v,
            &skindent,
            [f32::MAX, f32::MAX, f32::MAX],
            [f32::MAX, 0.3, 0.2],
        );
        assert!(sample.displacement.is_finite());
        assert!(sample.contact_ao.is_finite() && (0.15..=1.0).contains(&sample.contact_ao));
        assert!(sample.sss_warmth.is_finite());
        assert!(sample.thickness_scale.is_finite());
        assert!(sample.sss_tint.iter().all(|c| c.is_finite() && *c >= 0.0));
    }

    let wet = evaluate_wetness_albedo([f32::MAX, -1.0, f32::NAN], 1.5, true);
    assert!(
        wet.diffuse_albedo
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0)
    );
    assert!(wet.sheen_multiplier.is_finite() && wet.sheen_multiplier >= 1.0);
    assert!(
        wet.transmittance_multiplier.is_finite()
            && (0.0..=1.0).contains(&wet.transmittance_multiplier)
    );

    let bunch = evaluate_compression_bunching(-10.0, 1.0e25);
    assert!(bunch.wrinkle_slope.is_finite());
    assert!(bunch.opacity_boost.is_finite() && bunch.opacity_boost >= 1.0);

    let sheen = evaluate_dual_lobe_sheen(0.0, 1.0e25, -2.0, -1.0, 1.0e25, 2.0);
    assert!(sheen.is_finite() && sheen >= 0.0);
}

#[test]
fn abyssal_parallax_and_rift_glow_stay_finite_on_extreme_inputs() {
    let mut params = AbyssalVoidParams::default();
    params.validate().expect("default abyssal valid");
    params.star_density = f32::MAX;
    params.drift_speed = f32::MAX;
    params.parallax_depth = f32::MAX;

    let offset = evaluate_parallax_uv_offset([1.0e25, -1.0e25, 0.0], 1.0, f32::MAX);
    assert!(offset.iter().all(|v| v.is_finite()));

    let layer = evaluate_abyssal_layer_sample(
        [f32::MAX, -f32::MAX],
        [1.0e25, 0.0, 0.0],
        99,
        f32::MAX,
        &params,
        true,
    );
    assert!(layer.uv_offset.iter().all(|v| v.is_finite()));
    assert!(layer.effective_time.is_finite());
    assert!(layer.nebula_density.is_finite());
    assert!(layer.star_intensity.is_finite());

    let glow = evaluate_rift_border_glow(f32::NAN, 0.0, &params, true);
    assert!(glow.is_finite() && glow >= 0.0);
}
