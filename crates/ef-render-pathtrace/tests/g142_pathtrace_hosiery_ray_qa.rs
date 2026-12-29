//! G142 integration QA tests for `ef-render-pathtrace` covering 48-byte
//! `CompactDualTlasReservoir` ABI alignment & validation, style-lock convex
//! radiance blending, backend fallback policy, and energy-conserving hosiery
//! ray bounces under normal and non-finite inputs.

#![forbid(unsafe_code)]

use core::mem::size_of;

use ef_cloth_hair_sim::{HosieryOpticalParams, HosieryPreset};
use ef_render_pathtrace::{
    CompactDualTlasReservoir, NEURAL_PT_BPS_SCALE, NeuralPtBackendPolicy, NeuralPtPolicyError,
    PathTraceError, RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES, RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED,
    SemanticMaterialGuideClass, blend_radiance_style_lock_bps_pure, evaluate_hosiery_ray_bounce,
    resolve_neural_pt_backend, validate_dual_tlas_reservoir,
};

#[test]
fn compact_dual_tlas_reservoir_48b_abi_and_validation_guards() {
    assert_eq!(RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES, 48);
    assert_eq!(size_of::<CompactDualTlasReservoir>(), 48);
    const { assert!(!RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED) };

    let valid = CompactDualTlasReservoir {
        sample_id: 0x1234_5678,
        tlas_pair_epoch: 7,
        m_count: 16,
        weight_sum_micro: 250_000,
        target_pdf_micro: 125_000,
        mis_weight_bps: 6_500,
        semantic_class_id: SemanticMaterialGuideClass::Hosiery.id(),
        spatial_radius_halved: 0,
        reserved_flags: 0,
        jacobian_micro: 1_000_000,
    };
    assert!(validate_dual_tlas_reservoir(&valid).is_ok());

    assert_eq!(
        validate_dual_tlas_reservoir(&CompactDualTlasReservoir {
            spatial_radius_halved: 1,
            ..valid
        }),
        Err(NeuralPtPolicyError::SpatialRadiusHalvingForbidden)
    );
    assert_eq!(
        validate_dual_tlas_reservoir(&CompactDualTlasReservoir {
            mis_weight_bps: NEURAL_PT_BPS_SCALE + 1,
            ..valid
        }),
        Err(NeuralPtPolicyError::MisWeightOutOfBounds {
            mis_weight_bps: NEURAL_PT_BPS_SCALE + 1,
            max_bps: NEURAL_PT_BPS_SCALE
        })
    );
    assert_eq!(
        validate_dual_tlas_reservoir(&CompactDualTlasReservoir {
            target_pdf_micro: 0,
            ..valid
        }),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );
    assert_eq!(
        validate_dual_tlas_reservoir(&CompactDualTlasReservoir {
            semantic_class_id: 99,
            ..valid
        }),
        Err(NeuralPtPolicyError::UnknownSemanticClass { class_id: 99 })
    );
    assert_eq!(
        validate_dual_tlas_reservoir(&CompactDualTlasReservoir {
            reserved_flags: 0x1,
            ..valid
        }),
        Err(NeuralPtPolicyError::NonZeroReservedFlags { flags: 0x1 })
    );
}

#[test]
fn style_lock_blend_conservation_and_native_backend_fallback() {
    for cls in SemanticMaterialGuideClass::ALL {
        let bps = cls.default_style_lock_bps();
        assert!(bps <= NEURAL_PT_BPS_SCALE);
        let blended = blend_radiance_style_lock_bps_pure(100_000, 900_000, bps);
        assert!((100_000..=900_000).contains(&blended));
    }
    assert_eq!(blend_radiance_style_lock_bps_pure(100, 500, 0), 500);
    assert_eq!(
        blend_radiance_style_lock_bps_pure(100, 500, NEURAL_PT_BPS_SCALE),
        100
    );
    assert_eq!(blend_radiance_style_lock_bps_pure(500, 100, u16::MAX), 500);

    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, false),
        NeuralPtBackendPolicy::NativeBevySolariNeural
    );
    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, true),
        NeuralPtBackendPolicy::OptionalExternalSdkProbe
    );
    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::CleanRoomOfflineReference, false),
        NeuralPtBackendPolicy::CleanRoomOfflineReference
    );
}

#[test]
fn hosiery_ray_bounce_conserves_energy_and_rejects_non_finite_inputs() {
    for preset in HosieryPreset::ALL {
        let params = preset.optical_params();
        let res = evaluate_hosiery_ray_bounce(&params, 1.15, 1.05, 0.72, [0.35, 0.65])
            .expect("valid hosiery bounce");
        assert!(res.transmittance.is_finite() && (0.0..=1.0).contains(&res.transmittance));
        assert!(res.reflectance.is_finite() && (0.0..=1.0).contains(&res.reflectance));
        assert!(res.absorbed.is_finite() && (0.0..=1.0).contains(&res.absorbed));
        assert!((res.energy_sum - 1.0).abs() < 1.0e-5);
    }

    let valid_params = HosieryPreset::FishnetFine.optical_params();
    assert!(matches!(
        evaluate_hosiery_ray_bounce(&valid_params, f32::NAN, 1.0, 0.7, [0.5, 0.5]),
        Err(PathTraceError::InvalidInput(_))
    ));
    assert!(matches!(
        evaluate_hosiery_ray_bounce(&valid_params, 1.0, 1.0, 1.2, [0.5, 0.5]),
        Err(PathTraceError::InvalidInput(_))
    ));
    assert!(matches!(
        evaluate_hosiery_ray_bounce(&valid_params, 1.0, 1.0, 0.7, [f32::INFINITY, 0.5]),
        Err(PathTraceError::InvalidInput(_))
    ));
    let nan_params = HosieryOpticalParams {
        extinction_sigma: f32::NAN,
        ..valid_params
    };
    assert!(matches!(
        evaluate_hosiery_ray_bounce(&nan_params, 1.0, 1.0, 0.7, [0.5, 0.5]),
        Err(PathTraceError::InvalidInput(_))
    ));
}
