//! G144 QA regression suite for `bevy-wesl-hosiery`:
//! exhaustive non-finite input safety across all CPU reference evaluators
//! (including dry-mode wetness and skindentation RGB sanitization), parameter
//! validation boundaries, uniform packing parity, and headless plugin registration.

#![forbid(unsafe_code)]

use bevy::prelude::App;
use bevy_wesl_hosiery::{
    ABYSSAL_REDUCED_MOTION_SCALE, AbyssalVoidMaterialExtension, AbyssalVoidParams,
    AbyssalVoidUniforms, BevyWeslHosieryPlugin, HosieryMaterialExtension, HosieryOpticalProfile,
    HosieryUniforms, MaterialParamError, SkindentationParams, WeslHosieryRegistry,
    evaluate_abyssal_layer_sample, evaluate_compression_bunching, evaluate_dual_lobe_sheen,
    evaluate_opacity, evaluate_parallax_uv_offset, evaluate_rift_border_glow,
    evaluate_skindentation_profile, evaluate_transmittance, evaluate_wetness_albedo,
};

#[test]
fn hosiery_evaluators_sanitize_non_finite_inputs_across_all_paths() {
    let bad_vals = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];

    for bad in bad_vals {
        let dry = evaluate_wetness_albedo([bad, 0.5, f32::NEG_INFINITY], bad, false);
        assert_eq!(dry.diffuse_albedo, [0.0, 0.5, 0.0]);
        assert_eq!(dry.sheen_multiplier, 1.0);
        assert_eq!(dry.transmittance_multiplier, 1.0);

        let wet = evaluate_wetness_albedo([bad, 0.5, f32::INFINITY], bad, true);
        assert!(wet.diffuse_albedo.iter().all(|c| c.is_finite()));
        assert_eq!(wet.diffuse_albedo[0], 0.0);
        assert_eq!(wet.diffuse_albedo[2], 0.0);
        assert!(wet.sheen_multiplier.is_finite() && wet.sheen_multiplier >= 1.0);
        assert!(
            wet.transmittance_multiplier.is_finite()
                && (0.0..=1.0).contains(&wet.transmittance_multiplier)
        );

        let strap = SkindentationParams {
            strap_center_v: bad,
            strap_half_width: bad,
            contact_pressure: bad,
            bulge_ratio: bad,
            displace_scale_m: bad,
        };
        let sk = evaluate_skindentation_profile(bad, &strap, [bad, 0.6, 0.5], [0.9, bad, 0.2]);
        assert!(sk.displacement.is_finite());
        assert!(sk.contact_ao.is_finite() && (0.15..=1.0).contains(&sk.contact_ao));
        assert!(sk.sss_warmth.is_finite());
        assert!(sk.thickness_scale.is_finite() && (0.5..=1.5).contains(&sk.thickness_scale));
        assert!(sk.sss_tint.iter().all(|c| c.is_finite()));

        let bunch = evaluate_compression_bunching(bad, bad);
        assert!(bunch.wrinkle_slope.is_finite());
        assert!(bunch.opacity_boost.is_finite() && bunch.opacity_boost >= 1.0);

        let t = evaluate_transmittance(bad, bad, bad, bad, bad);
        let o = evaluate_opacity(bad, bad, bad, bad, bad);
        assert!(t.is_finite() && (0.0..=1.0).contains(&t));
        assert!(o.is_finite() && (0.0..=1.0).contains(&o));

        let sheen = evaluate_dual_lobe_sheen(bad, bad, bad, bad, bad, bad);
        assert!(sheen.is_finite() && sheen >= 0.0);
    }

    // Extreme finite optical depth must clamp cleanly without NaN.
    let deep = evaluate_transmittance(1.0e30, 1.0e10, 80.0, 0.05, 0.05);
    assert_eq!(deep, 0.0);
    assert_eq!(evaluate_transmittance(0.0, 1.0e10, 80.0, 0.05, 0.05), 1.0);
}

#[test]
fn abyssal_evaluators_and_validators_stay_finite_and_reduced_motion_bounded() {
    let default_params = AbyssalVoidParams::default();

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let off = evaluate_parallax_uv_offset([bad, 1.0, bad], bad, bad);
        assert!(off[0].is_finite() && off[1].is_finite());

        let params = AbyssalVoidParams {
            parallax_depth: bad,
            star_density: bad,
            dissolve_threshold: bad,
            rift_border_width: bad,
            rift_fresnel_power: bad,
            drift_speed: bad,
            ..default_params
        };
        let sample =
            evaluate_abyssal_layer_sample([bad, 0.25], [0.2, bad, 0.0], 2, bad, &params, true);
        assert!(sample.uv_offset.iter().all(|v| v.is_finite()));
        assert!(sample.effective_time.is_finite());
        assert!(sample.nebula_density.is_finite());
        assert!(sample.star_intensity.is_finite());

        let glow = evaluate_rift_border_glow(bad, bad, &params, true);
        assert!(glow.is_finite() && glow >= 0.0);
    }

    let full = evaluate_abyssal_layer_sample(
        [0.2, 0.3],
        [0.1, -0.2, 0.8],
        1,
        10.0,
        &default_params,
        false,
    );
    let reduced =
        evaluate_abyssal_layer_sample([0.2, 0.3], [0.1, -0.2, 0.8], 1, 10.0, &default_params, true);
    assert!(
        (reduced.effective_time - full.effective_time * ABYSSAL_REDUCED_MOTION_SCALE).abs()
            <= 1.0e-5
    );

    let bad_profile = HosieryOpticalProfile {
        denier: f32::NAN,
        ..HosieryOpticalProfile::default()
    };
    assert!(matches!(
        bad_profile.validate(),
        Err(MaterialParamError::NonFinite { field: "denier" })
    ));

    let bad_abyssal = AbyssalVoidParams {
        cyan_star_hdr: [0.0, f32::INFINITY, 1.0],
        ..default_params
    };
    assert!(matches!(
        bad_abyssal.validate(),
        Err(MaterialParamError::NonFinite {
            field: "cyan_star_hdr"
        })
    ));
}

#[test]
fn material_extensions_uniform_packing_and_headless_plugin_register() {
    let profile = HosieryOpticalProfile::semi_opaque_40d();
    let strap = SkindentationParams::default();
    let h_ext = HosieryMaterialExtension::try_new(&profile, &strap).expect("valid hosiery ext");
    assert_eq!(h_ext.uniforms.camera_pos_denier[3], profile.denier);
    assert_eq!(
        h_ext.uniforms.stretch_and_mode[2],
        profile.pattern_kind.as_f32()
    );
    assert_eq!(HosieryUniforms::byte_size(), 224);

    let a_params = AbyssalVoidParams::default();
    let a_ext = AbyssalVoidMaterialExtension::try_new(&a_params).expect("valid abyssal ext");
    assert_eq!(
        a_ext.uniforms.deep_indigo_layers[3],
        a_params.layer_count as f32
    );
    assert_eq!(AbyssalVoidUniforms::byte_size(), 144);

    let mut app = App::new();
    app.add_plugins(BevyWeslHosieryPlugin::default());
    let registry = app
        .world()
        .get_resource::<WeslHosieryRegistry>()
        .expect("registry resource inserted");
    assert!(registry.suite_report.all_valid);
    assert_eq!(registry.suite_report.total_permutations, 12);
    assert_eq!(registry.shader_count, 2);
    assert_eq!(registry.preset_count, 2);
}
