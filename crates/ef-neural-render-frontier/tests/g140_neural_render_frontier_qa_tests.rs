//! Integration QA for `ef-neural-render-frontier`: `TTB-DVSM` zero-KV fast-weight
//! budgets, `DLSS 5` semantic-class / shader-ABI dispatch parity, *DiffusionRenderer*
//! manifest completeness, and multi-layer reservoir splat / `LSS` budget checks.

use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DVSM_FAST_WEIGHT_ABS_MAX, DVSM_FAST_WEIGHT_SLOT_BYTES, DVSM_MAX_HIDDEN_DIM, DVSM_MAX_LAYERS,
    DiffusionRelightManifest, Dlss5AdapterError, Dlss5SemanticClass, DvsmFastWeightConfig,
    ForwardRelightPreset, FrontierError, GbufferChannelKind, MaterialFibreKind,
    MultiLayerReservoirSplatConfig, ReservoirLayerKind, SEMANTIC_CLASS_WEIGHT_TABLE,
    classify_reservoir_splat, evaluate_dvsm_view, is_valid_dvsm_tile_header,
    pack_dvsm_fast_weight_tiles, run_neural_frontier_showcase, semantic_class_profile,
    validate_dlss5_adapter_dispatch,
};
use ef_shader_lab::dlss5_neural_pt::{
    DLSS5_MAX_STYLE_LOCK_BPS, DLSS5_SEMANTIC_CLASS_COUNT, Dlss5NeuralRadianceUniforms,
    Dlss5RayReconUniforms,
};

#[test]
fn dvsm_zero_kv_cache_and_fast_weight_budget_bounds_hold() {
    let default_cfg = DvsmFastWeightConfig::default();
    assert_eq!(default_cfg.kv_cache_bytes, 0);
    assert!(default_cfg.validate().is_ok());

    // Any non-zero KV cache is strictly rejected.
    let bad_kv = DvsmFastWeightConfig {
        kv_cache_bytes: 16,
        ..default_cfg
    };
    assert_eq!(
        bad_kv.validate(),
        Err(FrontierError::KvCacheForbidden { observed_bytes: 16 })
    );

    // Hidden width, layer count, and radiance bounds fail closed.
    let bad_hidden_zero = DvsmFastWeightConfig {
        hidden_dim: 0,
        ..default_cfg
    };
    assert!(bad_hidden_zero.validate().is_err());

    let bad_hidden_over = DvsmFastWeightConfig {
        hidden_dim: DVSM_MAX_HIDDEN_DIM + 1,
        ..default_cfg
    };
    assert!(bad_hidden_over.validate().is_err());

    let bad_layers_over = DvsmFastWeightConfig {
        layer_count: DVSM_MAX_LAYERS + 1,
        ..default_cfg
    };
    assert!(bad_layers_over.validate().is_err());

    let bad_radiance = DvsmFastWeightConfig {
        max_radiance: f32::NAN,
        ..default_cfg
    };
    assert!(bad_radiance.validate().is_err());

    // Deterministic baking and evaluation produce identical, clamped, finite samples.
    let mlp_a =
        BakedFastWeightMlp::bake_deterministic("g140_card", default_cfg, 77).expect("bake mlp a");
    let mlp_b =
        BakedFastWeightMlp::bake_deterministic("g140_card", default_cfg, 77).expect("bake mlp b");
    assert_eq!(mlp_a, mlp_b);

    let s1 = evaluate_dvsm_view(&mlp_a, [0.0, 0.0, -2.0], [0.0, 0.1, 1.0]).expect("eval s1");
    let s2 = evaluate_dvsm_view(&mlp_b, [0.0, 0.0, -2.0], [0.0, 0.1, 1.0]).expect("eval s2");
    assert_eq!(s1, s2);
    for ch in s1.rgb {
        assert!(ch.is_finite() && ch >= 0.0 && ch <= default_cfg.max_radiance);
    }
    assert!(s1.density.is_finite() && s1.density >= 0.0);
}

#[test]
fn dlss5_semantic_table_and_shader_abi_dispatch_parity_hold() {
    assert_eq!(
        SEMANTIC_CLASS_WEIGHT_TABLE.len(),
        DLSS5_SEMANTIC_CLASS_COUNT as usize
    );
    for class in Dlss5SemanticClass::ALL {
        let profile = semantic_class_profile(class.id()).expect("profile present");
        assert_eq!(profile.class_id, class.id());
        assert!(profile.multi_bounce_gain_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.subsurface_weight_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.specular_preserve_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
        assert!(profile.transparency_mask_bps <= DLSS5_MAX_STYLE_LOCK_BPS);
    }

    assert!(is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH, 0));
    assert!(!is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH - 1, 0));
    assert!(!is_valid_dvsm_tile_header(COOP_VEC_TILE_WIDTH, 4));

    let coeffs = vec![[0.5_f32, -0.5, 1.0, -1.0]; COOP_VEC_TILE_WIDTH];
    let packed = pack_dvsm_fast_weight_tiles(&coeffs, 0).expect("valid packed tiles");
    assert_eq!(packed.tile_width, COOP_VEC_TILE_WIDTH);
    assert_eq!(packed.kv_cache_bytes, 0);
    assert_eq!(
        packed.byte_len,
        COOP_VEC_TILE_WIDTH * DVSM_FAST_WEIGHT_SLOT_BYTES
    );
    assert_eq!(packed.byte_len % 16, 0);

    let mut out_of_range = coeffs;
    out_of_range[0][0] = DVSM_FAST_WEIGHT_ABS_MAX + 0.01;
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&out_of_range, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 0,
            component: 0,
        })
    );

    let rad = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: COOP_VEC_TILE_WIDTH as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let recon = Dlss5RayReconUniforms::default();

    let resolved =
        validate_dlss5_adapter_dispatch(&rad, &recon, Dlss5SemanticClass::Foil.id(), &packed)
            .expect("valid shader dispatch");
    assert_eq!(resolved.label, "foil");

    // Enabling spatial radius halving must fail closed.
    let bad_recon = Dlss5RayReconUniforms {
        forbid_spatial_radius_halving: 0,
        ..recon
    };
    assert!(
        validate_dlss5_adapter_dispatch(&rad, &bad_recon, Dlss5SemanticClass::Foil.id(), &packed)
            .is_err()
    );

    // Mismatched uniform tile count must fail closed.
    let bad_rad = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: (COOP_VEC_TILE_WIDTH * 2) as u32,
        ..rad
    };
    assert!(
        validate_dlss5_adapter_dispatch(&bad_rad, &recon, Dlss5SemanticClass::Foil.id(), &packed)
            .is_err()
    );
}

#[test]
fn diffusion_manifest_coop_vec_brdf_and_reservoir_splat_parity_hold() {
    let manifest = DiffusionRelightManifest::build_manifest(
        "g140_showcase_card",
        256,
        358,
        &ForwardRelightPreset::ALL,
        12,
        21,
    )
    .expect("valid manifest");
    assert_eq!(
        manifest.inverse_plan.channels.len(),
        GbufferChannelKind::ALL.len()
    );
    assert_eq!(
        manifest.relight_passes.len(),
        ForwardRelightPreset::ALL.len()
    );

    // Cooperative-vector BRDF MLP stays finite and deterministic across all material archetypes.
    let query = CoopVecBrdfInput {
        wo: [0.0, 0.4, 0.9],
        wi: [0.2, 0.5, 0.85],
        stretch_area: 1.15,
        denier: 40.0,
    };
    for kind in MaterialFibreKind::ALL {
        let mlp = CoopVecBrdfMlp::for_material(kind);
        let a = mlp.evaluate(&query).expect("brdf eval a");
        let b = mlp.evaluate(&query).expect("brdf eval b");
        assert_eq!(a, b);
        for v in a {
            assert!(v.is_finite() && v >= 0.0);
        }
    }

    // Reservoir splat thresholds classify foreground, midground, and disocclusion cleanly.
    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    assert!(splat_cfg.validate().is_ok());

    let fg = classify_reservoir_splat(&splat_cfg, 1.0, 1.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0])
        .expect("foreground classify");
    assert_eq!(fg.layer, ReservoirLayerKind::Foreground);
    assert!(!fg.disoccluded);

    let mid = classify_reservoir_splat(&splat_cfg, 2.0, 1.5, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
        .expect("midground classify");
    assert_eq!(mid.layer, ReservoirLayerKind::Midground);
    assert!(mid.disoccluded);

    let inverted = MultiLayerReservoirSplatConfig {
        foreground_depth_threshold: 0.9,
        background_depth_threshold: 0.2,
        ..splat_cfg
    };
    assert!(inverted.validate().is_err());

    // Showcase report stays deterministic across repeated invocations.
    let first = run_neural_frontier_showcase();
    let second = run_neural_frontier_showcase();
    assert_eq!(first, second);
    assert_eq!(first.dvsm_kv_cache_bytes, 0);
    assert_eq!(first.diffusion_channel_count, GbufferChannelKind::ALL.len());
    assert_eq!(first.coop_vec_tile_width, COOP_VEC_TILE_WIDTH);
}
