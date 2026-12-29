#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-neural-render-frontier`:
//! DVSM zero-KV-cache and `O(1)` frame-budget bounds, huge `1e25` vector handling,
//! LSS ray/AABB/hosiery-cord bounds, coop-vec neural BRDF extreme-input finiteness,
//! multi-layer reservoir splatting, and DLSS 5 semantic tile packing.

use ef_cloth_hair_sim::{
    HairNode, HairStrand, HairSupportZone, HosieryPreset, SimulationArenaBudget,
};
use ef_neural_render_frontier::{
    BakedFastWeightMlp, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp,
    DVSM_FAST_WEIGHT_ABS_MAX, DVSM_MAX_HIDDEN_DIM, DVSM_MAX_LAYERS, DiffusionRelightManifest,
    DvsmFastWeightConfig, ForwardRelightPreset, FrontierError, LssSegment, MaterialFibreKind,
    MultiLayerReservoirSplatConfig, build_lss_from_cloth_hair_budget, build_lss_hosiery_cords,
    classify_reservoir_splat, evaluate_dvsm_view, intersect_ray_lss, pack_dvsm_fast_weight_tiles,
    run_neural_frontier_showcase, semantic_class_profile,
};
use ef_render_pathtrace::{Ray, Vec3};

#[test]
fn dvsm_frame_budget_bounds_and_extreme_rays_are_finite() {
    assert!(
        DvsmFastWeightConfig {
            kv_cache_bytes: 1,
            ..DvsmFastWeightConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        DvsmFastWeightConfig {
            hidden_dim: DVSM_MAX_HIDDEN_DIM + 1,
            ..DvsmFastWeightConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        DvsmFastWeightConfig {
            layer_count: DVSM_MAX_LAYERS + 1,
            ..DvsmFastWeightConfig::default()
        }
        .validate()
        .is_err()
    );
    assert!(
        DvsmFastWeightConfig {
            max_radiance: -1.0,
            ..DvsmFastWeightConfig::default()
        }
        .validate()
        .is_err()
    );

    let cfg = DvsmFastWeightConfig {
        hidden_dim: DVSM_MAX_HIDDEN_DIM,
        layer_count: DVSM_MAX_LAYERS,
        kv_cache_bytes: 0,
        max_radiance: 4.0,
    };
    let mlp = BakedFastWeightMlp::bake_deterministic("g146_budget_scene", cfg, 101)
        .expect("max bounded DVSM config must bake");
    assert_eq!(mlp.kv_cache_bytes(), 0);
    assert!(mlp.flops_per_ray() > 0);

    // Huge origin saturates smoothly via tanh; huge direction overflows len_sq and fails closed.
    let far_origin = evaluate_dvsm_view(&mlp, [1.0e25, -1.0e25, 1.0e25], [0.0, 0.0, 1.0])
        .expect("far origin stays finite via tanh");
    assert!(far_origin.density.is_finite() && (0.0..=1.0).contains(&far_origin.density));
    assert!(
        far_origin
            .rgb
            .iter()
            .all(|c| c.is_finite() && (0.0..=4.0).contains(c))
    );
    assert!(evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [1.0e25, 0.0, 0.0]).is_err());
    assert!(evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]).is_err());

    let packed_err = pack_dvsm_fast_weight_tiles(
        &[[DVSM_FAST_WEIGHT_ABS_MAX, 0.0, 0.0, 0.0]; COOP_VEC_TILE_WIDTH],
        usize::MAX,
    );
    assert!(packed_err.is_err());
    assert!(semantic_class_profile(0).is_some());
    assert!(semantic_class_profile(7).is_some());
    assert!(semantic_class_profile(u32::MAX).is_none());
}

#[test]
fn coop_vec_and_reservoir_splat_handle_extreme_finite_inputs() {
    for mat in MaterialFibreKind::ALL {
        let brdf = CoopVecBrdfMlp::for_material(mat);
        let extreme = brdf
            .evaluate(&CoopVecBrdfInput {
                wo: [0.0, 0.0, 1.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 1.0e-30,
                denier: 1.0e25,
            })
            .expect("extreme denier/stretch must clamp cleanly");
        assert!(
            extreme
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );

        let tiny = brdf
            .evaluate(&CoopVecBrdfInput {
                wo: [0.0, 0.0, 1.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 1.0e25,
                denier: 1.0e-30,
            })
            .expect("tiny effective denier must stay finite");
        assert!(
            tiny.iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );

        assert!(
            brdf.evaluate(&CoopVecBrdfInput {
                wo: [1.0e25, 0.0, 0.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 1.0,
                denier: 20.0,
            })
            .is_err()
        );
    }

    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    let far = classify_reservoir_splat(&splat_cfg, 1.0e25, 0.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0])
        .expect("large finite depth delta");
    assert!(far.depth_delta.is_finite());
    assert!(far.disoccluded);
    assert_eq!(far.temporal_weight_scale, 0.0);

    assert!(
        classify_reservoir_splat(&splat_cfg, -1.0, 1.0, [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]).is_err()
    );
    assert!(
        classify_reservoir_splat(&splat_cfg, 1.0, 1.0, [1.0e25, 0.0, 0.0], [0.0, 0.0, 1.0])
            .is_err()
    );
}

#[test]
fn lss_and_diffusion_manifest_reject_overflow_and_huge_vectors() {
    let seg = LssSegment {
        p0: [0.0, 0.0, 0.0],
        r0: 0.1,
        p1: [0.0, 1.0, 0.0],
        r1: 0.05,
        strand_id: 1,
    };
    let huge_ray = Ray::new(
        Vec3::new(1.0e25, 0.5, -2.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        10.0,
    );
    assert_eq!(intersect_ray_lss(&seg, &huge_ray), Ok(None));

    let bad_seg = LssSegment {
        p0: [f32::MAX, 0.0, 0.0],
        r0: f32::MAX,
        p1: [0.0, 1.0, 0.0],
        r1: 0.1,
        strand_id: 2,
    };
    assert!(matches!(
        bad_seg.aabb(),
        Err(FrontierError::NonFiniteOutput(_))
    ));

    let over_cords = build_lss_hosiery_cords(
        HosieryPreset::FishnetFine,
        [0.0, 0.0, 0.0],
        0.5,
        usize::MAX,
        0,
    );
    assert!(matches!(
        over_cords,
        Err(FrontierError::BudgetExceeded { .. })
    ));

    let strand = HairStrand {
        support: HairSupportZone::Head,
        segment_length: 0.05,
        stretch_compliance: 0.0,
        bend_compliance: 0.001,
        nodes: vec![
            HairNode {
                pos: [0.0, 1.0, 0.0],
                prev_pos: [0.0, 1.0, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 0.0,
            },
            HairNode {
                pos: [0.0, 0.95, 0.0],
                prev_pos: [0.0, 0.95, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 1.0,
            },
        ],
    };
    let tight = SimulationArenaBudget {
        max_hair_nodes: 1,
        ..SimulationArenaBudget::default()
    };
    assert!(build_lss_from_cloth_hair_budget(&tight, &[strand], 0.01, 0.002).is_err());

    let manifest = DiffusionRelightManifest::build_manifest(
        "g146_asset",
        128,
        128,
        &ForwardRelightPreset::ALL,
        8,
        42,
    )
    .expect("valid manifest");
    assert_eq!(manifest.inverse_plan.channels.len(), 5);
    assert_eq!(manifest.relight_passes.len(), 4);

    let report = run_neural_frontier_showcase();
    assert_eq!(report.dvsm_kv_cache_bytes, 0);
    assert!(report.lss_hit_detected);
    assert!(report.coop_vec_brdf_rgb.iter().all(|c| c.is_finite()));
}
