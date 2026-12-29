//! G144 audit QA tests for `ef-render-pathtrace` covering direct
//! `Triangle::intersect` non-finite and degenerate overflow guards,
//! dual-TLAS ReSTIR reservoir policy checks, and style-lock blending bounds.

#![forbid(unsafe_code)]

use ef_render_pathtrace::{
    CompactDualTlasReservoir, NEURAL_PT_BPS_SCALE, NeuralPtBackendPolicy, NeuralPtPolicyError, Ray,
    SemanticMaterialGuideClass, Triangle, Vec3, blend_radiance_style_lock_bps_pure,
    resolve_neural_pt_backend, validate_dual_tlas_reservoir,
};

#[test]
fn triangle_intersect_rejects_non_finite_vertices_rays_and_overflow_det() {
    let valid_ray = Ray::new(
        Vec3::new(0.0, 0.0, 2.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        10.0,
    );
    let valid_tri = Triangle::new(
        Vec3::new(-1.0, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        3,
    );

    assert!(valid_tri.intersect(&valid_ray, 10.0).is_some());
    assert!(valid_tri.intersect(&valid_ray, f32::NAN).is_none());
    assert!(valid_tri.intersect(&valid_ray, f32::INFINITY).is_none());

    let zero_dir_ray = Ray::new(Vec3::new(0.0, 0.0, 2.0), Vec3::ZERO, 0.0, 10.0);
    assert!(valid_tri.intersect(&zero_dir_ray, 10.0).is_none());

    let nan_tri = Triangle::new(
        Vec3::new(f32::NAN, -1.0, 0.0),
        Vec3::new(1.0, -1.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        3,
    );
    assert!(nan_tri.intersect(&valid_ray, 10.0).is_none());

    // Huge finite vertices overflow determinant to +inf; inv_det would be 0.0
    // and previously risked a false hit at (t=0, u=0, v=0) when t_min == 0.
    let overflow_tri = Triangle::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0e30, 0.0, 0.0),
        Vec3::new(0.0, 1.0e30, 0.0),
        3,
    );
    let ray_from_origin = Ray::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        10.0,
    );
    assert!(overflow_tri.intersect(&ray_from_origin, 10.0).is_none());

    let degenerate_tri = Triangle::new(
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(2.0, 0.0, 0.0),
        3,
    );
    assert!(degenerate_tri.intersect(&valid_ray, 10.0).is_none());
}

#[test]
fn dual_tlas_reservoir_and_style_lock_blend_enforce_policy_bounds() {
    let valid = CompactDualTlasReservoir {
        sample_id: 42,
        tlas_pair_epoch: 1,
        m_count: 4,
        weight_sum_micro: 1_000_000,
        target_pdf_micro: 500_000,
        mis_weight_bps: 5_000,
        semantic_class_id: SemanticMaterialGuideClass::Hosiery.id(),
        spatial_radius_halved: 0,
        reserved_flags: 0,
        jacobian_micro: 1_000_000,
    };
    assert!(validate_dual_tlas_reservoir(&valid).is_ok());

    let mut halved = valid;
    halved.spatial_radius_halved = 1;
    assert_eq!(
        validate_dual_tlas_reservoir(&halved),
        Err(NeuralPtPolicyError::SpatialRadiusHalvingForbidden)
    );

    let mut bad_mis = valid;
    bad_mis.mis_weight_bps = NEURAL_PT_BPS_SCALE + 1;
    assert!(matches!(
        validate_dual_tlas_reservoir(&bad_mis),
        Err(NeuralPtPolicyError::MisWeightOutOfBounds { .. })
    ));

    let mut bad_class = valid;
    bad_class.semantic_class_id = 8;
    assert!(matches!(
        validate_dual_tlas_reservoir(&bad_class),
        Err(NeuralPtPolicyError::UnknownSemanticClass { class_id: 8 })
    ));

    let mut bad_flags = valid;
    bad_flags.reserved_flags = 1;
    assert!(matches!(
        validate_dual_tlas_reservoir(&bad_flags),
        Err(NeuralPtPolicyError::NonZeroReservedFlags { flags: 1 })
    ));

    let lo = 100_u64;
    let hi = u64::MAX - 7;
    let clamped_hi = blend_radiance_style_lock_bps_pure(hi, lo, u16::MAX);
    assert_eq!(clamped_hi, hi);
    let mid = blend_radiance_style_lock_bps_pure(lo, hi, 5_000);
    assert!(mid >= lo && mid <= hi);

    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, false),
        NeuralPtBackendPolicy::NativeBevySolariNeural
    );
}
