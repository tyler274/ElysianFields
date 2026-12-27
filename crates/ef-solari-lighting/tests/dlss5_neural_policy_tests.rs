//! Integration tests for Solari `0.20` + DLSS 5 native neural-PT policy contracts.

use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::{
    MAX_EXPOSURE_EV_MILLI, SOLARI_DLSS5_KANI_HARNESS_COUNT, SOLARI_DLSS5_RESERVOIR_BYTES,
    SolariComputeCapability, SolariDlss5FallbackMode, SolariDlss5PolicyConfig,
    SolariDlss5PolicyError, policy_for_platform, resolve_solari_dlss5_mode,
    validate_semantic_class_id, validate_solari_dlss5_policy,
};

fn valid_desktop_cfg() -> SolariDlss5PolicyConfig {
    SolariDlss5PolicyConfig {
        base_policy: policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, true, 16),
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 8_000,
        semantic_class_mask: 0xff,
    }
}

#[test]
fn solari_dlss5_policy_rejects_halving_bad_stride_exposure_and_style_lock() {
    let cfg = valid_desktop_cfg();
    assert!(validate_solari_dlss5_policy(&cfg).is_ok());

    let mut halved = cfg.clone();
    halved.allow_spatial_radius_halving = true;
    assert_eq!(
        validate_solari_dlss5_policy(&halved),
        Err(SolariDlss5PolicyError::SpatialRadiusHalvingBanned)
    );

    let mut bad_stride = cfg.clone();
    bad_stride.unified_reservoir_bytes = 32;
    assert_eq!(
        validate_solari_dlss5_policy(&bad_stride),
        Err(SolariDlss5PolicyError::InvalidReservoirStride {
            actual: 32,
            expected: SOLARI_DLSS5_RESERVOIR_BYTES,
        })
    );

    let mut bad_ev = cfg.clone();
    bad_ev.exposure_ev_milli = MAX_EXPOSURE_EV_MILLI + 1;
    assert!(matches!(
        validate_solari_dlss5_policy(&bad_ev),
        Err(SolariDlss5PolicyError::ExposureOutOfRange { .. })
    ));

    let mut bad_lock = cfg;
    bad_lock.style_lock_bps = 10_001;
    assert!(matches!(
        validate_solari_dlss5_policy(&bad_lock),
        Err(SolariDlss5PolicyError::StyleLockOutOfBounds { .. })
    ));

    assert!(validate_semantic_class_id(7).is_ok());
    assert_eq!(
        validate_semantic_class_id(8),
        Err(SolariDlss5PolicyError::SemanticClassOutOfRange { class_id: 8 })
    );
    assert_eq!(SOLARI_DLSS5_KANI_HARNESS_COUNT, 2);
}

#[test]
fn mobile_webgpu_and_missing_compute_always_fallback_to_native_pbr() {
    let cfg = valid_desktop_cfg();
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
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::MobileOrWebGpuFallback,
            &cfg
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::BrowserWebGpuPbr,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &cfg
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::MobileHybridRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &cfg
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );
}
