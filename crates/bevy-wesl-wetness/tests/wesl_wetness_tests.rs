//! Offline integration tests for `bevy-wesl-wetness`:
//! - All 10 `@if(...)` WESL permutations validated through `naga 30.0.2` (WGSL, SPIR-V, MSL)
//! - Distinct WGSL digests across every permutation
//! - Exact uniform ABI byte sizes (`256`, `160`, `128`) matching `naga` reflection
//! - Eight physically grounded presets passing validation and failing closed on bad inputs
//! - CPU parity tests for clearcoat lift, anime face suppression, gravity tangent rivulets,
//!   concavity pooling, neckline drip handoff, Lagarde porous darkening/saturation, satin boning,
//!   Voronoi puddle ripples, rain vs branching lightning, and WebGL2 LDR hue-preserving clamp
//! - Headless Bevy `App` plugin registration
//! - Pure-ASCII, zero em dash, and clean-room hygiene verification

use std::collections::BTreeSet;

#[cfg(feature = "bevy-plugin")]
use bevy::app::App;
#[cfg(feature = "bevy-plugin")]
use bevy::asset::Assets;
#[cfg(feature = "bevy-plugin")]
use bevy::shader::Shader;
#[cfg(feature = "bevy-plugin")]
use bevy_wesl_wetness::{
    BevyWeslWetnessPlugin, PuddleMaterialExtension, WeatherFxMaterialExtension,
    WetnessDescriptorRegistered, WetnessMaterialExtension, WetnessShaderRegistry,
};
use bevy_wesl_wetness::{
    PUDDLE_UNIFORM_BYTES, PresetDomain, PuddleOpticalConfig, PuddleUniforms,
    WEATHER_FX_UNIFORM_BYTES, WESL_CHARACTER_WETNESS_RIVULETS, WESL_RAIN_STREAKS_LIGHTNING,
    WESL_WET_GROUND_PUDDLES, WETNESS_UNIFORM_BYTES, WeatherFxOpticalConfig, WeatherFxUniforms,
    WetnessMaterialUniforms, WetnessOpticalConfig, WetnessPermutation, WetnessPreset,
    apply_ldr_hue_preserving_clamp, compile_wetness_wesl, evaluate_clearcoat_energy,
    evaluate_concavity_pool, evaluate_face_wetness_mask, evaluate_neckline_drip_transfer,
    evaluate_porous_wet_fabric, evaluate_puddle_ripple, evaluate_rivulet_sample,
    evaluate_satin_boning_specular, evaluate_weather_fx_sample, ior_to_f0, project_gravity_tangent,
    validate_all_wetness_permutations,
};
use ef_shader_lab::{
    CompiledShaderArtifact, ShaderTargetBackend, cross_compile_wgsl, reflect_struct_layout,
};

const SPIRV_MAGIC: u32 = 0x0723_0203;

const FORBIDDEN_TOKENS: &[&str] = &[
    concat!("kaf", "ka"),
    concat!("fire", "fly"),
    concat!("sk", "irk"),
    concat!("nih", "ilux"),
    concat!("ste", "lle"),
    concat!("cae", "lus"),
    concat!("hon", "kai"),
    concat!("gen", "shin"),
    concat!("zen", "less"),
    concat!("hoyo", "verse"),
    concat!("mih", "oyo"),
    concat!("bro", "nya"),
    concat!("see", "le"),
    concat!("ach", "eron"),
    concat!("fur", "ina"),
    concat!("rai", "den"),
    concat!("silver", " palace"),
    concat!("/ho", "me/"),
    concat!("DA", "B-"),
    concat!("P-D", "AB-"),
];

#[test]
fn all_ten_wetness_permutations_validate_wgsl_spirv_msl_with_distinct_digests() {
    let suite =
        validate_all_wetness_permutations().expect("all 10 wetness permutations must validate");
    assert_eq!(suite.total_permutations, 10);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 10);

    let mut digests = BTreeSet::new();
    for permutation in WetnessPermutation::ALL {
        let compiled = compile_wetness_wesl(permutation).expect("compile wetness permutation");
        assert_eq!(
            compiled.resolved_modules,
            vec![
                "package::common_math".to_owned(),
                permutation.shader_kind().module_path().to_owned(),
            ]
        );
        assert!(compiled.report.validation_ok, "{}", permutation.label());
        assert!(
            compiled.report.wgsl_out_bytes > 0,
            "{}",
            permutation.label()
        );
        assert!(compiled.report.spirv_words > 0, "{}", permutation.label());
        assert!(compiled.report.msl_out_bytes > 0, "{}", permutation.label());
        assert!(
            compiled.report.entry_points.iter().any(|e| e == "vs_main"),
            "missing vs_main in {}",
            permutation.label()
        );
        assert!(
            compiled.report.entry_points.iter().any(|e| e == "fs_main"),
            "missing fs_main in {}",
            permutation.label()
        );
        assert!(
            digests.insert(compiled.report.digest),
            "duplicate digest for {}",
            permutation.label()
        );
        println!(
            "naga_digest {} = {:#018x} (wgsl={}B, spv={}w, msl={}B)",
            permutation.label(),
            compiled.report.digest,
            compiled.report.wgsl_out_bytes,
            compiled.report.spirv_words,
            compiled.report.msl_out_bytes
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
    assert_eq!(digests.len(), 10);
}

#[test]
fn uniform_abis_match_naga_reflection() {
    assert_eq!(WetnessMaterialUniforms::byte_size(), WETNESS_UNIFORM_BYTES);
    assert_eq!(WETNESS_UNIFORM_BYTES, 256);
    assert_eq!(PuddleUniforms::byte_size(), PUDDLE_UNIFORM_BYTES);
    assert_eq!(PUDDLE_UNIFORM_BYTES, 160);
    assert_eq!(WeatherFxUniforms::byte_size(), WEATHER_FX_UNIFORM_BYTES);
    assert_eq!(WEATHER_FX_UNIFORM_BYTES, 128);

    let char_compiled = compile_wetness_wesl(WetnessPermutation::CharacterHybridHdr).expect("char");
    let char_layout = reflect_struct_layout(
        "character_wetness",
        &char_compiled.wgsl_source,
        "WetnessMaterialUniforms",
    )
    .expect("reflect WetnessMaterialUniforms");
    assert_eq!(char_layout.byte_size as usize, WETNESS_UNIFORM_BYTES);
    assert_eq!(char_layout.members.len(), 13);
    assert_eq!(char_layout.members[0].offset, 0);
    assert_eq!(char_layout.members[1].offset, 64);
    assert_eq!(char_layout.members[12].offset, 240);

    let puddle_compiled =
        compile_wetness_wesl(WetnessPermutation::GroundPuddlesRipplesHdr).expect("puddle");
    let puddle_layout = reflect_struct_layout(
        "wet_ground_puddles",
        &puddle_compiled.wgsl_source,
        "PuddleUniforms",
    )
    .expect("reflect PuddleUniforms");
    assert_eq!(puddle_layout.byte_size as usize, PUDDLE_UNIFORM_BYTES);
    assert_eq!(puddle_layout.members.len(), 7);
    assert_eq!(puddle_layout.members[0].offset, 0);
    assert_eq!(puddle_layout.members[1].offset, 64);
    assert_eq!(puddle_layout.members[6].offset, 144);

    let fx_compiled =
        compile_wetness_wesl(WetnessPermutation::WeatherLightningBoltLdr).expect("fx");
    let fx_layout = reflect_struct_layout(
        "rain_streaks_lightning",
        &fx_compiled.wgsl_source,
        "WeatherFxUniforms",
    )
    .expect("reflect WeatherFxUniforms");
    assert_eq!(fx_layout.byte_size as usize, WEATHER_FX_UNIFORM_BYTES);
    assert_eq!(fx_layout.members.len(), 5);
    assert_eq!(fx_layout.members[0].offset, 0);
    assert_eq!(fx_layout.members[1].offset, 64);
    assert_eq!(fx_layout.members[4].offset, 112);
}

#[test]
fn all_eight_presets_validate_and_reject_invalid_params() {
    assert_eq!(WetnessPreset::ALL.len(), 8);
    let mut keys = BTreeSet::new();
    for preset in WetnessPreset::ALL {
        assert!(keys.insert(preset.key()));
        assert!(!preset.display_name().is_empty());
        match preset.domain() {
            PresetDomain::Character => {
                let cfg = preset.character_config().expect("char config");
                cfg.validate().expect("valid char config");
                let _u = preset.to_wetness_uniforms().expect("char uniforms");
                #[cfg(feature = "bevy-plugin")]
                {
                    let ext = WetnessMaterialExtension::try_new(&cfg).expect("char ext");
                    assert_eq!(ext.uniforms.base_albedo_wetness[3], cfg.global_wetness);
                }
            }
            PresetDomain::Ground => {
                let cfg = preset.puddle_config().expect("puddle config");
                cfg.validate().expect("valid puddle config");
                let _u = preset.to_puddle_uniforms().expect("puddle uniforms");
                #[cfg(feature = "bevy-plugin")]
                {
                    let ext = PuddleMaterialExtension::try_new(&cfg).expect("puddle ext");
                    assert_eq!(ext.uniforms.cobble_albedo_wetness[3], cfg.wetness);
                }
            }
            PresetDomain::WeatherFx => {
                let cfg = preset.weather_fx_config().expect("fx config");
                cfg.validate().expect("valid fx config");
                let _u = preset.to_weather_fx_uniforms().expect("fx uniforms");
                #[cfg(feature = "bevy-plugin")]
                {
                    let ext = WeatherFxMaterialExtension::try_new(&cfg).expect("fx ext");
                    assert_eq!(ext.uniforms.tint_and_intensity[3], cfg.emissive_intensity);
                }
            }
        }
    }

    // Invalid bounds and NaN must fail closed.
    let bad_ior = WetnessOpticalConfig {
        clearcoat_ior: 4.0,
        ..WetnessOpticalConfig::default()
    };
    assert!(bad_ior.validate().is_err());

    let nan_wet = PuddleOpticalConfig {
        wetness: f32::NAN,
        ..PuddleOpticalConfig::default()
    };
    assert!(nan_wet.validate().is_err());

    let bad_fx = WeatherFxOpticalConfig {
        bolt_flash_phase: 1.5,
        ..WeatherFxOpticalConfig::default()
    };
    assert!(bad_fx.validate().is_err());
}

#[test]
fn clearcoat_energy_lift_and_anime_face_suppression_behave_physically() {
    let f0_water = ior_to_f0(1.333);
    assert!(
        (f0_water - 0.02037).abs() < 0.0005,
        "water IOR 1.333 should yield F0 ~= 0.02037, got {f0_water}"
    );

    let wet_cfg = WetnessPreset::AnimeFacePreservedWetSkin
        .character_config()
        .expect("wet skin");
    let dry_cfg = WetnessPreset::DrySkin.character_config().expect("dry skin");

    let dry_energy = evaluate_clearcoat_energy(0.85, 1.0, dry_cfg.global_wetness, 0.0, &dry_cfg);
    let wet_neck = evaluate_clearcoat_energy(0.85, 1.0, wet_cfg.global_wetness, 0.5, &wet_cfg);
    let wet_grazing = evaluate_clearcoat_energy(0.15, 1.0, wet_cfg.global_wetness, 0.5, &wet_cfg);
    assert_eq!(dry_energy, 0.0);
    assert!(
        wet_neck > 0.5,
        "wet clearcoat neck peak must carry strong specular lift, got {wet_neck}"
    );
    assert!(
        wet_grazing > wet_neck * 4.0,
        "water Fresnel must boost grazing clearcoat ({wet_grazing}) strongly over front view ({wet_neck})"
    );

    // Face wetness must be strongly suppressed compared to neck/collarbone/cleavage.
    let face_w = evaluate_face_wetness_mask(wet_cfg.global_wetness, 1.0, wet_cfg.face_suppression);
    let neck_w = evaluate_face_wetness_mask(wet_cfg.global_wetness, 0.0, wet_cfg.face_suppression);
    assert!(
        face_w < neck_w * 0.2,
        "anime face wetness ({face_w}) must be heavily suppressed vs neck ({neck_w})"
    );

    let pool_flat = evaluate_concavity_pool(0.0, 0.0, &wet_cfg);
    let pool_clavicle = evaluate_concavity_pool(0.8, 0.5, &wet_cfg);
    assert_eq!(pool_flat, 0.0);
    assert!(pool_clavicle > 0.8);
}

#[test]
fn gravity_tangent_rivulets_and_neckline_drip_handoff() {
    let cfg = WetnessPreset::AnimeFacePreservedWetSkin
        .character_config()
        .expect("wet skin");

    // On a tilted chest normal, gravity tangent must remain orthogonal to normal and point downward.
    let normal = [0.0, 0.5_f32, 0.866_f32];
    let g_tan = project_gravity_tangent(normal, [0.0, -1.0, 0.0]);
    let dot_gn = normal[0] * g_tan[0] + normal[1] * g_tan[1] + normal[2] * g_tan[2];
    assert!(dot_gn.abs() < 1.0e-4, "g_tan must be tangent to normal");
    assert!(g_tan[1] < -0.5, "g_tan must point downward along surface");

    // Rivulet sample must animate between t=0.0 and t=0.5.
    let mut changed = false;
    for i in 0..24 {
        let uv = [0.15 + (i as f32) * 0.03, 0.25 + (i as f32) * 0.02];
        let s0 = evaluate_rivulet_sample(uv, normal, [1.0, 0.0, 0.0], 0.0, 0.9, &cfg);
        let s1 = evaluate_rivulet_sample(uv, normal, [1.0, 0.0, 0.0], 0.5, 0.9, &cfg);
        if (s0.droplet - s1.droplet).abs() > 0.01 || (s0.wake - s1.wake).abs() > 0.01 {
            changed = true;
            break;
        }
    }
    assert!(changed, "rivulets must animate between t=0.0 and t=0.5");

    // Neckline drip handoff transfers upper outflow below neckline_v and decays down the bodice.
    let above_neck = evaluate_neckline_drip_transfer(cfg.neckline_v - 0.12, 0.9, &cfg);
    let at_bodice_top = evaluate_neckline_drip_transfer(cfg.neckline_v + 0.02, 0.9, &cfg);
    let far_below = evaluate_neckline_drip_transfer(cfg.neckline_v + 0.52, 0.9, &cfg);
    assert!(at_bodice_top > above_neck * 4.0);
    assert!(at_bodice_top > far_below);
}

#[test]
fn lagarde_porous_cloth_and_satin_boning_behave_physically() {
    let lace_cfg = WetnessPreset::CrimsonLaceWet
        .character_config()
        .expect("crimson lace");
    let dry = evaluate_porous_wet_fabric(lace_cfg.base_albedo, 0.0, 0.0, 0.3, &lace_cfg);
    let wet = evaluate_porous_wet_fabric(lace_cfg.base_albedo, 0.85, 0.4, 0.3, &lace_cfg);

    assert!(
        wet.luminance_ratio < dry.luminance_ratio * 0.65,
        "wet porous cloth must darken significantly ({} vs {})",
        wet.luminance_ratio,
        dry.luminance_ratio
    );
    assert!(
        wet.chroma_ratio > 1.25,
        "wet porous cloth must boost saturation ({})",
        wet.chroma_ratio
    );
    assert!(wet.damp_sheen > dry.damp_sheen);
    assert!(wet.sheer_boost > 0.0);

    // Satin boning produces crisp specular peaks on vertical rib crests vs troughs.
    let satin_cfg = WetnessPreset::SatinCorsetSoaked
        .character_config()
        .expect("satin corset");
    let crest = evaluate_satin_boning_specular(0.0, 0.85, 0.99, 0.94, &satin_cfg);
    let trough = evaluate_satin_boning_specular(
        0.5 / satin_cfg.boning_rib_freq,
        0.85,
        0.99,
        0.94,
        &satin_cfg,
    );
    assert!(
        crest > trough * 3.0,
        "boning crest specular ({crest}) must sharply exceed trough ({trough})"
    );
}

#[test]
fn puddle_voronoi_ripples_weather_fx_and_ldr_clamp() {
    let puddle_cfg = WetnessPreset::WetCobblestonePuddle
        .puddle_config()
        .expect("puddle");
    let trough_t0 = evaluate_puddle_ripple([0.33, 0.47], 0.15, 0.0, true, &puddle_cfg);
    let trough_t1 = evaluate_puddle_ripple([0.33, 0.47], 0.15, 0.45, true, &puddle_cfg);
    let dry_peak = evaluate_puddle_ripple([0.33, 0.47], 0.90, 0.45, true, &puddle_cfg);
    let flat_static = evaluate_puddle_ripple([0.33, 0.47], 0.15, 0.45, false, &puddle_cfg);

    assert!(trough_t0.puddle_mask > 0.9);
    assert!(dry_peak.puddle_mask < 0.05);
    assert!(
        trough_t0.cobble_dark_scale < 0.55,
        "wet cobblestone must darken significantly vs dry 1.0, got {}",
        trough_t0.cobble_dark_scale
    );
    assert_eq!(flat_static.ripple_normal, [0.0, 1.0, 0.0]);
    assert_ne!(
        trough_t0.ripple_normal, trough_t1.ripple_normal,
        "Voronoi puddle ripples must vary over time"
    );

    let rain_cfg = WetnessPreset::SlantedRainStreak
        .weather_fx_config()
        .expect("rain");
    let bolt_cfg = WetnessPreset::LightningCore
        .weather_fx_config()
        .expect("bolt");
    let rain_px = evaluate_weather_fx_sample([0.5, 0.45], 1.2, 0.25, false, &rain_cfg);
    let bolt_px = evaluate_weather_fx_sample([0.5, 0.50], 1.2, 0.25, true, &bolt_cfg);
    assert!(rain_px[3] >= 0.0 && rain_px[3] <= 1.0);
    assert!(
        bolt_px[2] > 1.0,
        "HDR lightning core/corona should exceed 1.0 before LDR clamp"
    );

    // WebGL2 LDR clamp keeps peak <= 1.0 while preserving hue ratios.
    let hdr = [6.4, 3.2, 1.6];
    let clamped = apply_ldr_hue_preserving_clamp(hdr, 0.96, true);
    let peak = clamped[0].max(clamped[1]).max(clamped[2]);
    assert!(peak <= 1.0 && peak > 0.0);
    assert!((hdr[0] / hdr[1] - clamped[0] / clamped[1]).abs() < 1.0e-5);
    assert!((hdr[1] / hdr[2] - clamped[1] / clamped[2]).abs() < 1.0e-5);
    assert_eq!(apply_ldr_hue_preserving_clamp(hdr, 0.96, false), hdr);
}

#[cfg(feature = "bevy-plugin")]
#[test]
fn headless_bevy_app_registers_wetness_plugin_and_eight_presets() {
    let mut app = App::new();
    app.add_plugins(BevyWeslWetnessPlugin);
    app.update();

    let registry = app
        .world()
        .get_resource::<WetnessShaderRegistry>()
        .expect("WetnessShaderRegistry resource");
    assert!(registry.suite_report.all_valid);
    assert_eq!(registry.suite_report.total_permutations, 10);
    assert_eq!(registry.shader_count, 5);
    assert_eq!(registry.descriptors.len(), 8);

    assert_eq!(app.world().resource::<Assets<Shader>>().len(), 5);
    assert_eq!(
        app.world()
            .resource::<Assets<WetnessMaterialExtension>>()
            .len(),
        5
    );
    assert_eq!(
        app.world()
            .resource::<Assets<PuddleMaterialExtension>>()
            .len(),
        1
    );
    assert_eq!(
        app.world()
            .resource::<Assets<WeatherFxMaterialExtension>>()
            .len(),
        2
    );

    app.world_mut().write_message(WetnessDescriptorRegistered {
        key: "satin_corset_soaked_character_satin_hdr".to_owned(),
        permutation_label: WetnessPermutation::CharacterSatinHdr.label().to_owned(),
    });
    app.update();
}

#[test]
fn pt_w09_cpu_ref_functions_never_propagate_nan() {
    let cfg = WetnessOpticalConfig::default();
    assert!(evaluate_face_wetness_mask(f32::NAN, 0.5, 0.8).is_finite());
    assert!((evaluate_face_wetness_mask(f32::INFINITY, 0.0, 0.0) - 1.0).abs() < 1.0e-6);
    assert!(evaluate_concavity_pool(f32::NAN, f32::INFINITY, &cfg).is_finite());
    assert!(evaluate_neckline_drip_transfer(f32::NAN, f32::NAN, &cfg).is_finite());
    assert!(evaluate_clearcoat_energy(f32::NAN, f32::NAN, f32::NAN, f32::NAN, &cfg).is_finite());
    assert!(
        evaluate_satin_boning_specular(f32::NAN, f32::NAN, f32::NAN, f32::NAN, &cfg).is_finite()
    );
    let fab = evaluate_porous_wet_fabric(
        [f32::NAN, 0.5, f32::INFINITY],
        f32::NAN,
        f32::NAN,
        f32::NAN,
        &cfg,
    );
    assert!(fab.wet_albedo.iter().all(|c| c.is_finite()));
    assert!(fab.damp_sheen.is_finite());
    assert!(ior_to_f0(f32::NAN).is_finite());
    assert!(ior_to_f0(f32::INFINITY) > ior_to_f0(1.0));
    let clamped = apply_ldr_hue_preserving_clamp([f32::NAN, f32::INFINITY, -1.0], f32::NAN, true);
    assert!(
        clamped
            .iter()
            .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
    );
    let fx = evaluate_weather_fx_sample(
        [0.5, 0.5],
        0.1,
        0.2,
        true,
        &WeatherFxOpticalConfig {
            bolt_flash_phase: f32::NAN,
            streak_softness: f32::NAN,
            ..WeatherFxOpticalConfig::default()
        },
    );
    assert!(fx.iter().all(|c| c.is_finite()));
}

#[test]
fn crate_sources_are_pure_ascii_and_clean_room() {
    let files: [(&str, &str); 10] = [
        (
            "assets/shaders/character_wetness_rivulets.wesl",
            WESL_CHARACTER_WETNESS_RIVULETS,
        ),
        (
            "assets/shaders/wet_ground_puddles.wesl",
            WESL_WET_GROUND_PUDDLES,
        ),
        (
            "assets/shaders/rain_streaks_lightning.wesl",
            WESL_RAIN_STREAKS_LIGHTNING,
        ),
        ("src/lib.rs", include_str!("../src/lib.rs")),
        ("src/uniforms.rs", include_str!("../src/uniforms.rs")),
        ("src/presets.rs", include_str!("../src/presets.rs")),
        ("src/cpu_ref.rs", include_str!("../src/cpu_ref.rs")),
        ("src/plugin.rs", include_str!("../src/plugin.rs")),
        (
            "tests/wesl_wetness_tests.rs",
            include_str!("wesl_wetness_tests.rs"),
        ),
        ("Cargo.toml", include_str!("../Cargo.toml")),
    ];

    for (name, content) in files {
        assert!(content.is_ascii(), "{name} must be pure ASCII");
        assert!(
            !content.contains('\u{2014}'),
            "{name} must not contain Unicode em dashes"
        );
        let lower = content.to_ascii_lowercase();
        for token in FORBIDDEN_TOKENS {
            let needle = token.to_ascii_lowercase();
            assert!(
                !lower.contains(&needle),
                "clean-room violation: forbidden token found in {name}"
            );
        }
    }
}
