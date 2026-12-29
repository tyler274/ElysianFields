//! G142 integration QA tests for `ef-solari-lighting` covering dual-TLAS arena
//! alignment & swap/retire, 48-byte unified reservoir policy, DLSS-RR v4.5 vs
//! Unified ReSTIR defaults, `allow_spatial_radius_halving` hard ban, expanded
//! metal/dielectric/foil/hosiery PSR guide-buffer checks, and showcase digest
//! determinism.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::{
    DEFAULT_MANY_LIGHT_THRESHOLD, DualTlasArena, MAX_EXPOSURE_EV_MILLI, MIN_EXPOSURE_EV_MILLI,
    PsrMaterialClass, RayRoutingAction, SOLARI_DLSS5_RESERVOIR_BYTES, SolariDlss5FallbackMode,
    SolariDlss5PolicyConfig, SolariDlss5PolicyError, SolariError, SolariRestirPolicy,
    TLAS_ALIGNMENT_BYTES, UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES, UPSTREAM_UNIFIED_RESERVOIR_BYTES,
    canonical_psr_catalog, policy_for_platform, route_dielectric_material,
    route_holographic_card_foil, route_hosiery_material, route_metal_material,
    run_solari_lighting_showcase, select_solari_fallback_mode_pure,
    specular_lobe_sampling_probability, validate_dlss5_policy_scalars_pure, validate_guide_buffer,
    validate_policy, validate_semantic_class_id, validate_solari_dlss5_policy,
};

#[test]
fn restir_defaults_reservoir_48b_and_spatial_radius_halving_hard_ban() {
    assert_eq!(UPSTREAM_UNIFIED_RESERVOIR_BYTES, 48);
    assert_eq!(SOLARI_DLSS5_RESERVOIR_BYTES, 48);
    assert_eq!(UPSTREAM_TLAS_INSTANCE_ENTRY_BYTES, 64);

    // Default DLSS-RR v4.5 keeps ReSTIR off below threshold; opt-in at/above threshold.
    let off = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 8);
    assert_eq!(off.restir_policy, SolariRestirPolicy::OffWithDlssRr45);
    assert_eq!(off.unified_reservoir_bytes, 0);
    assert!(!off.allow_spatial_radius_halving);
    assert!(validate_policy(&off).is_ok());

    let opt_in = policy_for_platform(
        PlatformRenderTarget::DesktopHardwareRt,
        true,
        DEFAULT_MANY_LIGHT_THRESHOLD,
    );
    assert_eq!(opt_in.restir_policy, SolariRestirPolicy::UnifiedOptIn);
    assert_eq!(opt_in.unified_reservoir_bytes, 48);
    assert!(validate_policy(&opt_in).is_ok());

    // Hard ban on spatial radius halving in both base and DLSS 5 policy validators.
    let mut halved = opt_in.clone();
    halved.allow_spatial_radius_halving = true;
    assert_eq!(
        validate_policy(&halved),
        Err(SolariError::SpatialRadiusHalvingBanned)
    );

    let dlss5_ok = SolariDlss5PolicyConfig {
        base_policy: opt_in,
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: 48,
        exposure_ev_milli: 0,
        style_lock_bps: 8_500,
        semantic_class_mask: 0xff,
    };
    assert!(validate_solari_dlss5_policy(&dlss5_ok).is_ok());
    assert!(validate_dlss5_policy_scalars_pure(false, 48, 8_500, 0));
    assert!(!validate_dlss5_policy_scalars_pure(true, 48, 8_500, 0));
    assert!(!validate_dlss5_policy_scalars_pure(false, 32, 8_500, 0));
    assert!(!validate_dlss5_policy_scalars_pure(false, 48, 10_001, 0));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        48,
        5_000,
        MIN_EXPOSURE_EV_MILLI - 1
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        48,
        5_000,
        MAX_EXPOSURE_EV_MILLI + 1
    ));

    assert_eq!(
        validate_solari_dlss5_policy(&SolariDlss5PolicyConfig {
            allow_spatial_radius_halving: true,
            ..dlss5_ok.clone()
        }),
        Err(SolariDlss5PolicyError::SpatialRadiusHalvingBanned)
    );
    assert!(matches!(
        validate_solari_dlss5_policy(&SolariDlss5PolicyConfig {
            unified_reservoir_bytes: 64,
            ..dlss5_ok
        }),
        Err(SolariDlss5PolicyError::InvalidReservoirStride {
            actual: 64,
            expected: 48
        })
    ));

    assert_eq!(
        select_solari_fallback_mode_pure(true, true),
        SolariDlss5FallbackMode::NativePbrFallback
    );
    assert_eq!(
        select_solari_fallback_mode_pure(false, false),
        SolariDlss5FallbackMode::NativePbrFallback
    );
    assert_eq!(
        select_solari_fallback_mode_pure(false, true),
        SolariDlss5FallbackMode::NativeDlss5NeuralPt
    );
    for id in 0..=7 {
        assert!(validate_semantic_class_id(id).is_ok());
    }
    assert!(matches!(
        validate_semantic_class_id(8),
        Err(SolariDlss5PolicyError::SemanticClassOutOfRange { class_id: 8 })
    ));
}

#[test]
fn dual_tlas_alignment_disjoint_slots_and_zero_leak_soak() {
    let mut arena = DualTlasArena::new(128).expect("dual tlas");
    let f0 = arena.swap_frame(96).expect("f0");
    let f1 = arena.swap_frame(128).expect("f1");
    assert!(f0.swapped_cleanly && f0.zero_leak_verified && f0.conservation_verified);
    assert!(f1.swapped_cleanly && f1.zero_leak_verified && f1.conservation_verified);

    let cur = arena.current_slot().expect("cur slot");
    let prev = arena.previous_slot().expect("prev slot");
    assert_ne!(cur.handle.byte_offset, prev.handle.byte_offset);
    assert_eq!(cur.handle.byte_offset % TLAS_ALIGNMENT_BYTES, 0);
    assert_eq!(prev.handle.byte_offset % TLAS_ALIGNMENT_BYTES, 0);

    arena.retire_all().expect("retire");
    assert_eq!(arena.live_bytes(), 0);

    let soak = DualTlasArena::audit_soak(64, 30, 48).expect("soak");
    assert!(
        soak.zero_leak_verified
            && soak.conservation_verified
            && soak.high_water_ratio_bps <= 10_000
    );
}

#[test]
fn psr_metal_dielectric_foil_hosiery_and_specular_lobe_guards() {
    // Non-finite inputs fail closed on specular lobe probability & material routers.
    assert!(specular_lobe_sampling_probability(f32::NAN, 0.5, 0.2).is_err());
    assert!(specular_lobe_sampling_probability(0.2, -0.1, 0.2).is_err());
    assert!(specular_lobe_sampling_probability(0.2, 0.5, f32::INFINITY).is_err());

    let smooth_p = specular_lobe_sampling_probability(0.1, 0.9, 0.0).expect("smooth");
    let rough_p = specular_lobe_sampling_probability(0.1, 0.9, 1.0).expect("rough");
    assert!(
        smooth_p > rough_p && (0.0..=1.0).contains(&smooth_p) && (0.0..=1.0).contains(&rough_p)
    );

    let metal = route_metal_material(0.10).expect("metal");
    assert_eq!(metal.action, RayRoutingAction::PrimarySurfaceReplace);
    assert!(validate_guide_buffer(&metal.guide_buffer).is_ok());

    let dielectric = route_dielectric_material(0.15, 1.52).expect("dielectric");
    assert_eq!(dielectric.action, RayRoutingAction::DualLobeSplitPsr);
    assert!(validate_guide_buffer(&dielectric.guide_buffer).is_ok());

    let foil = route_holographic_card_foil(0.12, 1.62, 420.0).expect("foil");
    assert_eq!(foil.material_class, PsrMaterialClass::HolographicCardFoil);
    assert!(validate_guide_buffer(&foil.guide_buffer).is_ok());

    for preset in HosieryPreset::ALL {
        let rule = route_hosiery_material(preset, 0.72, 1.12).expect("hosiery rule");
        assert!(validate_guide_buffer(&rule.guide_buffer).is_ok());
    }
    assert!(route_hosiery_material(HosieryPreset::FishnetFine, f32::NAN, 1.0).is_err());
    assert!(route_hosiery_material(HosieryPreset::FishnetFine, 0.5, f32::INFINITY).is_err());
    assert!(route_holographic_card_foil(0.1, f32::NAN, 400.0).is_err());

    let catalog = canonical_psr_catalog().expect("catalog");
    assert_eq!(catalog.len(), 3 + HosieryPreset::ALL.len());

    // Showcase digest is strictly deterministic.
    let r1 = run_solari_lighting_showcase();
    let r2 = run_solari_lighting_showcase();
    assert!(r1.all_invariants_ok);
    assert_eq!(r1.report_digest, r2.report_digest);
}
