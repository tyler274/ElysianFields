#![forbid(unsafe_code)]
//! G144.85 QA suite for `ef-neural-render-frontier`.
//!
//! Covers DLSS 5 `TTB-DVSM` zero-KV-cache, 8-wide tile alignment, fast-weight
//! finiteness/bounds caps, and `CoopVecBrdfMlp` non-finite input rejection.

use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DVSM_FAST_WEIGHT_ABS_MAX, DVSM_MAX_FAST_WEIGHT_TILES, Dlss5AdapterError, DvsmFastWeightConfig,
    FrontierError, MaterialFibreKind, evaluate_dvsm_view, pack_dvsm_fast_weight_tiles,
    semantic_class_profile,
};

#[test]
fn dvsm_fast_weight_packer_enforces_zero_kv_alignment_and_finite_caps() {
    let valid_tiles = vec![[0.25_f32, -0.5, 0.75, 0.0]; COOP_VEC_TILE_WIDTH];
    let packed = pack_dvsm_fast_weight_tiles(&valid_tiles, 0).expect("valid tile pack");
    assert_eq!(packed.kv_cache_bytes, 0);
    assert_eq!(packed.byte_len, COOP_VEC_TILE_WIDTH * 16);
    assert_eq!(packed.byte_len % 16, 0);

    assert_eq!(
        pack_dvsm_fast_weight_tiles(&valid_tiles, 32),
        Err(Dlss5AdapterError::KvCacheForbidden { observed_bytes: 32 })
    );
    assert!(matches!(
        pack_dvsm_fast_weight_tiles(&valid_tiles[..COOP_VEC_TILE_WIDTH - 1], 0),
        Err(Dlss5AdapterError::InvalidTileCount { .. })
    ));

    let mut nan_tiles = valid_tiles.clone();
    nan_tiles[2][1] = f32::NAN;
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&nan_tiles, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 2,
            component: 1,
        })
    );

    let mut oob_tiles = valid_tiles;
    oob_tiles[0][3] = DVSM_FAST_WEIGHT_ABS_MAX + 0.01;
    assert_eq!(
        pack_dvsm_fast_weight_tiles(&oob_tiles, 0),
        Err(Dlss5AdapterError::InvalidCoefficient {
            slot: 0,
            component: 3,
        })
    );

    assert!(semantic_class_profile(0).is_some());
    assert!(semantic_class_profile(7).is_some());
    assert!(semantic_class_profile(8).is_none());
    assert_eq!(DVSM_MAX_FAST_WEIGHT_TILES % COOP_VEC_TILE_WIDTH, 0);
}

#[test]
fn dvsm_and_coop_vec_reject_non_finite_rays_and_weights() {
    let mlp =
        BakedFastWeightMlp::bake_deterministic("g144_scene", DvsmFastWeightConfig::default(), 7)
            .expect("bake mlp");
    assert!(matches!(
        evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [f32::NAN, 0.0, 1.0]),
        Err(FrontierError::NonFiniteInput(_))
    ));
    assert!(matches!(
        evaluate_dvsm_view(&mlp, [f32::INFINITY, 0.0, 0.0], [0.0, 0.0, 1.0]),
        Err(FrontierError::NonFiniteInput(_))
    ));

    let mut brdf = CoopVecBrdfMlp::for_material(MaterialFibreKind::MetallicFoil);
    assert!(matches!(
        brdf.evaluate(&CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [f32::INFINITY, 0.0, 1.0],
            stretch_area: 1.0,
            denier: 20.0,
        }),
        Err(FrontierError::NonFiniteInput(_))
    ));
    brdf.w0[0] = f32::NAN;
    assert!(matches!(
        brdf.evaluate(&CoopVecBrdfInput {
            wo: [0.0, 0.0, 1.0],
            wi: [0.0, 0.0, 1.0],
            stretch_area: 1.0,
            denier: 20.0,
        }),
        Err(FrontierError::NonFiniteInput(_))
    ));
}
