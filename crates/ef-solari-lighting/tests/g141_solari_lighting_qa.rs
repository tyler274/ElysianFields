//! G141.68 QA integration tests for `ef-solari-lighting`.
//!
//! Covers Bevy 0.20 Solari reservoir stride and spatial-radius-halving bans,
//! DI/GI/DLSS 5 policy fallback and exposure/style-lock bounds, PSR guide-buffer
//! validation on non-finite/out-of-range inputs, and deterministic showcase digests.

#![forbid(unsafe_code)]

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::{
    GuideBufferContract, MAX_EXPOSURE_EV_MILLI, MIN_EXPOSURE_EV_MILLI,
    SOLARI_DLSS5_RESERVOIR_BYTES, SolariComputeCapability, SolariDlss5FallbackMode,
    SolariDlss5PolicyConfig, SolariDlss5PolicyError, SolariError, SolariRestirPolicy,
    UPSTREAM_UNIFIED_RESERVOIR_BYTES, all_destination_solari_presets, canonical_psr_catalog,
    destination_solari_preset_digest, policy_for_platform, resolve_solari_dlss5_mode,
    run_solari_lighting_showcase, select_solari_fallback_mode_pure,
    validate_dlss5_policy_scalars_pure, validate_guide_buffer, validate_policy,
    validate_semantic_class_id, validate_solari_dlss5_policy,
};

fn base_dlss5_config() -> SolariDlss5PolicyConfig {
    let base_policy = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 128);
    SolariDlss5PolicyConfig {
        base_policy,
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 7_500,
        semantic_class_mask: 0xFF,
    }
}

#[test]
fn solari_policy_bans_spatial_radius_halving_and_enforces_reservoir_stride() {
    assert_eq!(UPSTREAM_UNIFIED_RESERVOIR_BYTES, 48);
    assert_eq!(SOLARI_DLSS5_RESERVOIR_BYTES, 48);

    let desktop_off = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 8);
    assert_eq!(
        desktop_off.restir_policy,
        SolariRestirPolicy::OffWithDlssRr45
    );
    assert_eq!(desktop_off.unified_reservoir_bytes, 0);
    validate_policy(&desktop_off).expect("desktop off policy valid");

    let desktop_many = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 128);
    assert_eq!(desktop_many.restir_policy, SolariRestirPolicy::UnifiedOptIn);
    assert_eq!(desktop_many.unified_reservoir_bytes, 48);
    validate_policy(&desktop_many).expect("desktop many-light policy valid");

    let mut bad_halving = desktop_many;
    bad_halving.allow_spatial_radius_halving = true;
    assert_eq!(
        validate_policy(&bad_halving),
        Err(SolariError::SpatialRadiusHalvingBanned)
    );
}

#[test]
fn dlss5_policy_enforces_exposure_style_lock_semantic_classes_and_fallback() {
    assert!(validate_dlss5_policy_scalars_pure(false, 48, 10_000, 0));
    assert!(!validate_dlss5_policy_scalars_pure(true, 48, 10_000, 0));
    assert!(!validate_dlss5_policy_scalars_pure(false, 32, 10_000, 0));
    assert!(!validate_dlss5_policy_scalars_pure(false, 48, 10_001, 0));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        48,
        5_000,
        MAX_EXPOSURE_EV_MILLI + 1
    ));

    for class_id in 0..=7u32 {
        assert_eq!(validate_semantic_class_id(class_id), Ok(()));
    }
    assert!(matches!(
        validate_semantic_class_id(8),
        Err(SolariDlss5PolicyError::SemanticClassOutOfRange { class_id: 8 })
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

    let cfg = base_dlss5_config();
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &cfg
        ),
        Ok(SolariDlss5FallbackMode::NativeDlss5NeuralPt)
    );
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::BrowserWebGpuPbr,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &cfg
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );

    let mut bad_stride = cfg.clone();
    bad_stride.unified_reservoir_bytes = 64;
    assert!(matches!(
        validate_solari_dlss5_policy(&bad_stride),
        Err(SolariDlss5PolicyError::InvalidReservoirStride {
            actual: 64,
            expected: 48,
        })
    ));

    let mut bad_exp = cfg.clone();
    bad_exp.exposure_ev_milli = MIN_EXPOSURE_EV_MILLI - 1;
    assert!(matches!(
        validate_solari_dlss5_policy(&bad_exp),
        Err(SolariDlss5PolicyError::ExposureOutOfRange { .. })
    ));

    let mut bad_lock = cfg;
    bad_lock.style_lock_bps = 10_001;
    assert!(matches!(
        validate_solari_dlss5_policy(&bad_lock),
        Err(SolariDlss5PolicyError::StyleLockOutOfBounds { .. })
    ));
}

#[test]
fn psr_catalog_and_guide_buffer_reject_non_finite_or_missing_channels() {
    let catalog = canonical_psr_catalog().expect("canonical PSR catalog");
    assert!(!catalog.is_empty());
    for rule in &catalog {
        validate_guide_buffer(&rule.guide_buffer).expect("canonical PSR guide buffer valid");
        assert!(rule.vrpt_priority_weight.is_finite() && rule.vrpt_priority_weight > 0.0);
    }

    let valid = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness: 0.4,
        metallic: 0.2,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior: 1.5,
        thin_film_thickness_nm: 250.0,
        anisotropy: 0.1,
        sheen_strength: 0.0,
        normal_offset_strength: 0.0,
    };
    validate_guide_buffer(&valid).expect("valid guide buffer");

    let mut no_depth = valid.clone();
    no_depth.has_depth = false;
    assert!(matches!(
        validate_guide_buffer(&no_depth),
        Err(SolariError::InvalidGuideBuffer(_))
    ));

    let mut nan_rough = valid;
    nan_rough.roughness = f32::NAN;
    assert!(validate_guide_buffer(&nan_rough).is_err());
}

#[test]
fn showcase_and_destination_preset_digests_are_deterministic() {
    let rep_a = run_solari_lighting_showcase();
    let rep_b = run_solari_lighting_showcase();
    assert!(rep_a.all_invariants_ok);
    assert_eq!(rep_a.report_digest, rep_b.report_digest);
    assert_eq!(rep_a, rep_b);

    let presets = all_destination_solari_presets();
    assert!(!presets.is_empty());
    for preset in presets {
        let d1 = destination_solari_preset_digest(&preset);
        let d2 = destination_solari_preset_digest(&preset);
        assert_eq!(d1, d2);
        assert_ne!(d1, 0);
    }
}
