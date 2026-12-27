//! Integration tests for clean-room dual-TLAS ReSTIR PT reservoirs and style-lock blending.

use ef_render_pathtrace::{
    CompactDualTlasReservoir, NEURAL_PT_BPS_SCALE, NEURAL_PT_KANI_HARNESS_COUNT,
    NeuralPtBackendPolicy, NeuralPtPolicyError, RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES,
    RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED, SemanticMaterialGuideClass,
    blend_radiance_style_lock_bps_pure, blend_semantic_material_radiance,
    resolve_neural_pt_backend, validate_dual_tlas_reservoir,
};

fn valid_reservoir() -> CompactDualTlasReservoir {
    CompactDualTlasReservoir {
        sample_id: 42,
        tlas_pair_epoch: 7,
        m_count: 8,
        weight_sum_micro: 1_500_000,
        target_pdf_micro: 250_000,
        mis_weight_bps: 5_000,
        semantic_class_id: SemanticMaterialGuideClass::Hosiery.id(),
        spatial_radius_halved: 0,
        reserved_flags: 0,
        jacobian_micro: 1_000_000,
    }
}

#[test]
fn dual_tlas_reservoir_stride_and_validation_invariants_hold() {
    assert_eq!(
        core::mem::size_of::<CompactDualTlasReservoir>(),
        RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES
    );
    assert_eq!(RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES, 48);
    const {
        assert!(!RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED);
    }

    let r = valid_reservoir();
    assert!(validate_dual_tlas_reservoir(&r).is_ok());

    let mut halved = r;
    halved.spatial_radius_halved = 1;
    assert_eq!(
        validate_dual_tlas_reservoir(&halved),
        Err(NeuralPtPolicyError::SpatialRadiusHalvingForbidden)
    );

    let mut bad_mis = r;
    bad_mis.mis_weight_bps = NEURAL_PT_BPS_SCALE + 1;
    assert!(matches!(
        validate_dual_tlas_reservoir(&bad_mis),
        Err(NeuralPtPolicyError::MisWeightOutOfBounds { .. })
    ));

    let mut bad_pdf = r;
    bad_pdf.target_pdf_micro = 0;
    assert_eq!(
        validate_dual_tlas_reservoir(&bad_pdf),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );

    let mut bad_cls = r;
    bad_cls.semantic_class_id = 9;
    assert_eq!(
        validate_dual_tlas_reservoir(&bad_cls),
        Err(NeuralPtPolicyError::UnknownSemanticClass { class_id: 9 })
    );
    assert_eq!(SemanticMaterialGuideClass::Default.id(), 0);
    assert_eq!(SemanticMaterialGuideClass::Skin.id(), 1);
    assert_eq!(SemanticMaterialGuideClass::Hosiery.id(), 2);
    assert_eq!(SemanticMaterialGuideClass::Foil.id(), 7);

    let mut zero_m = r;
    zero_m.m_count = 0;
    assert_eq!(
        validate_dual_tlas_reservoir(&zero_m),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );
    let mut zero_jac = r;
    zero_jac.jacobian_micro = 0;
    assert_eq!(
        validate_dual_tlas_reservoir(&zero_jac),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );
    let mut zero_epoch = r;
    zero_epoch.tlas_pair_epoch = 0;
    assert_eq!(
        validate_dual_tlas_reservoir(&zero_epoch),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );
    assert_eq!(NEURAL_PT_KANI_HARNESS_COUNT, 2);
}

#[test]
fn style_lock_radiance_blend_and_zero_blob_backend_policy_hold() {
    assert_eq!(blend_radiance_style_lock_bps_pure(1_000, 5_000, 0), 5_000);
    assert_eq!(
        blend_radiance_style_lock_bps_pure(1_000, 5_000, NEURAL_PT_BPS_SCALE),
        1_000
    );
    assert_eq!(
        blend_radiance_style_lock_bps_pure(1_000, 5_000, 5_000),
        3_000
    );

    for class in SemanticMaterialGuideClass::ALL {
        assert_eq!(SemanticMaterialGuideClass::from_id(class.id()), Some(class));
        let blended = blend_semantic_material_radiance(class, 2_000, 8_000);
        assert!((2_000..=8_000).contains(&blended));
    }

    assert_eq!(
        NeuralPtBackendPolicy::default(),
        NeuralPtBackendPolicy::NativeBevySolariNeural
    );
    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, false),
        NeuralPtBackendPolicy::NativeBevySolariNeural
    );
    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, true),
        NeuralPtBackendPolicy::OptionalExternalSdkProbe
    );
}
