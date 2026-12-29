//! Offline integration tests for `bevy-wesl-hosiery`:
//! - All 12 `@if(...)` WESL shader permutations validated through `naga 30.0.2` (WGSL/SPIR-V/MSL)
//! - Exact uniform ABI layout verification (224 B hosiery, 144 B abyssal)
//! - Skindentation trough, adjacent flesh bulge, volume conservation, contact AO, and SSS shift
//! - Beer-Lambert denier monotonicity (`5D < 15D < 40D < 80D`)
//! - Wet-cloth diffuse darkening with preserved specular sheen
//! - Abyssal parallax view-angle UV shift and `REDUCED_MOTION` drift clamping
//! - Headless Bevy `App` plugin registration
//! - Pure-ASCII and zero-proprietary-IP clean-room hygiene

use bevy::app::App;
use bevy::asset::Assets;
use bevy::shader::Shader;
use bevy_wesl_hosiery::{
    ABYSSAL_REDUCED_MOTION_SCALE, ABYSSAL_UNIFORM_BYTES, AbyssalFeatureFlags,
    AbyssalVoidMaterialExtension, AbyssalVoidParams, AbyssalVoidUniforms, BevyWeslHosieryPlugin,
    HOSIERY_UNIFORM_BYTES, HosieryFeatureFlags, HosieryMaterialExtension, HosieryOpticalProfile,
    HosieryPatternKind, HosieryUniforms, MaterialDescriptorRegistered, SkindentationParams,
    WESL_ABYSSAL_VOID_PARALLAX, WESL_HOSIERY_SKINDENTATION, WeslHosieryRegistry,
    compile_abyssal_wesl, compile_hosiery_wesl, evaluate_abyssal_layer_sample,
    evaluate_compression_bunching, evaluate_dual_lobe_sheen, evaluate_opacity,
    evaluate_parallax_uv_offset, evaluate_rift_border_glow, evaluate_skindentation_profile,
    evaluate_transmittance, evaluate_wetness_albedo, validate_all_crate_shaders,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

const FORBIDDEN_IP_TERMS: &[&str] = &[
    "kafka",
    "firefly",
    "skirk",
    "escoffier",
    concat!("nihi", "lux"),
    "stelle",
    "caelus",
    "honkai",
    "genshin",
    "zenless",
    "hoyoverse",
    "mihoyo",
    "bronya",
    "seele",
    "acheron",
    "furina",
    "raiden",
];

#[test]
fn all_twelve_wesl_permutations_validate_across_wgsl_spirv_and_msl() {
    let suite = validate_all_crate_shaders().expect("all 12 permutations must pass naga 30.0.2");
    assert_eq!(suite.hosiery_permutations, 8);
    assert_eq!(suite.abyssal_permutations, 4);
    assert_eq!(suite.total_permutations, 12);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 12);

    for report in &suite.reports {
        assert!(report.validation_ok, "{}", report.shader_name);
        assert!(report.wgsl_out_bytes > 0, "{}", report.shader_name);
        assert!(report.spirv_words > 0, "{}", report.shader_name);
        assert!(report.msl_out_bytes > 0, "{}", report.shader_name);
        assert!(
            report.entry_points.iter().any(|e| e == "vs_main"),
            "missing vs_main in {}",
            report.shader_name
        );
        assert!(
            report.entry_points.iter().any(|e| e == "fs_main"),
            "missing fs_main in {}",
            report.shader_name
        );
    }

    for flags in HosieryFeatureFlags::all_permutations() {
        let compiled = compile_hosiery_wesl(flags).expect("compile hosiery permutation");
        assert_eq!(
            compiled.resolved_modules,
            vec![
                "package::common_math".to_owned(),
                "package::hosiery_skindentation".to_owned(),
            ]
        );
        let spv = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Spirv,
        )
        .expect("spirv compile");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V, got {other:?}"),
        }
        let msl = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Msl,
        )
        .expect("msl compile");
        match msl {
            CompiledShaderArtifact::Msl(src) => assert!(src.contains("metal_stdlib")),
            other => panic!("expected MSL, got {other:?}"),
        }
    }

    for flags in AbyssalFeatureFlags::all_permutations() {
        let compiled = compile_abyssal_wesl(flags).expect("compile abyssal permutation");
        assert_eq!(
            compiled.resolved_modules,
            vec![
                "package::common_math".to_owned(),
                "package::abyssal_void_parallax".to_owned(),
            ]
        );
        let spv = cross_compile_wgsl(
            &compiled.module_path,
            &compiled.wgsl_source,
            ShaderTargetBackend::Spirv,
        )
        .expect("spirv compile");
        match spv {
            CompiledShaderArtifact::Spirv(words) => {
                assert_eq!(words.first().copied(), Some(SPIRV_MAGIC));
            }
            other => panic!("expected SPIR-V, got {other:?}"),
        }
    }
}

#[test]
fn feature_flags_produce_distinct_wgsl_digests() {
    let base_h = HosieryFeatureFlags::default();
    let base_c = compile_hosiery_wesl(base_h).expect("hosiery base");
    let solari_c = compile_hosiery_wesl(HosieryFeatureFlags {
        solari_live: true,
        ..base_h
    })
    .expect("hosiery solari");
    let disp_c = compile_hosiery_wesl(HosieryFeatureFlags {
        skindentation_displace: true,
        ..base_h
    })
    .expect("hosiery displace");
    let wet_c = compile_hosiery_wesl(HosieryFeatureFlags {
        wet_cloth: true,
        ..base_h
    })
    .expect("hosiery wet");

    assert_ne!(base_c.report.digest, solari_c.report.digest);
    assert_ne!(base_c.report.digest, disp_c.report.digest);
    assert_ne!(base_c.report.digest, wet_c.report.digest);

    let a_base = compile_abyssal_wesl(AbyssalFeatureFlags::default()).expect("abyssal base");
    let a_solari = compile_abyssal_wesl(AbyssalFeatureFlags {
        solari_live: true,
        reduced_motion: false,
    })
    .expect("abyssal solari");
    let a_reduced = compile_abyssal_wesl(AbyssalFeatureFlags {
        solari_live: false,
        reduced_motion: true,
    })
    .expect("abyssal reduced");

    assert_ne!(a_base.report.digest, a_solari.report.digest);
    assert_ne!(a_base.report.digest, a_reduced.report.digest);
}

#[test]
fn uniform_struct_abis_match_naga_reflection() {
    assert_eq!(HosieryUniforms::byte_size(), HOSIERY_UNIFORM_BYTES);
    assert_eq!(HOSIERY_UNIFORM_BYTES, 224);
    assert_eq!(AbyssalVoidUniforms::byte_size(), ABYSSAL_UNIFORM_BYTES);
    assert_eq!(ABYSSAL_UNIFORM_BYTES, 144);

    let h_compiled = compile_hosiery_wesl(HosieryFeatureFlags::default()).expect("hosiery");
    let h_layout = reflect_struct_layout(
        "hosiery",
        &h_compiled.wgsl_source,
        "HosierySkindentationUniforms",
    )
    .expect("reflect HosierySkindentationUniforms");
    assert_eq!(h_layout.byte_size as usize, HOSIERY_UNIFORM_BYTES);
    assert_eq!(h_layout.members.len(), 11);

    let a_compiled = compile_abyssal_wesl(AbyssalFeatureFlags::default()).expect("abyssal");
    let a_layout = reflect_struct_layout("abyssal", &a_compiled.wgsl_source, "AbyssalVoidUniforms")
        .expect("reflect AbyssalVoidUniforms");
    assert_eq!(a_layout.byte_size as usize, ABYSSAL_UNIFORM_BYTES);
    assert_eq!(a_layout.members.len(), 6);
}

#[test]
fn skindentation_exhibits_trough_bulge_volume_conservation_and_sss_shift() {
    let params = SkindentationParams {
        strap_center_v: 0.5,
        strap_half_width: 0.08,
        contact_pressure: 0.8,
        bulge_ratio: 1.0,
        displace_scale_m: 0.006,
    };
    params.validate().expect("valid skindentation params");

    let base_skin = [0.85, 0.68, 0.58];
    let blood_sss = [0.95, 0.25, 0.22];

    let center = evaluate_skindentation_profile(0.5, &params, base_skin, blood_sss);
    let edge = evaluate_skindentation_profile(0.5 + 0.08, &params, base_skin, blood_sss);
    let bulge = evaluate_skindentation_profile(0.5 + 0.08 * 1.6, &params, base_skin, blood_sss);
    let far = evaluate_skindentation_profile(0.5 + 0.08 * 2.5, &params, base_skin, blood_sss);

    assert!(
        center.displacement < -0.75,
        "trough center must indent inward, got {}",
        center.displacement
    );
    assert!(
        edge.displacement.abs() < 1.0e-5,
        "edge must cross zero continuously, got {}",
        edge.displacement
    );
    assert!(
        bulge.displacement > 0.6,
        "adjacent flesh bulge must crest outward, got {}",
        bulge.displacement
    );
    assert_eq!(far.displacement, 0.0);

    // Contact AO is strongest around the strap edge and under the strap compared to far skin.
    assert!(edge.contact_ao < far.contact_ao);
    assert!(center.contact_ao < far.contact_ao);

    // SSS blood-compression tint shifts warmer/redder at the bulge crest and blanches under the strap.
    assert!(bulge.sss_warmth > center.sss_warmth);
    let bulge_red_ratio = bulge.sss_tint[0] / bulge.sss_tint[1];
    let center_red_ratio = center.sss_tint[0] / center.sss_tint[1];
    assert!(
        bulge_red_ratio > center_red_ratio,
        "capillary pooling at bulge crest must shift tint warmer ({bulge_red_ratio} vs {center_red_ratio})"
    );
    assert!(bulge.thickness_scale > center.thickness_scale);

    // Verify signed volume conservation across [-2.2, 2.2] via midpoint integration.
    let samples = 4400_usize;
    let u_min = -2.2_f32;
    let u_max = 2.2_f32;
    let du = (u_max - u_min) / samples as f32;
    let mut integral = 0.0_f64;
    for i in 0..samples {
        let u = u_min + (i as f32 + 0.5) * du;
        let v = params.strap_center_v + u * params.strap_half_width;
        let s = evaluate_skindentation_profile(v, &params, base_skin, blood_sss);
        integral += f64::from(s.displacement) * f64::from(du);
    }
    assert!(
        integral.abs() < 1.0e-3,
        "signed volume must be conserved near 0.0, got {integral}"
    );
}

#[test]
fn beer_lambert_denier_opacity_is_strictly_monotonic() {
    let profiles = [
        HosieryOpticalProfile::sheer_5d(),
        HosieryOpticalProfile::sheer_15d(),
        HosieryOpticalProfile::semi_opaque_40d(),
        HosieryOpticalProfile::matte_80d(),
    ];
    for p in &profiles {
        p.validate().expect("valid preset");
    }

    let cos_v = 0.85;
    let stretch = 1.15;
    let opacities: Vec<f32> = profiles
        .iter()
        .map(|p| {
            evaluate_opacity(
                p.extinction_sigma,
                p.rest_thickness_mm,
                p.denier,
                stretch,
                cos_v,
            )
        })
        .collect();
    assert!(
        opacities[0] < opacities[1] && opacities[1] < opacities[2] && opacities[2] < opacities[3],
        "expected 5D < 15D < 40D < 80D opacity, got {opacities:?}"
    );

    // Higher stretch thins fabric and increases transmittance.
    let t_unstretched = evaluate_transmittance(2.2, 0.45, 15.0, 1.0, 0.9);
    let t_stretched = evaluate_transmittance(2.2, 0.45, 15.0, 1.8, 0.9);
    assert!(t_stretched > t_unstretched);

    // Grazing view increases effective optical path and opacity.
    let o_front = evaluate_opacity(2.2, 0.45, 15.0, 1.0, 1.0);
    let o_grazing = evaluate_opacity(2.2, 0.45, 15.0, 1.0, 0.25);
    assert!(o_grazing > o_front);

    // Pattern kinds encode distinct shader discriminants.
    assert_eq!(HosieryPatternKind::SolidSheer.as_f32(), 0.0);
    assert_eq!(HosieryPatternKind::DiamondFishnet.as_f32(), 1.0);
    assert_eq!(HosieryPatternKind::HexFishnet.as_f32(), 2.0);
    assert_eq!(HosieryPatternKind::ScallopedLace.as_f32(), 3.0);

    // Joint compression bunching spikes opacity and introduces transverse micro-wrinkle slope.
    let unbent = evaluate_compression_bunching(1.0, 0.4);
    let bent_inner = evaluate_compression_bunching(0.65, 0.4);
    assert_eq!(unbent.wrinkle_slope, 0.0);
    assert_eq!(unbent.opacity_boost, 1.0);
    assert!(bent_inner.opacity_boost > 1.0);
    assert!(bent_inner.wrinkle_slope.abs() > 0.0);

    // Reusable 15-20D sheer tulle sleeve preset validates and sits between 15D and 40D.
    let sleeve = HosieryOpticalProfile::sheer_tulle_sleeve();
    sleeve.validate().expect("valid tulle sleeve preset");
    assert!((15.0..=20.0).contains(&sleeve.denier));
}

#[test]
fn wetness_darkens_diffuse_monotonically_while_preserving_sheen() {
    let base_rgb = [0.60, 0.55, 0.65];
    let steps = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
    let mut prev_luma = f32::MAX;
    let mut prev_sheen_mult = 0.0_f32;

    for w in steps {
        let resp = evaluate_wetness_albedo(base_rgb, w, true);
        let luma = 0.2126 * resp.diffuse_albedo[0]
            + 0.7152 * resp.diffuse_albedo[1]
            + 0.0722 * resp.diffuse_albedo[2];
        assert!(luma < prev_luma, "wetness={w} must reduce diffuse luma");
        assert!(
            resp.sheen_multiplier >= 1.0 && resp.sheen_multiplier >= prev_sheen_mult,
            "wetness={w} must preserve/boost specular sheen"
        );
        prev_luma = luma;
        prev_sheen_mult = resp.sheen_multiplier;
    }

    // Dual-lobe sheen responds cleanly to grazing angles and stays positive.
    let sheen_front = evaluate_dual_lobe_sheen(0.95, 0.1, 0.9, 0.48, 0.22, 0.78);
    let sheen_grazing = evaluate_dual_lobe_sheen(0.25, 0.1, 0.3, 0.48, 0.22, 0.78);
    assert!(sheen_front > 0.0);
    assert!(sheen_grazing > sheen_front);

    // Feature gate disabled returns exact dry albedo and unit multipliers.
    let dry = evaluate_wetness_albedo(base_rgb, 1.0, false);
    assert_eq!(dry.diffuse_albedo, base_rgb);
    assert_eq!(dry.sheen_multiplier, 1.0);
    assert_eq!(dry.transmittance_multiplier, 1.0);
}

#[test]
fn abyssal_parallax_shifts_with_view_angle_and_clamps_reduced_motion() {
    let params = AbyssalVoidParams::default();
    params.validate().expect("valid abyssal params");

    let off_center = evaluate_parallax_uv_offset([0.0, 0.0, 1.0], 0.5, params.parallax_depth);
    let off_tilt_a = evaluate_parallax_uv_offset([0.3, 0.1, 0.9], 0.5, params.parallax_depth);
    let off_tilt_b = evaluate_parallax_uv_offset([0.6, 0.2, 0.7], 0.5, params.parallax_depth);
    let off_deeper = evaluate_parallax_uv_offset([0.3, 0.1, 0.9], 1.0, params.parallax_depth);

    assert_eq!(off_center, [0.0, 0.0]);
    assert!(off_tilt_a[0].abs() > 0.0);
    assert!(off_tilt_b[0].abs() > off_tilt_a[0].abs());
    assert!(off_deeper[0].abs() > off_tilt_a[0].abs());

    let normal_sample =
        evaluate_abyssal_layer_sample([0.4, 0.6], [0.25, -0.1, 0.9], 2, 10.0, &params, false);
    let reduced_sample =
        evaluate_abyssal_layer_sample([0.4, 0.6], [0.25, -0.1, 0.9], 2, 10.0, &params, true);
    assert!(
        (reduced_sample.effective_time
            - normal_sample.effective_time * ABYSSAL_REDUCED_MOTION_SCALE)
            .abs()
            < 1.0e-5
    );
    assert!(reduced_sample.effective_time < normal_sample.effective_time);
    assert!(normal_sample.nebula_density.is_finite());
    assert!(normal_sample.star_intensity.is_finite());

    let glow_base = evaluate_rift_border_glow(0.24, 0.25, &params, false);
    let glow_solari = evaluate_rift_border_glow(0.24, 0.25, &params, true);
    assert!(glow_base > 0.0);
    assert!(glow_solari > glow_base);
}

#[test]
fn headless_bevy_app_registers_plugin_assets_and_resources() {
    let mut app = App::new();
    app.add_plugins(BevyWeslHosieryPlugin::default());
    app.update();

    let registry = app
        .world()
        .get_resource::<WeslHosieryRegistry>()
        .expect("registry resource registered");
    assert!(registry.suite_report.all_valid);
    assert_eq!(registry.suite_report.total_permutations, 12);
    assert_eq!(registry.shader_count, 2);
    assert_eq!(registry.preset_count, 2);

    let shaders = app.world().resource::<Assets<Shader>>();
    assert_eq!(shaders.len(), 2);
    let h_assets = app.world().resource::<Assets<HosieryMaterialExtension>>();
    assert_eq!(h_assets.len(), 1);
    let a_assets = app
        .world()
        .resource::<Assets<AbyssalVoidMaterialExtension>>();
    assert_eq!(a_assets.len(), 1);

    app.world_mut().write_message(MaterialDescriptorRegistered {
        key: "sheer_15d_default".to_owned(),
        module_path: "package::hosiery_skindentation".to_owned(),
    });
    app.update();
}

#[test]
fn crate_sources_and_docs_are_pure_ascii_and_clean_room_ip_free() {
    let sources: [(&str, &str); 7] = [
        (
            "assets/shaders/hosiery_skindentation.wesl",
            WESL_HOSIERY_SKINDENTATION,
        ),
        (
            "assets/shaders/abyssal_void_parallax.wesl",
            WESL_ABYSSAL_VOID_PARALLAX,
        ),
        ("src/lib.rs", include_str!("../src/lib.rs")),
        (
            "src/hosiery_material.rs",
            include_str!("../src/hosiery_material.rs"),
        ),
        (
            "src/abyssal_material.rs",
            include_str!("../src/abyssal_material.rs"),
        ),
        (
            "tests/wesl_hosiery_abyssal_tests.rs",
            include_str!("wesl_hosiery_abyssal_tests.rs"),
        ),
        (
            "docs/game/BEVY_WESL_HOSIERY_SKINDENTATION_ABYSSAL.md",
            include_str!("../../../docs/game/BEVY_WESL_HOSIERY_SKINDENTATION_ABYSSAL.md"),
        ),
    ];

    for (name, content) in sources {
        assert!(content.is_ascii(), "{name} must be pure ASCII");
        // Skip the forbidden list self-reference inside this test file.
        if name.ends_with("wesl_hosiery_abyssal_tests.rs") {
            continue;
        }
        let lower = content.to_ascii_lowercase();
        for term in FORBIDDEN_IP_TERMS {
            assert!(
                !lower.contains(term),
                "clean-room IP violation: '{term}' found in {name}"
            );
        }
    }
}
