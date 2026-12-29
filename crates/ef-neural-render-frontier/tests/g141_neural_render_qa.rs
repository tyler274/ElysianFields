//! Wave G141 QA integration tests for `ef-neural-render-frontier`.
//!
//! Covers DLSS 5 semantic adapter and anti-radius-halving policy guards,
//! `TTB-DVSM` zero-KV-cache enforcement, non-finite input rejections across
//! neural/LSS/splat APIs, and deterministic digests.
#![forbid(unsafe_code)]

use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DVSM_FAST_WEIGHT_ABS_MAX, DVSM_MAX_FAST_WEIGHT_TILES, DiffusionRelightManifest,
    Dlss5AdapterError, Dlss5SemanticClass, DvsmFastWeightConfig, ForwardRelightPreset,
    FrontierError, LssSegment, MaterialFibreKind, MultiLayerReservoirSplatConfig,
    NeuralFrontierReport, SEMANTIC_CLASS_WEIGHT_TABLE, classify_reservoir_splat,
    evaluate_dvsm_view, intersect_ray_lss, is_valid_dvsm_tile_header, pack_dvsm_fast_weight_tiles,
    run_neural_frontier_showcase, semantic_class_profile, validate_dlss5_adapter_dispatch,
};
use ef_render_pathtrace::{Ray, Vec3};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms,
};

#[test]
fn dlss5_semantic_adapter_and_anti_radius_halving_policy() {
    for class in Dlss5SemanticClass::ALL {
        let profile = semantic_class_profile(class.id()).expect("profile exists");
        assert!(profile.multi_bounce_gain_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.subsurface_weight_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.specular_preserve_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.transparency_mask_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
    }
    assert_eq!(SEMANTIC_CLASS_WEIGHT_TABLE.len(), 8);
    assert!(!is_valid_dvsm_tile_header(0, 0));
    assert!(!is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH - 1, 0));
    assert!(!is_valid_dvsm_tile_header(
        DVSM_MAX_FAST_WEIGHT_TILES + COOP_VEC_TILE_WIDTH,
        0
    ));
    assert!(!is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH, 16));
    assert!(is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH, 0));

    let coeffs = vec![[0.25_f32, -0.25, 0.5, -0.5]; COOP_VEC_TILE_WIDTH];
    let packed = pack_dvsm_fast_weight_tiles(&coeffs, 0).expect("valid pack");
    let rad = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: COOP_VEC_TILE_WIDTH as u32,
        style_lock_bps: DLSS5_MAX_STYLE_LOCK_BPS,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let recon = Dlss5RayReconUniforms::default();
    assert!(
        validate_dlss5_adapter_dispatch(&rad, &recon, Dlss5SemanticClass::Foil.id(), &packed)
            .is_ok()
    );

    let bad_style = Dlss5NeuralRadianceUniforms {
        style_lock_bps: DLSS5_MAX_STYLE_LOCK_BPS + 1,
        ..rad
    };
    assert!(
        validate_dlss5_adapter_dispatch(&bad_style, &recon, Dlss5SemanticClass::Foil.id(), &packed)
            .is_err()
    );

    let bad_halving = Dlss5RayReconUniforms {
        forbid_spatial_radius_halving: 0,
        ..recon
    };
    assert!(
        validate_dlss5_adapter_dispatch(&rad, &bad_halving, Dlss5SemanticClass::Foil.id(), &packed)
            .is_err()
    );

    let mut bad_width = packed.clone();
    bad_width.tile_width = 4;
    assert!(matches!(
        validate_dlss5_adapter_dispatch(&rad, &recon, 0, &bad_width),
        Err(Dlss5AdapterError::InvalidTileCount { .. })
    ));

    let mut bad_mag = coeffs;
    bad_mag[2][3] = DVSM_FAST_WEIGHT_ABS_MAX + 0.01;
    assert!(matches!(
        pack_dvsm_fast_weight_tiles(&bad_mag, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 2,
            component: 3
        })
    ));
}

#[test]
fn non_finite_inputs_fail_closed_across_dvsm_brdf_lss_and_splat() {
    let mlp = BakedFastWeightMlp::bake_deterministic("scene", DvsmFastWeightConfig::default(), 7)
        .expect("bake dvsm");
    assert!(evaluate_dvsm_view(&mlp, [f32::NAN, 0.0, 0.0], [0.0, 0.0, 1.0]).is_err());
    assert!(evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [f32::NEG_INFINITY, 0.0, 1.0]).is_err());
    assert!(evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]).is_err());

    let brdf = CoopVecBrdfMlp::for_material(MaterialFibreKind::SheerNylon);
    for bad_input in [
        CoopVecBrdfInput {
            wo: [f32::NAN, 0.0, 1.0],
            wi: [0.0, 0.0, 1.0],
            stretch_area: 1.0,
            denier: 20.0,
        },
        CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [f32::INFINITY, 0.0, 1.0],
            stretch_area: 1.0,
            denier: 20.0,
        },
        CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [0.0, 0.0, 1.0],
            stretch_area: f32::NAN,
            denier: 20.0,
        },
        CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [0.0, 0.0, 1.0],
            stretch_area: 0.0,
            denier: 20.0,
        },
        CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [0.0, 0.0, 1.0],
            stretch_area: 1.0,
            denier: f32::INFINITY,
        },
    ] {
        assert!(brdf.evaluate(&bad_input).is_err());
    }

    let seg = LssSegment {
        p0: [0.0, 0.0, 0.0],
        r0: 0.1,
        p1: [0.0, 1.0, 0.0],
        r1: 0.1,
        strand_id: 1,
    };
    let inverted_ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0), 5.0, 1.0);
    assert!(matches!(
        intersect_ray_lss(&seg, &inverted_ray),
        Err(FrontierError::NonFiniteInput(_))
    ));
    let bad_seg = LssSegment {
        r0: f32::NAN,
        ..seg
    };
    assert!(bad_seg.validate().is_err());

    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    assert!(
        classify_reservoir_splat(&splat_cfg, f32::NAN, 1.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0])
            .is_err()
    );
    assert!(
        classify_reservoir_splat(&splat_cfg, -0.1, 1.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]).is_err()
    );
    assert!(
        classify_reservoir_splat(&splat_cfg, 1.0, 1.0, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]).is_err()
    );
}

#[test]
fn dvsm_diffusion_manifest_and_showcase_digests_are_deterministic() {
    let mlp_a1 =
        BakedFastWeightMlp::bake_deterministic("stage", DvsmFastWeightConfig::default(), 9)
            .expect("a1");
    let mlp_a2 =
        BakedFastWeightMlp::bake_deterministic("stage", DvsmFastWeightConfig::default(), 9)
            .expect("a2");
    let mlp_b =
        BakedFastWeightMlp::bake_deterministic("stage", DvsmFastWeightConfig::default(), 10)
            .expect("b");
    assert_eq!(mlp_a1.parameter_digest, mlp_a2.parameter_digest);
    assert_ne!(mlp_a1.parameter_digest, mlp_b.parameter_digest);
    assert_eq!(mlp_a1.kv_cache_bytes(), 0);

    let m1 = DiffusionRelightManifest::build_manifest(
        "key_card",
        256,
        358,
        &ForwardRelightPreset::ALL,
        16,
        0x1111,
    )
    .expect("m1");
    let m2 = DiffusionRelightManifest::build_manifest(
        "key_card",
        256,
        358,
        &ForwardRelightPreset::ALL,
        16,
        0x1111,
    )
    .expect("m2");
    let m3 = DiffusionRelightManifest::build_manifest(
        "key_card",
        256,
        358,
        &ForwardRelightPreset::ALL,
        16,
        0x2222,
    )
    .expect("m3");
    assert_eq!(m1.manifest_digest, m2.manifest_digest);
    assert_ne!(m1.manifest_digest, m3.manifest_digest);

    let r1 = run_neural_frontier_showcase();
    let r2 = run_neural_frontier_showcase();
    assert_eq!(r1, r2);
    let json_a = serde_json::to_string(&r1).expect("ser a");
    let json_b = serde_json::to_string(&r2).expect("ser b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    let decoded: NeuralFrontierReport = serde_json::from_str(&json_a).expect("de");
    assert_eq!(decoded, r1);
}
