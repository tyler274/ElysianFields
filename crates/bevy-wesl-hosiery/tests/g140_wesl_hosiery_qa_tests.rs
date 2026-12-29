#![forbid(unsafe_code)]

//! Integration QA covering sheer/opaque/fishnet/lace hosiery presets,
//! garter-strap skindentation parameters, `naga 30.0.2` WGSL/SPIR-V/MSL
//! compilation parity across all 12 permutations, uniform ABI layouts,
//! and bounded Beer-Lambert transmission and wetness response.

use bevy_wesl_hosiery::{
    ABYSSAL_UNIFORM_BYTES, AbyssalFeatureFlags, AbyssalVoidParams, AbyssalVoidUniforms,
    HOSIERY_UNIFORM_BYTES, HosieryFeatureFlags, HosieryOpticalProfile, HosieryPatternKind,
    HosieryUniforms, MaterialParamError, SkindentationParams, compile_abyssal_wesl,
    compile_hosiery_wesl, evaluate_opacity, evaluate_skindentation_profile, evaluate_transmittance,
    evaluate_wetness_albedo, validate_all_crate_shaders,
};

#[test]
fn hosiery_presets_transmission_wetness_and_skindentation_stay_bounded() {
    let presets = [
        HosieryOpticalProfile::sheer_5d(),
        HosieryOpticalProfile::sheer_15d(),
        HosieryOpticalProfile::semi_opaque_40d(),
        HosieryOpticalProfile::matte_80d(),
        HosieryOpticalProfile::diamond_fishnet(),
        HosieryOpticalProfile::hex_fishnet(),
        HosieryOpticalProfile::sheer_tulle_sleeve(),
        HosieryOpticalProfile::scalloped_lace(),
    ];

    for profile in presets {
        assert!(profile.validate().is_ok());
        let t = evaluate_transmittance(
            profile.extinction_sigma,
            profile.rest_thickness_mm,
            profile.denier,
            1.0,
            1.0,
        );
        let o = evaluate_opacity(
            profile.extinction_sigma,
            profile.rest_thickness_mm,
            profile.denier,
            1.0,
            1.0,
        );
        assert!((0.0..=1.0).contains(&t));
        assert!((0.0..=1.0).contains(&o));
        assert!((t + o - 1.0).abs() <= 1.0e-6);

        let wet = evaluate_wetness_albedo(profile.fabric_color, 0.75, true);
        for c in 0..3 {
            assert!((0.0..=1.0).contains(&wet.diffuse_albedo[c]));
            assert!(wet.diffuse_albedo[c] <= profile.fabric_color[c] + 1.0e-6);
        }
        assert!(wet.sheen_multiplier >= 1.0);
        assert!((0.0..=1.0).contains(&wet.transmittance_multiplier));
    }

    // Pattern discriminants match shader enum encoding.
    assert_eq!(HosieryPatternKind::SolidSheer.as_f32(), 0.0);
    assert_eq!(HosieryPatternKind::DiamondFishnet.as_f32(), 1.0);
    assert_eq!(HosieryPatternKind::HexFishnet.as_f32(), 2.0);
    assert_eq!(HosieryPatternKind::ScallopedLace.as_f32(), 3.0);

    // Higher denier lowers Beer-Lambert transmittance monotonically.
    let t_5d = evaluate_transmittance(2.2, 0.45, 5.0, 1.0, 1.0);
    let t_40d = evaluate_transmittance(2.2, 0.45, 40.0, 1.0, 1.0);
    let t_80d = evaluate_transmittance(2.2, 0.45, 80.0, 1.0, 1.0);
    assert!(t_5d > t_40d && t_40d > t_80d);

    // Garter/skindentation validation fails closed on out-of-range and non-finite inputs.
    let valid_strap = SkindentationParams::default();
    assert!(valid_strap.validate().is_ok());
    let mut bad_width = valid_strap;
    bad_width.strap_half_width = 0.0;
    assert!(matches!(
        bad_width.validate(),
        Err(MaterialParamError::OutOfRange {
            field: "strap_half_width",
            ..
        })
    ));
    let mut nan_pressure = valid_strap;
    nan_pressure.contact_pressure = f32::NAN;
    assert!(matches!(
        nan_pressure.validate(),
        Err(MaterialParamError::NonFinite {
            field: "contact_pressure"
        })
    ));

    // Strap depression under center, bulge crest beside edge, neutral outside support.
    let center =
        evaluate_skindentation_profile(0.5, &valid_strap, [0.88, 0.69, 0.60], [0.95, 0.36, 0.30]);
    let bulge =
        evaluate_skindentation_profile(0.628, &valid_strap, [0.88, 0.69, 0.60], [0.95, 0.36, 0.30]);
    let far =
        evaluate_skindentation_profile(0.95, &valid_strap, [0.88, 0.69, 0.60], [0.95, 0.36, 0.30]);
    assert!(center.displacement < 0.0);
    assert!(bulge.displacement > 0.0);
    assert_eq!(far.displacement, 0.0);
    assert!((0.15..=1.0).contains(&center.contact_ao));
}

#[test]
fn uniform_abi_layouts_and_abyssal_param_validation_hold() {
    assert_eq!(
        std::mem::size_of::<HosieryUniforms>(),
        HOSIERY_UNIFORM_BYTES
    );
    assert_eq!(HOSIERY_UNIFORM_BYTES % 16, 0);
    assert_eq!(AbyssalVoidUniforms::byte_size(), ABYSSAL_UNIFORM_BYTES);
    assert_eq!(ABYSSAL_UNIFORM_BYTES % 16, 0);

    let default_abyssal = AbyssalVoidParams::default();
    assert!(default_abyssal.validate().is_ok());
    let mut bad_layers = default_abyssal;
    bad_layers.layer_count = 0;
    assert!(matches!(
        bad_layers.validate(),
        Err(MaterialParamError::OutOfRange {
            field: "layer_count",
            ..
        })
    ));
}

#[test]
fn all_twelve_wesl_permutations_compile_deterministically_with_naga_parity() {
    let suite = validate_all_crate_shaders().expect("validate all 12 WESL permutations");
    assert!(suite.all_valid);
    assert_eq!(suite.hosiery_permutations, 8);
    assert_eq!(suite.abyssal_permutations, 4);
    assert_eq!(suite.total_permutations, 12);
    assert_eq!(suite.reports.len(), 12);
    assert!(suite.reports.iter().all(|r| r.validation_ok
        && r.wgsl_out_bytes > 0
        && r.spirv_words > 0
        && r.msl_out_bytes > 0));

    let h_flags = HosieryFeatureFlags {
        solari_live: true,
        skindentation_displace: true,
        wet_cloth: true,
    };
    let h1 = compile_hosiery_wesl(h_flags).expect("compile hosiery pass 1");
    let h2 = compile_hosiery_wesl(h_flags).expect("compile hosiery pass 2");
    assert_eq!(h1.wgsl_source, h2.wgsl_source);
    assert!(h1.wgsl_source.is_ascii());

    let a_flags = AbyssalFeatureFlags {
        solari_live: false,
        reduced_motion: true,
    };
    let a1 = compile_abyssal_wesl(a_flags).expect("compile abyssal pass 1");
    let a2 = compile_abyssal_wesl(a_flags).expect("compile abyssal pass 2");
    assert_eq!(a1.wgsl_source, a2.wgsl_source);
    assert!(a1.wgsl_source.is_ascii());
}
