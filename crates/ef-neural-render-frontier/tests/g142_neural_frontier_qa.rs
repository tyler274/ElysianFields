//! G142.26 QA suite for `ef-neural-render-frontier`.
//!
//! Covers `TTB-DVSM` dimension/radiance/extreme-ray bounds, DLSS 5 semantic
//! class & fast-weight tile packing guards, and `CoopVecBrdfMlp` /
//! `MultiLayerReservoirSplatConfig` extreme boundary determinism.

#![forbid(unsafe_code)]

use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp, DVSM_MAX_HIDDEN_DIM,
    DVSM_MAX_LAYERS, Dlss5AdapterError, DvsmFastWeightConfig, FrontierError, MaterialFibreKind,
    MultiLayerReservoirSplatConfig, evaluate_dvsm_view, pack_dvsm_fast_weight_tiles,
    semantic_class_profile, validate_dlss5_adapter_dispatch,
};
use ef_shader_lab::dlss5_neural_pt::{Dlss5NeuralRadianceUniforms, Dlss5RayReconUniforms};

#[test]
fn dvsm_config_bounds_and_extreme_finite_rays_stay_bounded() {
    let valid_max = DvsmFastWeightConfig {
        hidden_dim: DVSM_MAX_HIDDEN_DIM,
        layer_count: DVSM_MAX_LAYERS,
        kv_cache_bytes: 0,
        max_radiance: 8.0,
    };
    assert!(valid_max.validate().is_ok());

    for bad_cfg in [
        DvsmFastWeightConfig {
            max_radiance: 0.0,
            ..DvsmFastWeightConfig::default()
        },
        DvsmFastWeightConfig {
            max_radiance: -2.0,
            ..DvsmFastWeightConfig::default()
        },
        DvsmFastWeightConfig {
            max_radiance: f32::INFINITY,
            ..DvsmFastWeightConfig::default()
        },
        DvsmFastWeightConfig {
            kv_cache_bytes: 1,
            ..DvsmFastWeightConfig::default()
        },
    ] {
        assert!(bad_cfg.validate().is_err());
    }

    assert!(
        BakedFastWeightMlp::bake_deterministic("   ", DvsmFastWeightConfig::default(), 1).is_err()
    );

    let cfg = DvsmFastWeightConfig {
        hidden_dim: 16,
        layer_count: 3,
        kv_cache_bytes: 0,
        max_radiance: 4.0,
    };
    let mlp = BakedFastWeightMlp::bake_deterministic("extreme_stage", cfg, 123).expect("bake");
    assert_eq!(mlp.kv_cache_bytes(), 0);
    let sample = evaluate_dvsm_view(&mlp, [1.0e6, -1.0e6, 1.0e6], [1_000.0, 2_000.0, 3_000.0])
        .expect("extreme finite ray");
    assert_eq!(sample.kv_cache_bytes, 0);
    assert!(sample.density.is_finite() && (0.0..=1.0).contains(&sample.density));
    assert!(
        sample
            .rgb
            .iter()
            .all(|&c| c.is_finite() && (0.0..=cfg.max_radiance).contains(&c))
    );
}

#[test]
fn dlss5_adapter_rejects_invalid_class_and_non_finite_fast_weights() {
    assert!(semantic_class_profile(8).is_none());
    assert!(semantic_class_profile(u32::MAX).is_none());

    // Empty, non-aligned, and non-finite tile payloads fail closed.
    assert!(pack_dvsm_fast_weight_tiles(&[], 0).is_err());
    assert!(pack_dvsm_fast_weight_tiles(&[[0.0; 4]; COOP_VEC_TILE_WIDTH - 1], 0).is_err());

    for bad_val in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut tiles = vec![[0.0_f32; 4]; COOP_VEC_TILE_WIDTH];
        tiles[1][2] = bad_val;
        assert!(matches!(
            pack_dvsm_fast_weight_tiles(&tiles, 0),
            Err(Dlss5AdapterError::InvalidCoefficient {
                slot: 1,
                component: 2
            })
        ));
    }

    // Dispatch rejects out-of-range semantic class id and mismatched tile count.
    let tiles = vec![[0.1_f32; 4]; COOP_VEC_TILE_WIDTH];
    let packed = pack_dvsm_fast_weight_tiles(&tiles, 0).expect("valid pack");
    let rad = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: COOP_VEC_TILE_WIDTH as u32,
        ..Dlss5NeuralRadianceUniforms::default()
    };
    let recon = Dlss5RayReconUniforms::default();
    assert!(validate_dlss5_adapter_dispatch(&rad, &recon, 8, &packed).is_err());

    let mismatched = Dlss5NeuralRadianceUniforms {
        num_fast_weight_tiles: (COOP_VEC_TILE_WIDTH * 2) as u32,
        ..rad
    };
    assert!(validate_dlss5_adapter_dispatch(&mismatched, &recon, 0, &packed).is_err());
}

#[test]
fn coop_vec_brdf_and_splat_config_extreme_boundaries() {
    let extreme_input = CoopVecBrdfInput {
        wo: [0.999, 0.0, 0.045],
        wi: [-0.999, 0.0, 0.045],
        stretch_area: 4.0,
        denier: 200.0,
    };
    for mat in MaterialFibreKind::ALL {
        let mlp = CoopVecBrdfMlp::for_material(mat);
        let a = mlp.evaluate(&extreme_input).expect("eval a");
        let b = mlp.evaluate(&extreme_input).expect("eval b");
        assert_eq!(a, b);
        assert!(a.iter().all(|&c| c.is_finite() && (0.0..=1.0).contains(&c)));
    }

    for bad_splat in [
        MultiLayerReservoirSplatConfig {
            foreground_depth_threshold: f32::NAN,
            ..MultiLayerReservoirSplatConfig::default()
        },
        MultiLayerReservoirSplatConfig {
            background_depth_threshold: f32::INFINITY,
            ..MultiLayerReservoirSplatConfig::default()
        },
        MultiLayerReservoirSplatConfig {
            normal_disocclusion_cos: -1.1,
            ..MultiLayerReservoirSplatConfig::default()
        },
    ] {
        assert!(matches!(
            bad_splat.validate(),
            Err(FrontierError::InvalidConfig(_) | FrontierError::NonFiniteInput(_))
        ));
    }
}
