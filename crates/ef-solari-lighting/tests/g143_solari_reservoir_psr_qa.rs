//! G143 QA tests for `ef-solari-lighting` reservoir policy invariants,
//! dielectric/hosiery finite guards, and dual-TLAS zero-leak accounting.

#![forbid(unsafe_code)]

use ef_cloth_hair_sim::HosieryPreset;
use ef_render_viewport_plan::PlatformRenderTarget;
use ef_solari_lighting::SolariError;
use ef_solari_lighting::dlss5_neural_policy::{
    SOLARI_DLSS5_RESERVOIR_BYTES, SolariComputeCapability, SolariDlss5FallbackMode,
    SolariDlss5PolicyConfig, SolariDlss5PolicyError, resolve_solari_dlss5_mode,
};
use ef_solari_lighting::dual_tlas::DualTlasArena;
use ef_solari_lighting::policy::{
    UPSTREAM_UNIFIED_RESERVOIR_BYTES, policy_for_platform, primary_vertex_eligible_for_restir,
    specular_lobe_sampling_probability, validate_policy,
};
use ef_solari_lighting::psr_materials::{
    GuideBufferContract, canonical_psr_catalog, route_dielectric_material, route_hosiery_material,
    route_metal_material, validate_guide_buffer,
};

#[test]
fn solari_reservoir_stride_and_dlss5_fallback_guards() {
    let desktop_unified = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 32);
    assert_eq!(
        desktop_unified.unified_reservoir_bytes,
        UPSTREAM_UNIFIED_RESERVOIR_BYTES
    );
    assert!(validate_policy(&desktop_unified).is_ok());

    let mut bad_halving = desktop_unified.clone();
    bad_halving.allow_spatial_radius_halving = true;
    assert!(matches!(
        validate_policy(&bad_halving),
        Err(SolariError::SpatialRadiusHalvingBanned)
    ));

    let dlss_cfg = SolariDlss5PolicyConfig {
        base_policy: desktop_unified,
        enable_neural_radiance_pass: true,
        enable_neural_ray_recon_pass: true,
        allow_spatial_radius_halving: false,
        unified_reservoir_bytes: SOLARI_DLSS5_RESERVOIR_BYTES,
        exposure_ev_milli: 0,
        style_lock_bps: 5_000,
        semantic_class_mask: 0xff,
    };
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &dlss_cfg,
        ),
        Ok(SolariDlss5FallbackMode::NativeDlss5NeuralPt)
    );
    assert_eq!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::MobileOrWebGpuFallback,
            &dlss_cfg,
        ),
        Ok(SolariDlss5FallbackMode::NativePbrFallback)
    );

    let mut bad_stride = dlss_cfg;
    bad_stride.unified_reservoir_bytes = 32;
    assert!(matches!(
        resolve_solari_dlss5_mode(
            PlatformRenderTarget::DesktopHardwareRt,
            SolariComputeCapability::HardwareRtAndNeuralCompute,
            &bad_stride,
        ),
        Err(SolariDlss5PolicyError::InvalidReservoirStride { .. })
    ));
}

#[test]
fn dielectric_hosiery_and_guide_buffer_reject_non_finite_inputs() {
    let policy = policy_for_platform(PlatformRenderTarget::DesktopHardwareRt, false, 64);
    for bad in [f32::NAN, f32::INFINITY, -0.1] {
        assert!(specular_lobe_sampling_probability(bad, 1.0, 0.5).is_err());
        assert!(specular_lobe_sampling_probability(1.0, bad, 0.5).is_err());
    }
    for bad in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
        assert!(primary_vertex_eligible_for_restir(bad, &policy).is_err());
        assert!(specular_lobe_sampling_probability(1.0, 1.0, bad).is_err());
        assert!(route_metal_material(bad).is_err());
        assert!(route_dielectric_material(bad, 1.5).is_err());
        for preset in HosieryPreset::ALL {
            assert!(route_hosiery_material(preset, bad, 1.0).is_err());
        }
    }
    assert!(route_dielectric_material(0.2, f32::NAN).is_err());
    assert!(route_hosiery_material(HosieryPreset::FishnetFine, 0.7, 0.0).is_err());
    assert!(route_hosiery_material(HosieryPreset::FishnetFine, 0.7, f32::INFINITY).is_err());

    let p = specular_lobe_sampling_probability(0.0, 1.0, 0.0).expect("valid");
    assert_eq!(p, 0.5);

    let catalog = canonical_psr_catalog().expect("canonical PSR catalog validates");
    assert_eq!(catalog.len(), 3 + HosieryPreset::ALL.len());

    let bad_guide = GuideBufferContract {
        has_depth: true,
        regular_non_specular_motion_vectors: true,
        roughness: 0.5,
        metallic: 0.0,
        transmission: 0.0,
        alpha_coverage: 1.0,
        thin_film_ior: 0.5,
        thin_film_thickness_nm: 0.0,
        anisotropy: 0.0,
        sheen_strength: 0.0,
        normal_offset_strength: 0.0,
    };
    assert!(validate_guide_buffer(&bad_guide).is_err());
}

#[test]
fn dual_tlas_soak_verifies_disjoint_swaps_and_zero_leak_retirement() {
    let audit = DualTlasArena::audit_soak(128, 12, 96).expect("soak succeeds");
    assert!(audit.swapped_cleanly);
    assert!(audit.zero_leak_verified);
    assert!(audit.conservation_verified);
    assert!(audit.high_water_ratio_bps <= 10_000);
    assert!(DualTlasArena::new(0).is_err());
}
