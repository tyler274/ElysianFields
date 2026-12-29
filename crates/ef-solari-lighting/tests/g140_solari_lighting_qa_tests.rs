//! Integration QA for Solari 0.20 unified reservoir ABI contract, ReSTIR-off
//! DLSS-RR defaults, dielectric specular boost bounds, and extended
//! metal/dielectric/foil/hosiery PSR routing rules.

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::{
    DEFAULT_MANY_LIGHT_THRESHOLD, DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN, DIELECTRIC_SPECULAR_FLOOR,
    GuideBufferContract, PsrMaterialClass, RayRoutingAction, SOLARI_DLSS5_RESERVOIR_BYTES,
    SolariComputeCapability, SolariDlss5FallbackMode, SolariDlss5PolicyConfig,
    SolariDlss5PolicyError, SolariError, SolariRestirPolicy, UPSTREAM_UNIFIED_RESERVOIR_BYTES,
    canonical_psr_catalog, map_viewport_plan_to_solari, policy_for_platform,
    primary_vertex_eligible_for_restir, resolve_solari_dlss5_mode, route_dielectric_material,
    route_holographic_card_foil, route_hosiery_material, route_metal_material,
    specular_lobe_sampling_probability, validate_guide_buffer, validate_policy,
    validate_solari_dlss5_policy,
};

#[test]
fn reservoir_stride_and_dlss_rr_default_off_opt_in_unified_restir_hold() {
    // Both policy layers agree on the 48-byte compact unified reservoir ABI stride.
    assert_eq!(UPSTREAM_UNIFIED_RESERVOIR_BYTES, 48);
    assert_eq!(u64::from(SOLARI_DLSS5_RESERVOIR_BYTES), 48);

    // Desktop with DLSS-RR v4.5 below many-light threshold keeps ReSTIR off by default.
    let desktop_default = policy_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        true,
        DEFAULT_MANY_LIGHT_THRESHOLD - 1,
    );
    assert!(validate_policy(&desktop_default).is_ok());
    assert!(desktop_default.dlss_rr_45_active);
    assert_eq!(
        desktop_default.restir_policy,
        SolariRestirPolicy::OffWithDlssRr45
    );
    assert_eq!(desktop_default.unified_reservoir_bytes, 0);
    assert!(!desktop_default.allow_spatial_radius_halving);
    assert!(!primary_vertex_eligible_for_restir(0.5, &desktop_default).expect("eligibility"));

    // Opt-in Unified ReSTIR activates at/above the many-light threshold or without DLSS-RR.
    let desktop_many_lights = policy_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        true,
        DEFAULT_MANY_LIGHT_THRESHOLD,
    );
    assert!(validate_policy(&desktop_many_lights).is_ok());
    assert_eq!(
        desktop_many_lights.restir_policy,
        SolariRestirPolicy::UnifiedOptIn
    );
    assert_eq!(
        desktop_many_lights.unified_reservoir_bytes,
        UPSTREAM_UNIFIED_RESERVOIR_BYTES
    );
    assert!(!primary_vertex_eligible_for_restir(0.01, &desktop_many_lights).expect("below min"));
    assert!(
        primary_vertex_eligible_for_restir(
            DEFAULT_PRIMARY_VERTEX_ROUGHNESS_MIN,
            &desktop_many_lights
        )
        .expect("at min roughness")
    );

    let desktop_no_dlss = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 4);
    assert!(validate_policy(&desktop_no_dlss).is_ok());
    assert_eq!(
        desktop_no_dlss.restir_policy,
        SolariRestirPolicy::UnifiedOptIn
    );
    assert_eq!(desktop_no_dlss.unified_reservoir_bytes, 48);

    // Spatial radius halving and mismatched reservoir strides fail closed.
    let mut halved = desktop_many_lights.clone();
    halved.allow_spatial_radius_halving = true;
    assert_eq!(
        validate_policy(&halved),
        Err(SolariError::SpatialRadiusHalvingBanned)
    );

    let mut wrong_stride = desktop_many_lights.clone();
    wrong_stride.unified_reservoir_bytes = 32;
    assert!(matches!(
        validate_policy(&wrong_stride),
        Err(SolariError::InvalidPolicy(_))
    ));

    let mut nonzero_off = desktop_default.clone();
    nonzero_off.unified_reservoir_bytes = 48;
    assert!(matches!(
        validate_policy(&nonzero_off),
        Err(SolariError::InvalidPolicy(_))
    ));

    // DLSS 5 policy enforces 48-byte stride when neural passes are enabled.
    let dlss5_ok = SolariDlss5PolicyConfig {
        base_policy: desktop_default,
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 7_500,
        semantic_class_mask: 0xFF,
    };
    assert!(validate_solari_dlss5_policy(&dlss5_ok).is_ok());
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &dlss5_ok,
        ),
        Ok(SolariDlss5FallbackMode::NativeDlss5NeuralPt)
    );

    let mut dlss5_bad = dlss5_ok;
    dlss5_bad.unified_reservoir_bytes = 64;
    assert_eq!(
        validate_solari_dlss5_policy(&dlss5_bad),
        Err(SolariDlss5PolicyError::InvalidReservoirStride {
            actual: 64,
            expected: SOLARI_DLSS5_RESERVOIR_BYTES,
        })
    );

    // WebGPU keeps ReSTIR and dual-TLAS strictly disabled.
    let web = map_viewport_plan_to_solari(
        PlatformRenderTarget::BrowserWebGpuPbr,
        1280,
        720,
        4,
        true,
        128,
    )
    .expect("webgpu viewport mapping");
    assert_eq!(
        web.policy.restir_policy,
        SolariRestirPolicy::DisabledMobileWebGpu
    );
    assert_eq!(web.policy.unified_reservoir_bytes, 0);
    assert!(!web.policy.hooks.dual_tlas_enabled);
}

#[test]
fn dielectric_specular_boost_probability_is_bounded_and_converges() {
    // At zero roughness, probability is floored at DIELECTRIC_SPECULAR_FLOOR (0.5).
    let smooth = specular_lobe_sampling_probability(0.1, 0.9, 0.0).expect("smooth dielectric");
    assert!((smooth - DIELECTRIC_SPECULAR_FLOOR).abs() < 1e-6);

    // At roughness 1.0, probability converges cleanly to the energy ratio.
    let rough = specular_lobe_sampling_probability(0.2, 0.8, 1.0).expect("rough dielectric");
    assert!((rough - 0.2).abs() < 1e-6);

    // High specular luminance keeps probability above the floor without exceeding 1.0.
    let high_spec = specular_lobe_sampling_probability(10.0, 0.5, 0.0).expect("high spec");
    assert!(high_spec > DIELECTRIC_SPECULAR_FLOOR);
    assert!(high_spec <= 1.0);

    // Zero luminance stays finite and obeys floor at low roughness.
    let zero_lum = specular_lobe_sampling_probability(0.0, 0.0, 0.0).expect("zero lum");
    assert!((zero_lum - DIELECTRIC_SPECULAR_FLOOR).abs() < 1e-6);
    assert_eq!(
        specular_lobe_sampling_probability(0.0, 0.0, 1.0).expect("zero lum rough"),
        0.0
    );

    // Across a full grid of luminance and roughness, outputs stay in [0.0, 1.0].
    for spec in [0.0_f32, 0.05, 0.25, 1.0, 8.0] {
        for diff in [0.0_f32, 0.25, 1.0, 4.0] {
            for r in [0.0_f32, 0.2, 0.5, 0.8, 1.0] {
                let p = specular_lobe_sampling_probability(spec, diff, r).expect("bounded");
                assert!(p.is_finite() && (0.0..=1.0).contains(&p));
                let energy = if spec + diff > 0.0 {
                    spec / (spec + diff)
                } else {
                    0.0
                };
                assert!(p + 1e-6 >= energy);
            }
        }
    }

    // Invalid inputs fail closed.
    assert!(matches!(
        specular_lobe_sampling_probability(-0.1, 1.0, 0.5),
        Err(SolariError::NonFiniteOrOutOfRange(_))
    ));
    assert!(matches!(
        specular_lobe_sampling_probability(1.0, f32::NAN, 0.5),
        Err(SolariError::NonFiniteOrOutOfRange(_))
    ));
    assert!(matches!(
        specular_lobe_sampling_probability(1.0, 1.0, 1.2),
        Err(SolariError::NonFiniteOrOutOfRange(_))
    ));
}

#[test]
fn extended_psr_rules_cover_metal_dielectric_foil_and_hosiery() {
    // Metal PSR threshold at roughness <= 0.35.
    let smooth_metal = route_metal_material(0.2).expect("smooth metal");
    assert_eq!(smooth_metal.material_class, PsrMaterialClass::Metal);
    assert_eq!(smooth_metal.action, RayRoutingAction::PrimarySurfaceReplace);
    assert!(smooth_metal.allow_specular_psr);
    assert!(!smooth_metal.requires_any_hit_shader);

    let rough_metal = route_metal_material(0.6).expect("rough metal");
    assert_eq!(rough_metal.action, RayRoutingAction::DirectShadeNoPsr);
    assert!(!rough_metal.allow_specular_psr);

    // Dielectric PSR threshold at roughness <= 0.25.
    let smooth_dielectric = route_dielectric_material(0.15, 1.5).expect("smooth dielectric");
    assert_eq!(
        smooth_dielectric.material_class,
        PsrMaterialClass::Dielectric
    );
    assert_eq!(smooth_dielectric.action, RayRoutingAction::DualLobeSplitPsr);
    assert!(smooth_dielectric.allow_specular_psr);

    let rough_dielectric = route_dielectric_material(0.45, 1.5).expect("rough dielectric");
    assert_eq!(rough_dielectric.action, RayRoutingAction::DirectShadeNoPsr);
    assert!(!rough_dielectric.allow_specular_psr);

    // Holographic card foil uses thin-film dual-lobe split PSR.
    let foil = route_holographic_card_foil(0.18, 1.65, 380.0).expect("foil rule");
    assert_eq!(foil.material_class, PsrMaterialClass::HolographicCardFoil);
    assert_eq!(foil.action, RayRoutingAction::DualLobeSplitPsr);
    assert!(foil.vrpt_priority_weight > smooth_dielectric.vrpt_priority_weight);

    // Hosiery presets require any-hit shaders; open fishnets use refractive continuation.
    for preset in HosieryPreset::ALL {
        let rule = route_hosiery_material(preset, 0.75, 1.0).expect("hosiery rule");
        assert!(rule.requires_any_hit_shader);
        assert_eq!(rule.source_hosiery_preset, Some(preset));
        if matches!(
            preset,
            HosieryPreset::FishnetFine | HosieryPreset::FishnetWide | HosieryPreset::LaceGarterTrim
        ) {
            assert_eq!(
                rule.material_class,
                PsrMaterialClass::RefractiveFishnetHosiery
            );
            assert_eq!(rule.action, RayRoutingAction::RefractiveContinue);
        } else {
            assert_eq!(
                rule.material_class,
                PsrMaterialClass::AlphaMaskedSheerHosiery
            );
        }
    }

    let catalog = canonical_psr_catalog().expect("canonical catalog");
    assert!(catalog.len() >= HosieryPreset::ALL.len() + 3);

    // Missing depth or specular motion vectors fail guide-buffer validation.
    let bad_guide = GuideBufferContract {
        has_depth: false,
        ..smooth_metal.guide_buffer
    };
    assert!(matches!(
        validate_guide_buffer(&bad_guide),
        Err(SolariError::InvalidGuideBuffer(_))
    ));
}
