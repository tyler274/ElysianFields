#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-solari-lighting`:
//! dual-TLAS swap/retire conservation, 48-byte compact reservoir policy,
//! PSR guide-buffer and hosiery/foil routing, envmap CDF `f32::MAX` overflow
//! rejection, VRPT conservation, and planetary preset validation.

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::{
    DualTlasArena, EnvMapCdf2D, PlanetaryArena, PlanetaryDestination, PsrMaterialClass,
    RayRoutingAction, SOLARI_DLSS5_RESERVOIR_BYTES, SolariComputeCapability,
    SolariDlss5FallbackMode, SolariDlss5PolicyConfig, SolariError, SolariRestirPolicy,
    UPSTREAM_UNIFIED_RESERVOIR_BYTES, VrptTileInput, all_destination_solari_presets,
    allocate_vrpt_ray_budget, apply_reduced_motion_calm_lock, canonical_psr_catalog,
    planetary_lighting_preset, policy_for_platform, primary_vertex_eligible_for_restir,
    resolve_solari_dlss5_mode, route_destination_sheen_psr, route_dielectric_material,
    route_holographic_card_foil, route_hosiery_material, route_metal_material,
    run_solari_lighting_showcase, specular_lobe_sampling_probability,
    validate_destination_solari_preset, validate_policy,
};

#[test]
fn dual_tlas_swap_soak_and_capacity_overflow_invariants() {
    let mut arena = DualTlasArena::new(64).expect("arena creation");
    let first = arena.swap_frame(64).expect("frame 0");
    let second = arena.swap_frame(48).expect("frame 1");
    assert!(first.swapped_cleanly && first.zero_leak_verified && first.conservation_verified);
    assert!(second.swapped_cleanly && second.zero_leak_verified && second.conservation_verified);
    assert_ne!(
        arena.current_slot().expect("cur").handle.byte_offset,
        arena.previous_slot().expect("prev").handle.byte_offset
    );
    assert!(matches!(
        arena.swap_frame(u32::MAX),
        Err(SolariError::TlasCapacityExceeded { .. })
    ));
    arena.retire_all().expect("clean retire");
    assert_eq!(arena.live_bytes(), 0);

    let soak = DualTlasArena::audit_soak(128, 90, 96).expect("soak");
    assert!(soak.swapped_cleanly && soak.zero_leak_verified && soak.conservation_verified);
    assert!(soak.high_water_ratio_bps <= 10_000);
}

#[test]
fn compact_reservoir_policy_and_extreme_specular_inputs() {
    let unified = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 64);
    assert_eq!(unified.restir_policy, SolariRestirPolicy::UnifiedOptIn);
    assert_eq!(
        unified.unified_reservoir_bytes,
        UPSTREAM_UNIFIED_RESERVOIR_BYTES
    );
    assert_eq!(SOLARI_DLSS5_RESERVOIR_BYTES, 48);
    assert!(validate_policy(&unified).is_ok());

    let mut bad_stride = unified.clone();
    bad_stride.unified_reservoir_bytes = u64::MAX;
    assert!(validate_policy(&bad_stride).is_err());

    let mut halved = unified.clone();
    halved.allow_spatial_radius_halving = true;
    assert_eq!(
        validate_policy(&halved),
        Err(SolariError::SpatialRadiusHalvingBanned)
    );

    assert!(primary_vertex_eligible_for_restir(-0.01, &unified).is_err());
    assert!(primary_vertex_eligible_for_restir(f32::NAN, &unified).is_err());
    assert!(primary_vertex_eligible_for_restir(1.01, &unified).is_err());

    let zero_prob = specular_lobe_sampling_probability(0.0, 0.0, 0.0).expect("zero denom");
    assert!(zero_prob.is_finite() && (0.0..=1.0).contains(&zero_prob));
    let huge_prob = specular_lobe_sampling_probability(1.0e25, 1.0e25, 0.5).expect("huge finite");
    assert!(huge_prob.is_finite() && (0.0..=1.0).contains(&huge_prob));
    assert!(specular_lobe_sampling_probability(-1.0, 1.0, 0.2).is_err());
    assert!(specular_lobe_sampling_probability(1.0, -1.0, 0.2).is_err());
    assert!(specular_lobe_sampling_probability(1.0, 1.0, f32::INFINITY).is_err());

    let dlss_cfg = SolariDlss5PolicyConfig {
        base_policy: unified,
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 7_500,
        semantic_class_mask: 0xff,
    };
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &dlss_cfg
        ),
        Ok(SolariDlss5FallbackMode::NativeDlss5NeuralPt)
    );
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::MobileHybridRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &dlss_cfg
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );
}

#[test]
fn psr_routing_rejects_negative_and_non_finite_parameters() {
    assert!(route_metal_material(-0.1).is_err());
    assert!(route_metal_material(f32::INFINITY).is_err());
    assert!(route_dielectric_material(0.2, 0.99).is_err());
    assert!(route_dielectric_material(0.2, -1.5).is_err());
    assert!(route_holographic_card_foil(0.1, 1.5, -10.0).is_err());
    assert!(route_holographic_card_foil(0.1, 1.0e25, f32::NAN).is_err());
    assert!(route_hosiery_material(HosieryPreset::Denier5UltraSheer, -0.1, 1.0).is_err());
    assert!(route_hosiery_material(HosieryPreset::Denier5UltraSheer, 0.5, 0.0).is_err());

    let extreme_stretch =
        route_hosiery_material(HosieryPreset::FishnetFine, 0.72, 1.0e25).expect("extreme stretch");
    assert_eq!(
        extreme_stretch.material_class,
        PsrMaterialClass::RefractiveFishnetHosiery
    );
    assert_eq!(extreme_stretch.action, RayRoutingAction::RefractiveContinue);
    assert!(extreme_stretch.guide_buffer.transmission.is_finite());
    assert!((0.0..=1.0).contains(&extreme_stretch.guide_buffer.transmission));
    assert!((0.0..=1.0).contains(&extreme_stretch.guide_buffer.alpha_coverage));

    let catalog = canonical_psr_catalog().expect("psr catalog");
    assert_eq!(catalog.len(), 3 + HosieryPreset::ALL.len());
}

#[test]
fn envmap_cdf_rejects_f32_max_luminance_overflow_to_infinity() {
    let preset = planetary_lighting_preset(PlanetaryArena::JariloVI);
    let overflow_radiance = [f32::MAX; 4];
    let err = EnvMapCdf2D::build_from_radiance(
        PlanetaryArena::JariloVI,
        2,
        2,
        &overflow_radiance,
        &preset,
    )
    .expect_err("f32::MAX sum must not produce infinite total_luminance");
    assert!(matches!(err, SolariError::InvalidCdfInput(_)));

    let huge_but_safe = [1.0e25_f32; 4];
    let cdf =
        EnvMapCdf2D::build_from_radiance(PlanetaryArena::JariloVI, 2, 2, &huge_but_safe, &preset)
            .expect("1e25 radiance fits in f32");
    assert!(cdf.total_luminance.is_finite() && cdf.total_luminance > 0.0);
    let sum = cdf.verify_normalization(1.0e-4).expect("unit norm");
    assert!((sum - 1.0).abs() < 1.0e-4);
}

#[test]
fn vrpt_budget_and_planetary_destinations_hold_end_to_end_invariants() {
    let tiles = vec![
        VrptTileInput {
            tile_id: 1,
            variance: 1.0e25,
            silhouette_edge: true,
            material_class: PsrMaterialClass::RefractiveFishnetHosiery,
            cluster_light_count: u32::MAX,
            skinned_cluster_priority: 1.0e25,
        },
        VrptTileInput {
            tile_id: 2,
            variance: 0.0,
            silhouette_edge: false,
            material_class: PsrMaterialClass::Dielectric,
            cluster_light_count: 0,
            skinned_cluster_priority: 0.0,
        },
    ];
    let budget = allocate_vrpt_ray_budget(&tiles, 1_000, 16, 984, 4).expect("extreme vrpt");
    assert!(budget.exact_conservation_ok);
    assert_eq!(budget.total_allocated_rays, 1_000);
    assert!(budget.hero_to_smooth_ratio.is_finite() && budget.hero_to_smooth_ratio >= 1.0);
    assert!(
        budget
            .allocations
            .iter()
            .all(|a| a.priority_score.is_finite())
    );

    assert!(matches!(
        allocate_vrpt_ray_budget(&tiles, u64::MAX, 1, 100, 0),
        Err(SolariError::InvalidVrptBudget(_))
    ));

    let presets = all_destination_solari_presets();
    assert_eq!(presets.len(), PlanetaryDestination::ALL.len());
    for preset in presets {
        validate_destination_solari_preset(&preset).expect("valid preset");
        let calm = apply_reduced_motion_calm_lock(&preset);
        validate_destination_solari_preset(&calm).expect("valid calm preset");
        assert_eq!(calm.bounds.max_strobe_hz, 0.0);
        let rules = route_destination_sheen_psr(&calm).expect("psr rules");
        assert!(!rules.is_empty());
    }

    let report = run_solari_lighting_showcase();
    assert!(report.all_invariants_ok);
    assert_ne!(report.report_digest, 0);
}
