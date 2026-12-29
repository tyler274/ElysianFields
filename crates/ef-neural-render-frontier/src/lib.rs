#![forbid(unsafe_code)]
//! Neural rendering frontier contracts: `TTB-DVSM` `O(1)` fast-weight novel-view synthesis,
//! *DiffusionRenderer* offline relighting manifests, Linear Swept Spheres (LSS) hair and
//! hosiery-cord primitives, cooperative-vector (`8DNA`) neural BRDF MLPs, and multi-layer
//! reservoir splatting thresholds.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod coop_vec_mlp;
pub mod diffusion_renderer;
pub mod dlss5_semantic_adapter;
pub mod dvsm;
pub mod lss;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    NeuralFrontierBackendMode, NeuralFrontierCapabilityResource, NeuralFrontierSystemSet,
    NeuralRenderFrontierBevyPlugin, UpdateNeuralFrontierConfigCommand,
    ValidateDiffusionManifestCommand, build_neural_solari_lighting,
    evaluate_frontier_solari_bridge, required_frontier_solari_features,
};

use ef_cloth_hair_sim::{
    HairNode, HairStrand, HairSupportZone, HosieryPreset, SimulationArenaBudget,
};
use ef_render_pathtrace::{PathSample, Ray, Reservoir, RngState, Vec3, update_reservoir};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use coop_vec_mlp::{
    COOP_VEC_INPUT_DIM, COOP_VEC_TILE_WIDTH, CoopVecBrdfInput, CoopVecBrdfMlp, MaterialFibreKind,
    MultiLayerReservoirSplatConfig, ReservoirLayerKind, ReservoirSplatDecision,
    classify_reservoir_splat, splat_reservoir_layered,
};
pub use diffusion_renderer::{
    DIFFUSION_MANIFEST_SCHEMA_VERSION, DiffusionRelightManifest, ForwardRelightPass,
    ForwardRelightPreset, GbufferChannelKind, InverseRenderPlan,
};
pub use dlss5_semantic_adapter::{
    DLSS5_ADAPTER_KANI_HARNESS_COUNT, DVSM_FAST_WEIGHT_ABS_MAX, DVSM_FAST_WEIGHT_SLOT_BYTES,
    DVSM_MAX_FAST_WEIGHT_TILES, Dlss5AdapterError, Dlss5SemanticClass, PackedDvsmFastWeights,
    SEMANTIC_CLASS_WEIGHT_TABLE, SemanticClassWeightProfile, is_valid_dvsm_tile_header,
    pack_dvsm_fast_weight_tiles, semantic_class_profile, validate_dlss5_adapter_dispatch,
};
pub use dvsm::{
    BakedFastWeightMlp, DVSM_INPUT_DIM, DVSM_MAX_HIDDEN_DIM, DVSM_MAX_LAYERS, DVSM_OUTPUT_DIM,
    DvsmFastWeightConfig, DvsmRadianceSample, FastWeightLayer, evaluate_dvsm_view,
};
pub use lss::{
    LssHit, LssSegment, build_lss_from_cloth_hair_budget, build_lss_hosiery_cords,
    intersect_ray_lss,
};

/// Errors returned by neural rendering frontier contracts and validation checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrontierError {
    /// Caller supplied an invalid configuration parameter.
    #[error("invalid neural frontier configuration: {0}")]
    InvalidConfig(&'static str),
    /// A `TTB-DVSM` configuration violated the strict zero-KV-cache invariant.
    #[error(
        "kv-cache is forbidden for TTB-DVSM fast-weight MLPs (observed {observed_bytes} bytes)"
    )]
    KvCacheForbidden {
        /// Non-zero KV-cache size requested by the caller.
        observed_bytes: usize,
    },
    /// Input contained `NaN` or infinite floating-point values.
    #[error("non-finite neural frontier input: {0}")]
    NonFiniteInput(&'static str),
    /// Evaluation produced `NaN` or infinite floating-point values.
    #[error("non-finite neural frontier output: {0}")]
    NonFiniteOutput(&'static str),
    /// *DiffusionRenderer* manifest failed schema or channel-completeness validation.
    #[error("invalid diffusion relight manifest: {0}")]
    InvalidManifest(&'static str),
    /// Simulation or geometry primitive budget was exceeded.
    #[error("budget exceeded for {resource}: requested {requested}, limit {limit}")]
    BudgetExceeded {
        /// Bounded resource pool name.
        resource: &'static str,
        /// Observed element count.
        requested: usize,
        /// Hard upper limit.
        limit: usize,
    },
    /// Underlying cloth/hair/hosiery simulation error.
    #[error("simulation error: {0}")]
    Simulation(#[from] ef_cloth_hair_sim::SimError),
}

/// Consolidated deterministic report emitted by [`run_neural_frontier_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NeuralFrontierReport {
    /// Sample evaluated from the baked `TTB-DVSM` fast-weight MLP.
    pub dvsm_sample: DvsmRadianceSample,
    /// Verified KV-cache footprint (must always be `0`).
    pub dvsm_kv_cache_bytes: usize,
    /// Exact multiply-add FLOP count per DVSM ray (`O(1)`).
    pub dvsm_flops_per_ray: usize,
    /// Deterministic digest of the *DiffusionRenderer* relighting manifest.
    pub diffusion_manifest_digest: u64,
    /// Number of G-buffer channels declared in the inverse-render plan.
    pub diffusion_channel_count: usize,
    /// Number of forward relighting passes in the manifest.
    pub diffusion_relight_pass_count: usize,
    /// Total LSS primitives generated from showcase hair strands and hosiery cords.
    pub lss_segment_count: usize,
    /// Whether the showcase ray intersected the generated LSS strand geometry.
    pub lss_hit_detected: bool,
    /// Evaluated RGB reflectance from the `8DNA` cooperative-vector neural BRDF.
    pub coop_vec_brdf_rgb: [f32; 3],
    /// Cooperative-vector tile width (`8`).
    pub coop_vec_tile_width: usize,
    /// Depth stratification layer assigned during multi-layer reservoir splatting.
    pub reservoir_layer: ReservoirLayerKind,
    /// Whether the showcase temporal reservoir pair triggered disocclusion.
    pub reservoir_disoccluded: bool,
}

/// Execute a deterministic end-to-end showcase spanning every neural frontier module.
#[must_use]
pub fn run_neural_frontier_showcase() -> NeuralFrontierReport {
    let mlp = BakedFastWeightMlp::bake_deterministic(
        "penacony_diorama_stage",
        DvsmFastWeightConfig::default(),
        0x5EED_0030,
    )
    .expect("default DVSM config must bake cleanly");
    let dvsm_sample = evaluate_dvsm_view(&mlp, [0.0, 1.2, -3.5], [0.0, -0.1, 1.0])
        .expect("showcase DVSM ray must evaluate cleanly");

    let manifest = DiffusionRelightManifest::build_manifest(
        "penacony_key_card_001",
        512,
        716,
        &ForwardRelightPreset::ALL,
        24,
        0xD1FF_0030,
    )
    .expect("showcase diffusion manifest must validate cleanly");

    let strand = HairStrand {
        support: HairSupportZone::Head,
        segment_length: 0.05,
        stretch_compliance: 0.0,
        bend_compliance: 0.001,
        nodes: vec![
            HairNode {
                pos: [0.0, 1.6, 0.0],
                prev_pos: [0.0, 1.6, 0.0],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 0.0,
            },
            HairNode {
                pos: [0.0, 1.5, 0.02],
                prev_pos: [0.0, 1.5, 0.02],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 1.0,
            },
            HairNode {
                pos: [0.0, 1.4, 0.05],
                prev_pos: [0.0, 1.4, 0.05],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: 1.0,
            },
        ],
    };
    let mut lss_segments = build_lss_from_cloth_hair_budget(
        &SimulationArenaBudget::default(),
        &[strand],
        0.015,
        0.004,
    )
    .expect("showcase hair LSS segments must build cleanly");
    let cord_segments =
        build_lss_hosiery_cords(HosieryPreset::FishnetFine, [0.0, 0.2, 0.0], 0.5, 4, 100)
            .expect("showcase hosiery LSS cords must build cleanly");
    lss_segments.extend(cord_segments);

    let ray = Ray::new(
        Vec3::new(0.0, 1.55, -1.0),
        Vec3::new(0.0, 0.0, 1.0),
        0.001,
        10.0,
    );
    let lss_hit_detected = lss_segments
        .iter()
        .any(|seg| matches!(intersect_ray_lss(seg, &ray), Ok(Some(_))));

    let brdf = CoopVecBrdfMlp::from_hosiery_preset(HosieryPreset::Denier15SheerSilk);
    let coop_vec_brdf_rgb = brdf
        .evaluate(&CoopVecBrdfInput {
            wo: [0.2, 0.1, 0.97],
            wi: [-0.3, 0.2, 0.93],
            stretch_area: 1.15,
            denier: 15.0,
        })
        .expect("showcase coop-vec BRDF must evaluate cleanly");

    let splat_cfg = MultiLayerReservoirSplatConfig::default();
    let mut rng = RngState::new(0x0030_5741);
    let mut dst = Reservoir::new();
    let mut src = Reservoir::new();
    update_reservoir(
        &mut src,
        PathSample {
            radiance: [1.2, 0.8, 0.6],
            target_pdf: 0.7,
            source_pdf: 0.5,
            sample_id: 1,
        },
        &mut rng,
    );
    let decision = splat_reservoir_layered(
        &splat_cfg,
        &mut dst,
        &src,
        2.0,
        2.02,
        [0.0, 0.0, 1.0],
        [0.04, 0.0, 0.999],
        &mut rng,
    )
    .expect("showcase reservoir splat must succeed");

    NeuralFrontierReport {
        dvsm_sample,
        dvsm_kv_cache_bytes: mlp.kv_cache_bytes(),
        dvsm_flops_per_ray: mlp.flops_per_ray(),
        diffusion_manifest_digest: manifest.manifest_digest,
        diffusion_channel_count: manifest.inverse_plan.channels.len(),
        diffusion_relight_pass_count: manifest.relight_passes.len(),
        lss_segment_count: lss_segments.len(),
        lss_hit_detected,
        coop_vec_brdf_rgb,
        coop_vec_tile_width: brdf.tile_width,
        reservoir_layer: decision.layer,
        reservoir_disoccluded: decision.disoccluded,
    }
}

#[cfg(test)]
mod tests {
    use ef_cloth_hair_sim::SimError;
    use ef_render_pathtrace::Aabb;

    use super::*;

    fn sample_strand(node_count: usize) -> HairStrand {
        let nodes = (0..node_count)
            .map(|i| HairNode {
                pos: [0.0, 1.6 - i as f32 * 0.05, i as f32 * 0.01],
                prev_pos: [0.0, 1.6 - i as f32 * 0.05, i as f32 * 0.01],
                orientation_quat: [0.0, 0.0, 0.0, 1.0],
                inv_mass: if i == 0 { 0.0 } else { 1.0 },
            })
            .collect();
        HairStrand {
            support: HairSupportZone::Head,
            segment_length: 0.05,
            stretch_compliance: 0.0,
            bend_compliance: 0.001,
            nodes,
        }
    }

    #[test]
    fn dvsm_rejects_nonzero_kv_cache() {
        let cfg = DvsmFastWeightConfig {
            kv_cache_bytes: 16,
            ..DvsmFastWeightConfig::default()
        };
        let err = BakedFastWeightMlp::bake_deterministic("scene", cfg, 7)
            .expect_err("non-zero kv cache must fail");
        assert_eq!(err, FrontierError::KvCacheForbidden { observed_bytes: 16 });
    }

    #[test]
    fn dvsm_rejects_invalid_dimensions_and_non_finite_radiance() {
        let zero_hidden = DvsmFastWeightConfig {
            hidden_dim: 0,
            ..DvsmFastWeightConfig::default()
        };
        assert!(zero_hidden.validate().is_err());

        let too_wide = DvsmFastWeightConfig {
            hidden_dim: DVSM_MAX_HIDDEN_DIM + 1,
            ..DvsmFastWeightConfig::default()
        };
        assert!(too_wide.validate().is_err());

        let too_deep = DvsmFastWeightConfig {
            layer_count: DVSM_MAX_LAYERS + 1,
            ..DvsmFastWeightConfig::default()
        };
        assert!(too_deep.validate().is_err());

        let nan_rad = DvsmFastWeightConfig {
            max_radiance: f32::NAN,
            ..DvsmFastWeightConfig::default()
        };
        assert!(nan_rad.validate().is_err());
    }

    #[test]
    fn dvsm_eval_is_bounded_finite_and_o1_deterministic() {
        let cfg = DvsmFastWeightConfig {
            hidden_dim: 16,
            layer_count: 3,
            kv_cache_bytes: 0,
            max_radiance: 2.5,
        };
        let mlp = BakedFastWeightMlp::bake_deterministic("backdrop_xianzhou", cfg, 42)
            .expect("bake must succeed");
        assert_eq!(mlp.kv_cache_bytes(), 0);
        let flops = mlp.flops_per_ray();
        assert!(flops > 0);

        let a = evaluate_dvsm_view(&mlp, [1.0, 2.0, -3.0], [0.0, 0.2, 0.98])
            .expect("eval a must succeed");
        // Evaluate many intermediate rays; output and cost must remain identical for ray a.
        for i in 0..32 {
            let s = evaluate_dvsm_view(
                &mlp,
                [i as f32 * 0.2, -1.0, 2.0],
                [0.1, (i as f32 * 0.03).sin(), 1.0],
            )
            .expect("intermediate eval must succeed");
            assert_eq!(s.kv_cache_bytes, 0);
            assert_eq!(s.layers_evaluated, cfg.layer_count);
            assert!(s.density.is_finite() && (0.0..=1.0).contains(&s.density));
            assert!(
                s.rgb
                    .iter()
                    .all(|c| c.is_finite() && (0.0..=cfg.max_radiance).contains(c))
            );
        }
        let b = evaluate_dvsm_view(&mlp, [1.0, 2.0, -3.0], [0.0, 0.2, 0.98])
            .expect("eval b must succeed");
        assert_eq!(a, b);
        assert_eq!(mlp.flops_per_ray(), flops);
    }

    #[test]
    fn dvsm_rejects_non_finite_or_zero_rays() {
        let mlp =
            BakedFastWeightMlp::bake_deterministic("diorama", DvsmFastWeightConfig::default(), 11)
                .expect("bake must succeed");
        assert!(evaluate_dvsm_view(&mlp, [f32::INFINITY, 0.0, 0.0], [0.0, 0.0, 1.0]).is_err());
        assert!(evaluate_dvsm_view(&mlp, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0]).is_err());
    }

    #[test]
    fn diffusion_manifest_validates_all_channels_and_presets() {
        let manifest = DiffusionRelightManifest::build_manifest(
            "card_firefly",
            256,
            358,
            &ForwardRelightPreset::ALL,
            16,
            99,
        )
        .expect("manifest must validate");
        assert_eq!(manifest.schema_version, DIFFUSION_MANIFEST_SCHEMA_VERSION);
        assert_eq!(manifest.inverse_plan.channels.len(), 5);
        assert_eq!(manifest.relight_passes.len(), 4);
        assert!(
            manifest
                .inverse_plan
                .channels
                .contains(&GbufferChannelKind::Albedo)
        );
        assert!(
            manifest
                .inverse_plan
                .channels
                .contains(&GbufferChannelKind::Normal)
        );
        assert!(
            manifest
                .inverse_plan
                .channels
                .contains(&GbufferChannelKind::Roughness)
        );
        assert!(
            manifest
                .inverse_plan
                .channels
                .contains(&GbufferChannelKind::Metallic)
        );
        assert!(
            manifest
                .inverse_plan
                .channels
                .contains(&GbufferChannelKind::Depth)
        );
        assert!(!GbufferChannelKind::Albedo.is_linear());
        assert!(GbufferChannelKind::Depth.is_linear());

        let repeat = DiffusionRelightManifest::build_manifest(
            "card_firefly",
            256,
            358,
            &ForwardRelightPreset::ALL,
            16,
            99,
        )
        .expect("repeat manifest must validate");
        assert_eq!(manifest, repeat);
    }

    #[test]
    fn diffusion_manifest_rejects_missing_duplicate_channels_and_empty_presets() {
        let mut manifest = DiffusionRelightManifest::build_manifest(
            "boss_cocolia",
            128,
            128,
            &[ForwardRelightPreset::BelobogTwilight],
            8,
            5,
        )
        .expect("baseline manifest must validate");

        manifest.inverse_plan.channels.pop();
        assert!(manifest.validate().is_err());

        manifest
            .inverse_plan
            .channels
            .push(GbufferChannelKind::Albedo);
        assert!(manifest.validate().is_err());

        assert!(
            DiffusionRelightManifest::build_manifest("boss_cocolia", 128, 128, &[], 8, 5).is_err()
        );
    }

    #[test]
    fn diffusion_manifest_bridges_asset_baker_key_art_bundle() {
        let bundle = ef_asset_baker::KeyArtLayerBundle {
            albedo_png: vec![1, 2, 3, 4],
            roughness_png: vec![5, 6, 7],
            metallic_png: vec![8, 9],
            craft_plans: Vec::new(),
        };
        let manifest = DiffusionRelightManifest::from_key_art_bundle(
            "pen_key_art",
            64,
            90,
            &bundle,
            &[
                ForwardRelightPreset::PenaconyNeon,
                ForwardRelightPreset::BossPhaseEnrage,
            ],
            12,
            1234,
        )
        .expect("bundle manifest must validate");
        assert_eq!(manifest.inverse_plan.key_art_albedo_bytes, 4);
        assert_eq!(manifest.inverse_plan.key_art_roughness_bytes, 3);
        assert_eq!(manifest.inverse_plan.key_art_metallic_bytes, 2);
        assert_ne!(manifest.inverse_plan.key_art_digest, 0);
        assert_eq!(manifest.relight_passes.len(), 2);
    }

    #[test]
    fn lss_aabb_bounds_tapered_segment_exactly() {
        let seg = LssSegment {
            p0: [0.0, 1.0, 0.0],
            r0: 0.25,
            p1: [1.0, 1.5, -0.5],
            r1: 0.05,
            strand_id: 7,
        };
        let aabb: Aabb = seg.aabb().expect("aabb must succeed");
        assert_eq!(aabb.min, Vec3::new(-0.25, 0.75, -0.55));
        assert_eq!(aabb.max, Vec3::new(1.05, 1.55, 0.25));
    }

    #[test]
    fn lss_ray_intersection_hits_frustum_endcaps_and_misses_cleanly() {
        let seg = LssSegment {
            p0: [0.0, 0.0, 0.0],
            r0: 0.30,
            p1: [0.0, 1.0, 0.0],
            r1: 0.10,
            strand_id: 42,
        };

        // Frustum mid-height hit (radius at y=0.5 is ~0.20).
        let mid_ray = Ray::new(
            Vec3::new(0.0, 0.5, -2.0),
            Vec3::new(0.0, 0.0, 1.0),
            0.001,
            10.0,
        );
        let hit = intersect_ray_lss(&seg, &mid_ray)
            .expect("intersect must succeed")
            .expect("mid ray must hit LSS frustum");
        assert_eq!(hit.strand_id, 42);
        assert!(hit.t > 1.7 && hit.t < 1.9);
        assert!(hit.param_s > 0.3 && hit.param_s < 0.7);
        assert!(hit.normal[2] < -0.9);

        // Lower endcap hit from below.
        let cap_ray = Ray::new(
            Vec3::new(0.0, -2.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0.001,
            10.0,
        );
        let cap_hit = intersect_ray_lss(&seg, &cap_ray)
            .expect("intersect must succeed")
            .expect("cap ray must hit bottom endcap");
        assert!((cap_hit.t - 1.7).abs() < 1.0e-3);
        assert!((cap_hit.normal[1] + 1.0).abs() < 1.0e-3);

        // Clean miss far to the side.
        let miss_ray = Ray::new(
            Vec3::new(2.0, 0.5, -2.0),
            Vec3::new(0.0, 0.0, 1.0),
            0.001,
            10.0,
        );
        assert_eq!(
            intersect_ray_lss(&seg, &miss_ray).expect("intersect must succeed"),
            None
        );
    }

    #[test]
    fn lss_hair_budget_builder_enforces_cap_and_tapers_radii() {
        let strands = [sample_strand(4), sample_strand(3)];
        let ok_budget = SimulationArenaBudget {
            max_hair_nodes: 7,
            ..SimulationArenaBudget::default()
        };
        let segs = build_lss_from_cloth_hair_budget(&ok_budget, &strands, 0.02, 0.005)
            .expect("exact budget must pass");
        assert_eq!(segs.len(), 5);
        assert!((segs[0].r0 - 0.02).abs() < 1.0e-6);
        assert!((segs[2].r1 - 0.005).abs() < 1.0e-6);
        assert_eq!(segs[3].strand_id, 1);

        let tight_budget = SimulationArenaBudget {
            max_hair_nodes: 6,
            ..SimulationArenaBudget::default()
        };
        let err = build_lss_from_cloth_hair_budget(&tight_budget, &strands, 0.02, 0.005)
            .expect_err("over-budget hair must fail");
        assert!(matches!(
            err,
            FrontierError::Simulation(SimError::BudgetExceeded {
                resource: "hair_nodes",
                requested: 7,
                limit: 6,
            })
        ));
    }

    #[test]
    fn lss_hosiery_cords_derive_physical_radii() {
        let cords =
            build_lss_hosiery_cords(HosieryPreset::FishnetWide, [0.0, 0.0, 0.0], 0.4, 3, 50)
                .expect("hosiery cords must build");
        assert_eq!(cords.len(), 3);
        assert_eq!(cords[0].strand_id, 50);
        assert_eq!(cords[2].strand_id, 52);
        assert!(cords[0].r0 > 0.0);
        assert!(cords[1].p0[0] > cords[0].p0[0]);
    }

    #[test]
    fn coop_vec_brdf_stays_within_unit_rgb_across_all_materials() {
        for material in MaterialFibreKind::ALL {
            let mlp = CoopVecBrdfMlp::for_material(material);
            assert_eq!(mlp.tile_width, COOP_VEC_TILE_WIDTH);
            assert_eq!(mlp.input_dim, COOP_VEC_INPUT_DIM);
            assert!(mlp.hidden_dim.is_multiple_of(COOP_VEC_TILE_WIDTH));

            let rgb = mlp
                .evaluate(&CoopVecBrdfInput {
                    wo: [0.3, 0.1, 0.95],
                    wi: [-0.2, 0.4, 0.89],
                    stretch_area: 1.2,
                    denier: 30.0,
                })
                .expect("BRDF eval must succeed");
            assert!(rgb.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
        }
    }

    #[test]
    fn coop_vec_brdf_denier_and_stretch_monotonicity() {
        let mlp = CoopVecBrdfMlp::for_material(MaterialFibreKind::SheerNylon);
        let low_denier = mlp
            .evaluate(&CoopVecBrdfInput {
                wo: [0.1, 0.0, 0.99],
                wi: [0.2, 0.1, 0.97],
                stretch_area: 1.0,
                denier: 10.0,
            })
            .expect("low denier eval must succeed");
        let high_denier = mlp
            .evaluate(&CoopVecBrdfInput {
                wo: [0.1, 0.0, 0.99],
                wi: [0.2, 0.1, 0.97],
                stretch_area: 1.0,
                denier: 60.0,
            })
            .expect("high denier eval must succeed");
        for ch in 0..3 {
            assert!(high_denier[ch] > low_denier[ch]);
        }

        let stretched = mlp
            .evaluate(&CoopVecBrdfInput {
                wo: [0.1, 0.0, 0.99],
                wi: [0.2, 0.1, 0.97],
                stretch_area: 2.2,
                denier: 60.0,
            })
            .expect("stretched eval must succeed");
        for ch in 0..3 {
            assert!(stretched[ch] < high_denier[ch]);
        }
    }

    #[test]
    fn coop_vec_brdf_rejects_invalid_inputs() {
        let mlp = CoopVecBrdfMlp::from_hosiery_preset(HosieryPreset::Denier40SemiOpaque);
        assert!(
            mlp.evaluate(&CoopVecBrdfInput {
                wo: [0.0, 0.0, 1.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 0.0,
                denier: 40.0,
            })
            .is_err()
        );
        assert!(
            mlp.evaluate(&CoopVecBrdfInput {
                wo: [0.0, 0.0, 1.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 1.0,
                denier: -5.0,
            })
            .is_err()
        );
        assert!(
            mlp.evaluate(&CoopVecBrdfInput {
                wo: [0.0, 0.0, 0.0],
                wi: [0.0, 0.0, 1.0],
                stretch_area: 1.0,
                denier: 40.0,
            })
            .is_err()
        );
    }

    #[test]
    fn reservoir_splat_classifies_layers_and_gates_disocclusion() {
        let cfg = MultiLayerReservoirSplatConfig::default();

        // Foreground continuous surface merges.
        let mut rng = RngState::new(77);
        let mut dst = Reservoir::new();
        let mut src = Reservoir::new();
        update_reservoir(
            &mut src,
            PathSample {
                radiance: [1.0, 0.5, 0.25],
                target_pdf: 0.6,
                source_pdf: 0.5,
                sample_id: 9,
            },
            &mut rng,
        );
        let fg = splat_reservoir_layered(
            &cfg,
            &mut dst,
            &src,
            2.0,
            2.01,
            [0.0, 0.0, 1.0],
            [0.05, 0.0, 0.9987],
            &mut rng,
        )
        .expect("fg splat must succeed");
        assert_eq!(fg.layer, ReservoirLayerKind::Foreground);
        assert!(!fg.disoccluded);
        assert!(fg.temporal_weight_scale > 0.0);
        assert_eq!(dst.sample_count, 1);

        // Background disocclusion refuses temporal merge.
        let mut dst_bg = Reservoir::new();
        let bg = splat_reservoir_layered(
            &cfg,
            &mut dst_bg,
            &src,
            10.0,
            2.0,
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            &mut rng,
        )
        .expect("bg splat must succeed");
        assert_eq!(bg.layer, ReservoirLayerKind::Background);
        assert!(bg.disoccluded);
        assert_eq!(bg.temporal_weight_scale, 0.0);
        assert_eq!(dst_bg.sample_count, 0);

        // Midground normal flip triggers disocclusion.
        let mid = classify_reservoir_splat(&cfg, 2.0, 2.4, [0.0, 0.0, 1.0], [0.0, 1.0, 0.0])
            .expect("mid classify must succeed");
        assert_eq!(mid.layer, ReservoirLayerKind::Midground);
        assert!(mid.disoccluded);
    }

    #[test]
    fn showcase_is_deterministic_and_serde_roundtrips() {
        let first = run_neural_frontier_showcase();
        let second = run_neural_frontier_showcase();
        assert_eq!(first, second);
        assert_eq!(first.dvsm_kv_cache_bytes, 0);
        assert_eq!(first.diffusion_channel_count, 5);
        assert_eq!(first.diffusion_relight_pass_count, 4);
        assert!(first.lss_segment_count >= 6);
        assert!(first.lss_hit_detected);
        assert_eq!(first.coop_vec_tile_width, 8);
        assert!(!first.reservoir_disoccluded);

        let json = serde_json::to_string(&first).expect("serialize showcase report");
        let decoded: NeuralFrontierReport =
            serde_json::from_str(&json).expect("deserialize showcase report");
        assert_eq!(first, decoded);
    }

    #[test]
    fn lss_rejects_invalid_radii_and_degenerate_rays() {
        let bad_seg = LssSegment {
            p0: [0.0, 0.0, 0.0],
            r0: -0.1,
            p1: [0.0, 1.0, 0.0],
            r1: 0.1,
            strand_id: 1,
        };
        assert!(bad_seg.aabb().is_err());

        let ok_seg = LssSegment {
            p0: [0.0, 0.0, 0.0],
            r0: 0.1,
            p1: [0.0, 1.0, 0.0],
            r1: 0.1,
            strand_id: 2,
        };
        let zero_ray = Ray::new(Vec3::ZERO, Vec3::ZERO, 0.0, 5.0);
        assert!(intersect_ray_lss(&ok_seg, &zero_ray).is_err());

        let nan_ray = Ray::new(
            Vec3::new(f32::NAN, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            0.0,
            5.0,
        );
        assert!(intersect_ray_lss(&ok_seg, &nan_ray).is_err());
    }

    #[test]
    fn reservoir_splat_config_rejects_inverted_thresholds() {
        let inverted = MultiLayerReservoirSplatConfig {
            foreground_depth_threshold: 0.5,
            background_depth_threshold: 0.2,
            ..MultiLayerReservoirSplatConfig::default()
        };
        assert!(inverted.validate().is_err());

        let bad_layers = MultiLayerReservoirSplatConfig {
            max_layers: 1,
            ..MultiLayerReservoirSplatConfig::default()
        };
        assert!(bad_layers.validate().is_err());

        let bad_cos = MultiLayerReservoirSplatConfig {
            normal_disocclusion_cos: 1.5,
            ..MultiLayerReservoirSplatConfig::default()
        };
        assert!(bad_cos.validate().is_err());
    }

    #[test]
    fn all_primary_structs_serde_roundtrip() {
        let mlp = BakedFastWeightMlp::bake_deterministic(
            "serde_scene",
            DvsmFastWeightConfig::default(),
            31,
        )
        .expect("bake must succeed");
        let mlp_rt: BakedFastWeightMlp =
            serde_json::from_str(&serde_json::to_string(&mlp).expect("ser mlp")).expect("de mlp");
        assert_eq!(mlp, mlp_rt);

        let manifest = DiffusionRelightManifest::build_manifest(
            "serde_card",
            128,
            179,
            &ForwardRelightPreset::ALL,
            10,
            17,
        )
        .expect("manifest must validate");
        let manifest_rt: DiffusionRelightManifest =
            serde_json::from_str(&serde_json::to_string(&manifest).expect("ser manifest"))
                .expect("de manifest");
        assert_eq!(manifest, manifest_rt);

        let seg = LssSegment {
            p0: [0.0, 0.0, 0.0],
            r0: 0.1,
            p1: [0.0, 0.5, 0.0],
            r1: 0.05,
            strand_id: 3,
        };
        let seg_rt: LssSegment =
            serde_json::from_str(&serde_json::to_string(&seg).expect("ser seg")).expect("de seg");
        assert_eq!(seg, seg_rt);

        let brdf = CoopVecBrdfMlp::for_material(MaterialFibreKind::MetallicFoil);
        let brdf_rt: CoopVecBrdfMlp =
            serde_json::from_str(&serde_json::to_string(&brdf).expect("ser brdf"))
                .expect("de brdf");
        assert_eq!(brdf, brdf_rt);
    }
}
