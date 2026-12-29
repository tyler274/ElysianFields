//! G144.69 QA audit suite for `ef-solari-lighting`:
//! - DLSS 5 policy bans spatial radius halving, bad reservoir stride, and out-of-range EV/BPS
//! - Mobile/WebGPU targets always select `NativePbrFallback`
//! - PSR guide buffer validation rejects non-finite or missing-depth inputs

#![forbid(unsafe_code)]

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::dlss5_neural_policy::{
    MAX_EXPOSURE_EV_MILLI, MIN_EXPOSURE_EV_MILLI, SOLARI_DLSS5_RESERVOIR_BYTES,
    SolariComputeCapability, SolariDlss5FallbackMode, SolariDlss5PolicyConfig,
    SolariDlss5PolicyError, resolve_solari_dlss5_mode, select_solari_fallback_mode_pure,
    validate_dlss5_policy_scalars_pure, validate_semantic_class_id,
};
use ef_solari_lighting::policy::policy_for_platform;
use ef_solari_lighting::psr_materials::{
    GuideBufferContract, canonical_psr_catalog, route_holographic_card_foil, validate_guide_buffer,
};

#[test]
fn solari_dlss5_policy_and_mobile_fallback_fail_closed() {
    assert!(validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        5_000,
        0
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        true,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        5_000,
        0
    ));
    assert!(!validate_dlss5_policy_scalars_pure(false, 16, 5_000, 0));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        10_001,
        0
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        5_000,
        MAX_EXPOSURE_EV_MILLI + 1
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        5_000,
        MIN_EXPOSURE_EV_MILLI - 1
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

    assert!(validate_semantic_class_id(0).is_ok());
    assert!(matches!(
        validate_semantic_class_id(8),
        Err(SolariDlss5PolicyError::SemanticClassOutOfRange { class_id: 8 })
    ));

    let cfg = SolariDlss5PolicyConfig {
        base_policy: policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 16),
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 2_500,
        semantic_class_mask: 0xff,
    };
    let mobile = resolve_solari_dlss5_mode(
        PlatformRenderTarget::BrowserWebGpuPbr,
        SolariComputeCapability::HardwareRtAndNeuralCompute,
        &cfg,
    )
    .expect("webgpu fallback ok");
    assert_eq!(mobile, SolariDlss5FallbackMode::NativePbrFallback);
}

#[test]
fn psr_catalog_and_guide_buffer_validation_reject_non_finite_values() {
    let catalog = canonical_psr_catalog().expect("canonical psr catalog");
    assert!(!catalog.is_empty());

    assert!(route_holographic_card_foil(f32::NAN, 1.5, 300.0).is_err());

    let no_depth = GuideBufferContract {
        has_depth: false,
        regular_non_specular_motion_vectors: true,
        roughness: 0.5,
        metallic: 0.0,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior: 1.5,
        thin_film_thickness_nm: 0.0,
        anisotropy: 0.0,
        sheen_strength: 0.0,
        normal_offset_strength: 0.0,
    };
    assert!(validate_guide_buffer(&no_depth).is_err());
}
