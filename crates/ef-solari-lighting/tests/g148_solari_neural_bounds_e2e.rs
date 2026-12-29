//! Clean-room E2E tests for Solari lighting / DLSS 5 neural upscaler bounds,
//! exposure clamping, PSR guide buffer validation, and zero-panic non-RT fallback.

#![forbid(unsafe_code)]

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::dlss5_neural_policy::{
    MAX_EXPOSURE_EV_MILLI, MIN_EXPOSURE_EV_MILLI, SOLARI_DLSS5_RESERVOIR_BYTES,
    SolariComputeCapability, SolariDlss5FallbackMode, SolariDlss5PolicyConfig,
    resolve_solari_dlss5_mode, select_solari_fallback_mode_pure,
    validate_dlss5_policy_scalars_pure,
};
use ef_solari_lighting::policy::policy_for_platform;
use ef_solari_lighting::psr_materials::{
    GuideBufferContract, canonical_psr_catalog, route_holographic_card_foil, validate_guide_buffer,
};

#[test]
fn g148_solari_policy_exposure_bounds_and_non_rt_fallback() {
    // Valid baseline configuration.
    assert!(validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        0
    ));
    // Exposure EV limits strictly enforced.
    assert!(validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        MAX_EXPOSURE_EV_MILLI
    ));
    assert!(validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        MIN_EXPOSURE_EV_MILLI
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        MAX_EXPOSURE_EV_MILLI + 1
    ));
    assert!(!validate_dlss5_policy_scalars_pure(
        false,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        MIN_EXPOSURE_EV_MILLI - 1
    ));
    // Spatial radius halving and malformed reservoir stride fail closed.
    assert!(!validate_dlss5_policy_scalars_pure(
        true,
        SOLARI_DLSS5_RESERVOIR_BYTES,
        2_500,
        0
    ));
    assert!(!validate_dlss5_policy_scalars_pure(false, 8, 2_500, 0));

    // Hardware RT absent => always NativePbrFallback without panicking.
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

    for target in [
        PlatformRenderTarget::BrowserWebGpuPbr,
        PlatformRenderTarget::MobileHybridRt,
    ] {
        let mode = resolve_solari_dlss5_mode(
            target,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &cfg,
        )
        .expect("fallback succeeds");
        assert_eq!(mode, SolariDlss5FallbackMode::NativePbrFallback);
    }

    assert_eq!(
        select_solari_fallback_mode_pure(false, false),
        SolariDlss5FallbackMode::NativePbrFallback
    );
    assert_eq!(
        select_solari_fallback_mode_pure(false, true),
        SolariDlss5FallbackMode::NativeDlss5NeuralPt
    );
}

#[test]
fn g148_psr_guide_buffer_and_foil_reject_non_finite_inputs() {
    let cat_a = canonical_psr_catalog().expect("psr catalog");
    let cat_b = canonical_psr_catalog().expect("psr catalog");
    assert_eq!(cat_a, cat_b);
    assert!(!cat_a.is_empty());

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
        assert!(route_holographic_card_foil(bad, 1.5, 300.0).is_err());
        assert!(route_holographic_card_foil(0.5, bad, 300.0).is_err());
        assert!(route_holographic_card_foil(0.5, 1.5, bad).is_err());
    }

    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let bad_guide = GuideBufferContract {
            has_depth: true,
            regular_non_specular_motion_vectors: true,
            roughness: bad,
            metallic: 0.0,
            transmission: 0.0,
            alpha_coverage: 1.0,
            thin_film_ior: 1.5,
            thin_film_thickness_nm: 250.0,
            anisotropy: 0.0,
            sheen_strength: 0.0,
            normal_offset_strength: 0.0,
        };
        assert!(validate_guide_buffer(&bad_guide).is_err());
    }
}
