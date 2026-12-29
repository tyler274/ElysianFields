//! Focused audit and regression tests for `ef-solari-lighting`.

#![forbid(unsafe_code)]

use ef_solari_lighting::{
    DualTlasArena, EnvMapCdf2D, PlanetaryArena, PsrMaterialClass, SolariError, VrptTileInput,
    allocate_vrpt_ray_budget, specular_lobe_sampling_probability,
};

#[test]
fn envmap_cdf_rejects_zero_dims_and_length_mismatch_without_panicking() {
    let malformed = EnvMapCdf2D {
        arena: PlanetaryArena::HertaSpaceStation,
        width: 0,
        height: 0,
        marginal_cdf: Vec::new(),
        conditional_cdfs: Vec::new(),
        pdf_table: Vec::new(),
        total_luminance: 0.0,
        atmosphere_inner_radius_m: 1.0,
        atmosphere_outer_radius_m: 2.0,
        envmap_intensity: 1.0,
        key_illuminance_lux: 1.0,
        point_light_count: 0,
        rect_light_count: 0,
        spot_light_count: 0,
    };
    assert!(matches!(
        malformed.verify_normalization(1.0e-4),
        Err(SolariError::CdfNormalizationFailed(_))
    ));
    assert!(matches!(
        malformed.sample(0.5, 0.5),
        Err(SolariError::CdfNormalizationFailed(_))
    ));

    let mut overflow_dims = malformed;
    overflow_dims.width = usize::MAX;
    overflow_dims.height = 2;
    overflow_dims.marginal_cdf = vec![0.5, 1.0];
    assert!(matches!(
        overflow_dims.verify_normalization(1.0e-4),
        Err(SolariError::ArithmeticOverflow(_))
    ));
    assert!(matches!(
        overflow_dims.sample(0.5, 0.5),
        Err(SolariError::ArithmeticOverflow(_))
    ));
}

#[test]
fn specular_lobe_sampling_probability_avoids_f32_sum_overflow() {
    let prob = specular_lobe_sampling_probability(f32::MAX, f32::MAX, 1.0)
        .expect("finite extreme luminance succeeds");
    assert!((prob - 0.5).abs() < 1.0e-5, "expected ~0.5, got {prob}");

    assert!(specular_lobe_sampling_probability(f32::NAN, 1.0, 0.5).is_err());
    assert!(specular_lobe_sampling_probability(1.0, -0.1, 0.5).is_err());
}

#[test]
fn vrpt_budget_conserves_rays_under_extreme_finite_variance() {
    let tiles = vec![
        VrptTileInput {
            tile_id: 0,
            variance: f32::MAX,
            silhouette_edge: true,
            material_class: PsrMaterialClass::RefractiveFishnetHosiery,
            cluster_light_count: u32::MAX,
            skinned_cluster_priority: f32::MAX,
        },
        VrptTileInput {
            tile_id: 1,
            variance: f32::MAX,
            silhouette_edge: false,
            material_class: PsrMaterialClass::Dielectric,
            cluster_light_count: 1,
            skinned_cluster_priority: 0.0,
        },
        VrptTileInput {
            tile_id: 2,
            variance: 0.1,
            silhouette_edge: false,
            material_class: PsrMaterialClass::Metal,
            cluster_light_count: 4,
            skinned_cluster_priority: 0.5,
        },
    ];
    let budget = allocate_vrpt_ray_budget(&tiles, 120, 4, 100, 1)
        .expect("extreme finite inputs must not produce NaN/Inf");
    assert!(budget.exact_conservation_ok);
    assert_eq!(budget.total_allocated_rays, 120);
    assert!(budget.hero_to_smooth_ratio.is_finite());
    for a in &budget.allocations {
        assert!(a.priority_score.is_finite());
    }
}

#[test]
fn dual_tlas_arena_rejects_zero_and_retires_cleanly() {
    assert!(matches!(
        DualTlasArena::new(0),
        Err(SolariError::TlasCapacityExceeded { .. })
    ));
    let audit = DualTlasArena::audit_soak(64, 12, 32).expect("soak succeeds");
    assert!(audit.zero_leak_verified);
    assert!(audit.conservation_verified);
    assert!(audit.swapped_cleanly);
}
