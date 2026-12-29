//! Offline integration tests for `bevy-wesl-hair`:
//! - All 8 `@if(...)` WESL permutations validated through `naga 30.0.2` (WGSL, SPIR-V, MSL)
//! - Distinct WGSL digests across every permutation
//! - Exact `HairMaterialUniforms` ABI byte size (224 B) matching `naga` reflection
//! - Six physically grounded hair presets passing validation
//! - CPU parity tests for dual-lobe R/TT/TRT response, angel-ring shift, and WebGL2 LDR clamp
//! - Headless Bevy `App` plugin registration
//! - Pure-ASCII and clean-room hygiene verification

use std::collections::BTreeSet;

use bevy::app::App;
use bevy::asset::Assets;
use bevy::shader::Shader;
use bevy_wesl_hair::{
    BevyWeslHairPlugin, HAIR_UNIFORM_BYTES, HairDescriptorRegistered, HairMaterialExtension,
    HairMaterialUniforms, HairOpticalConfig, HairPermutation, HairPreset, HairShadeFrame,
    HairShaderRegistry, WESL_HAIR_MARSCHNER_CARDS, apply_hair_tone_clamp, compile_hair_wesl,
    evaluate_angel_ring, evaluate_marschner_lobes, validate_all_hair_permutations,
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
    concat!("/ho", "me/"),
    concat!("DA", "B-"),
    concat!("P-D", "AB-"),
];

#[test]
fn all_eight_hair_permutations_validate_wgsl_spirv_msl_with_distinct_digests() {
    let suite = validate_all_hair_permutations().expect("all 8 hair permutations must validate");
    assert_eq!(suite.total_permutations, 8);
    assert!(suite.all_valid);
    assert_eq!(suite.reports.len(), 8);

    let mut digests = BTreeSet::new();
    for permutation in HairPermutation::ALL {
        let compiled = compile_hair_wesl(permutation).expect("compile hair permutation");
        assert_eq!(
            compiled.resolved_modules,
            vec![
                "package::common_math".to_owned(),
                "package::hair_marschner_cards".to_owned(),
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
    assert_eq!(digests.len(), 8);
}

#[test]
fn hair_uniform_abi_matches_naga_reflection() {
    assert_eq!(HairMaterialUniforms::byte_size(), HAIR_UNIFORM_BYTES);
    assert_eq!(HAIR_UNIFORM_BYTES, 224);

    let compiled = compile_hair_wesl(HairPermutation::DesktopStrandHdr).expect("compile");
    let layout = reflect_struct_layout("hair", &compiled.wgsl_source, "HairMaterialUniforms")
        .expect("reflect HairMaterialUniforms");
    assert_eq!(layout.byte_size as usize, HAIR_UNIFORM_BYTES);
    assert_eq!(layout.members.len(), 11);
    assert_eq!(layout.members[0].offset, 0);
    assert_eq!(layout.members[1].offset, 64);
    assert_eq!(layout.members[10].offset, 208);
}

#[test]
fn all_six_presets_validate_and_have_distinct_configs() {
    assert_eq!(HairPreset::ALL.len(), 6);
    let mut keys = BTreeSet::new();
    for preset in HairPreset::ALL {
        assert!(keys.insert(preset.key()));
        let cfg = preset.config();
        cfg.validate().expect("preset config must be valid");
        let ext = HairMaterialExtension::try_new(&cfg).expect("material extension");
        assert_eq!(ext.uniforms.root_color_melanin[3], cfg.melanin);
        assert_eq!(ext.uniforms.tip_color_pheomelanin[3], cfg.pheomelanin);
    }

    // Jet black has higher eumelanin than platinum silver.
    assert!(HairPreset::JetBlack.config().melanin > HairPreset::PlatinumSilver.config().melanin);
    // Crimson auburn has higher pheomelanin than jet black.
    assert!(
        HairPreset::CrimsonAuburn.config().pheomelanin > HairPreset::JetBlack.config().pheomelanin
    );

    // Out-of-range and non-finite inputs fail closed.
    let bad = HairOpticalConfig {
        melanin: 1.5,
        ..HairOpticalConfig::default()
    };
    assert!(bad.validate().is_err());
    let nan_cfg = HairOpticalConfig {
        r_exponent: f32::NAN,
        ..HairOpticalConfig::default()
    };
    assert!(nan_cfg.validate().is_err());
}

#[test]
fn marschner_lobes_and_tt_backscatter_behave_physically() {
    let cfg = HairPreset::CrimsonAuburn.config();
    let front_frame = HairShadeFrame {
        tangent: [0.0, 1.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        light_dir: [0.0, 0.05, 0.99],
        view_dir: [0.0, 0.0, 1.0],
    };
    let backlit_frame = HairShadeFrame {
        light_dir: [0.0, 0.05, -0.99],
        ..front_frame
    };

    let front = evaluate_marschner_lobes(&front_frame, &cfg, 0.0);
    let backlit = evaluate_marschner_lobes(&backlit_frame, &cfg, 0.0);

    assert!(front.lobe_r > 0.0 && front.lobe_trt > 0.0);
    assert!(
        backlit.lobe_tt > front.lobe_tt,
        "TT transmitted scatter must peak when backlit ({} vs {})",
        backlit.lobe_tt,
        front.lobe_tt
    );

    // Opposite cuticle shifts separate R and TRT peaks along the tangent.
    let shifted_r = evaluate_marschner_lobes(
        &HairShadeFrame {
            light_dir: [0.0, 0.25, 0.97],
            ..front_frame
        },
        &cfg,
        0.0,
    );
    let shifted_trt = evaluate_marschner_lobes(
        &HairShadeFrame {
            light_dir: [0.0, -0.25, 0.97],
            ..front_frame
        },
        &cfg,
        0.0,
    );
    assert_ne!(shifted_r.lobe_r, shifted_trt.lobe_r);
    assert_ne!(shifted_r.lobe_trt, shifted_trt.lobe_trt);
}

#[test]
fn angel_ring_shifts_band_and_disables_cleanly() {
    let cfg = HairPreset::RosePink.config();
    let frame = HairShadeFrame {
        tangent: [0.0, 1.0, 0.0],
        normal: [0.0, 0.0, 1.0],
        light_dir: [0.0, 0.12, 0.99],
        view_dir: [0.0, -0.05, 0.99],
    };

    let disabled = evaluate_angel_ring(&frame, 0.45, &cfg, 0.0, false);
    let crown = evaluate_angel_ring(&frame, 0.45, &cfg, 0.0, true);
    let root = evaluate_angel_ring(&frame, 0.02, &cfg, 0.0, true);
    let tip = evaluate_angel_ring(&frame, 0.99, &cfg, 0.0, true);

    assert_eq!(disabled, 0.0);
    assert!(crown > 0.0, "angel ring must illuminate crown band");
    assert_eq!(root, 0.0, "angel ring must taper cleanly at root");
    assert_eq!(tip, 0.0, "angel ring must taper cleanly at tip");

    // Tangent shift repositions peak ring elevation.
    let shifted_cfg = HairOpticalConfig {
        angel_ring_shift: 0.42,
        ..cfg
    };
    let shifted_val = evaluate_angel_ring(&frame, 0.45, &shifted_cfg, 0.0, true);
    assert_ne!(crown, shifted_val);
}

#[test]
fn webgl2_ldr_clamp_preserves_hue_and_bounds_peak() {
    let hdr = [3.6, 1.8, 0.9];
    let unclamped = apply_hair_tone_clamp(hdr, 0.98, false);
    assert_eq!(unclamped, hdr);

    let clamped = apply_hair_tone_clamp(hdr, 0.98, true);
    let peak = clamped[0].max(clamped[1]).max(clamped[2]);
    assert!(peak <= 1.0, "LDR peak must be <= 1.0, got {peak}");
    assert!(peak > 0.0);

    // Chromaticity ratios remain exact.
    let r_g_hdr = hdr[0] / hdr[1];
    let r_g_ldr = clamped[0] / clamped[1];
    let g_b_hdr = hdr[1] / hdr[2];
    let g_b_ldr = clamped[1] / clamped[2];
    assert!((r_g_hdr - r_g_ldr).abs() < 1.0e-5);
    assert!((g_b_hdr - g_b_ldr).abs() < 1.0e-5);

    // Negative channels clamp to zero safely.
    assert_eq!(apply_hair_tone_clamp([-1.0, 0.2, 0.1], 0.98, true)[0], 0.0);
}

#[test]
fn headless_bevy_app_registers_hair_plugin_and_six_presets() {
    let mut app = App::new();
    app.add_plugins(BevyWeslHairPlugin::default());
    app.update();

    let registry = app
        .world()
        .get_resource::<HairShaderRegistry>()
        .expect("HairShaderRegistry resource");
    assert!(registry.suite_report.all_valid);
    assert_eq!(registry.suite_report.total_permutations, 8);
    assert_eq!(registry.shader_count, 2);
    assert_eq!(registry.descriptors.len(), 6);

    assert_eq!(app.world().resource::<Assets<Shader>>().len(), 2);
    assert_eq!(
        app.world()
            .resource::<Assets<HairMaterialExtension>>()
            .len(),
        6
    );

    app.world_mut().write_message(HairDescriptorRegistered {
        key: "jet_black_desktop_strand_hdr".to_owned(),
        permutation_label: HairPermutation::DesktopStrandHdr.label().to_owned(),
    });
    app.update();
}

#[test]
fn crate_sources_and_docs_are_pure_ascii_and_clean_room() {
    let files: [(&str, &str); 9] = [
        (
            "assets/shaders/hair_marschner_cards.wesl",
            WESL_HAIR_MARSCHNER_CARDS,
        ),
        ("src/lib.rs", include_str!("../src/lib.rs")),
        ("src/uniforms.rs", include_str!("../src/uniforms.rs")),
        ("src/presets.rs", include_str!("../src/presets.rs")),
        ("src/cpu_ref.rs", include_str!("../src/cpu_ref.rs")),
        ("src/plugin.rs", include_str!("../src/plugin.rs")),
        (
            "tests/hair_wesl_tests.rs",
            include_str!("hair_wesl_tests.rs"),
        ),
        ("Cargo.toml", include_str!("../Cargo.toml")),
        (
            "docs/game/WESL_MARSCHNER_HAIR_RENDERING.md",
            include_str!("../../../docs/game/WESL_MARSCHNER_HAIR_RENDERING.md"),
        ),
    ];

    for (name, content) in files {
        assert!(content.is_ascii(), "{name} must be pure ASCII");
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
