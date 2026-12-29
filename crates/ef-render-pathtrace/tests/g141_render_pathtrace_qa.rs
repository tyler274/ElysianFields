//! G141.68 QA integration tests for `ef-render-pathtrace`.
//!
//! Covers compact dual-TLAS ReSTIR PT reservoir validation (48-byte ABI,
//! no-radius-halving, MIS/semantic-class/reserved-flag guards), convex style-lock
//! radiance blending bounds, non-finite/degenerate ReSTIR sample handling, and
//! BVH ray-intersection safety on empty, degenerate, and non-finite geometry.

#![forbid(unsafe_code)]

use ef_render_pathtrace::{
    BvhTree, CompactDualTlasReservoir, NEURAL_PT_BPS_SCALE, NeuralPtBackendPolicy,
    NeuralPtPolicyError, PathSample, RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES,
    RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED, Ray, Reservoir, RngState, Triangle, Vec3,
    blend_radiance_style_lock_bps_pure, resolve_neural_pt_backend, update_reservoir,
    validate_dual_tlas_reservoir,
};

fn valid_reservoir() -> CompactDualTlasReservoir {
    CompactDualTlasReservoir {
        sample_id: 42,
        tlas_pair_epoch: 1,
        m_count: 1,
        weight_sum_micro: 1_000,
        target_pdf_micro: 500,
        mis_weight_bps: 5_000,
        semantic_class_id: 2,
        spatial_radius_halved: 0,
        reserved_flags: 0,
        jacobian_micro: 1_000_000,
    }
}

#[test]
fn compact_dual_tlas_reservoir_enforces_abi_and_fail_closed_invariants() {
    assert_eq!(
        core::mem::size_of::<CompactDualTlasReservoir>(),
        RESTIR_COMPACT_RESERVOIR_STRIDE_BYTES
    );
    const { assert!(!RESTIR_SPATIAL_RADIUS_HALVING_ALLOWED) };

    let ok = valid_reservoir();
    validate_dual_tlas_reservoir(&ok).expect("valid reservoir");

    let mut halved = ok;
    halved.spatial_radius_halved = 1;
    assert_eq!(
        validate_dual_tlas_reservoir(&halved),
        Err(NeuralPtPolicyError::SpatialRadiusHalvingForbidden)
    );

    let mut bad_mis = ok;
    bad_mis.mis_weight_bps = NEURAL_PT_BPS_SCALE + 1;
    assert!(matches!(
        validate_dual_tlas_reservoir(&bad_mis),
        Err(NeuralPtPolicyError::MisWeightOutOfBounds { .. })
    ));

    let mut bad_weight = ok;
    bad_weight.target_pdf_micro = 0;
    assert_eq!(
        validate_dual_tlas_reservoir(&bad_weight),
        Err(NeuralPtPolicyError::InvalidReservoirWeight)
    );

    let mut bad_class = ok;
    bad_class.semantic_class_id = 8;
    assert_eq!(
        validate_dual_tlas_reservoir(&bad_class),
        Err(NeuralPtPolicyError::UnknownSemanticClass { class_id: 8 })
    );

    let mut bad_flags = ok;
    bad_flags.reserved_flags = 1;
    assert_eq!(
        validate_dual_tlas_reservoir(&bad_flags),
        Err(NeuralPtPolicyError::NonZeroReservedFlags { flags: 1 })
    );

    // Convex style-lock blend always stays strictly inside [min, max] even near u64::MAX.
    let blended = blend_radiance_style_lock_bps_pure(u64::MAX - 10, 100, 5_000);
    assert!((100..=u64::MAX - 10).contains(&blended));

    // Missing external SDK always falls back cleanly to native Bevy/Solari backend.
    assert_eq!(
        resolve_neural_pt_backend(NeuralPtBackendPolicy::OptionalExternalSdkProbe, false),
        NeuralPtBackendPolicy::NativeBevySolariNeural
    );
}

#[test]
fn restir_reservoir_sanitizes_non_finite_samples_and_is_deterministic() {
    let mut ra = Reservoir::new();
    let mut rb = Reservoir::new();
    let mut rnga = RngState::new(0x1234_5678_9ABC_DEF0);
    let mut rngb = RngState::new(0x1234_5678_9ABC_DEF0);

    let samples = [
        PathSample {
            radiance: [1.0, 2.0, 3.0],
            target_pdf: 2.0,
            source_pdf: 1.0,
            sample_id: 1,
        },
        PathSample {
            radiance: [f32::NAN, 1.0, 1.0],
            target_pdf: 10.0,
            source_pdf: 1.0,
            sample_id: 2,
        },
        PathSample {
            radiance: [1.0, 1.0, 1.0],
            target_pdf: f32::INFINITY,
            source_pdf: 0.0,
            sample_id: 3,
        },
        PathSample {
            radiance: [0.5, 0.5, 0.5],
            target_pdf: 1.0,
            source_pdf: 0.5,
            sample_id: 4,
        },
    ];

    for sample in samples {
        let rep_a = update_reservoir(&mut ra, sample, &mut rnga);
        let rep_b = update_reservoir(&mut rb, sample, &mut rngb);
        assert_eq!(rep_a, rep_b);
    }

    assert_eq!(ra, rb);
    assert_eq!(ra.sample_count, 4);
    assert!(
        ra.estimate_radiance()
            .iter()
            .all(|c| c.is_finite() && *c >= 0.0)
    );
}

#[test]
fn bvh_and_ray_queries_handle_empty_degenerate_and_non_finite_inputs_safely() {
    // Empty BVH returns None without panicking.
    let empty = BvhTree::build(Vec::new());
    let ray = Ray::new(
        Vec3::new(0.0, 0.0, 5.0),
        Vec3::new(0.0, 0.0, -1.0),
        0.0,
        100.0,
    );
    assert!(empty.intersect_ray(&ray).is_none());

    // Degenerate zero-area triangle and valid triangle.
    let tris = vec![
        Triangle::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            99,
        ),
        Triangle::new(
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            7,
        ),
    ];
    let bvh = BvhTree::build(tris);
    let hit = bvh.intersect_ray(&ray).expect("valid triangle hit");
    assert_eq!(hit.material_id, 7);
    assert!((hit.t - 5.0).abs() < 1.0e-4);
    assert!(hit.point.is_finite() && hit.normal.is_finite());

    // Non-finite / zero-length / inverted rays fail closed to None.
    for bad in [
        Ray::new(
            Vec3::new(f32::NAN, 0.0, 5.0),
            Vec3::new(0.0, 0.0, -1.0),
            0.0,
            100.0,
        ),
        Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, 0.0, 100.0),
        Ray::new(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, -1.0),
            10.0,
            5.0,
        ),
    ] {
        assert!(bvh.intersect_ray(&bad).is_none());
    }
}
