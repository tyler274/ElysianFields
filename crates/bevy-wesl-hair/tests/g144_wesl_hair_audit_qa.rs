//! G144 QA audit suite for `bevy-wesl-hair`:
//! strand/roughness/cuticle integer bound validation, exact allocation
//! conservation, degenerate normal/tangent safety, and deterministic output.

#![forbid(unsafe_code)]

use bevy_wesl_hair::{
    HairBoundsError, HairOpticalConfig, HairShadeFrame, MAX_CUTICLE_SHIFT_DECIDEG,
    MAX_HAIR_STRANDS, MAX_ROUGHNESS_BPS, MIN_CUTICLE_SHIFT_DECIDEG, MIN_HAIR_STRANDS,
    MIN_ROUGHNESS_BPS, allocate_hair_strands_bounded_pure, apply_hair_tone_clamp,
    evaluate_angel_ring, evaluate_marschner_lobes, validate_cuticle_shift_decideg,
    validate_hair_params, validate_hair_strand_count, validate_roughness_bps,
};

#[test]
fn hair_integer_bounds_and_allocation_conservation_hold() {
    assert_eq!(
        validate_hair_strand_count(0),
        Err(HairBoundsError::InvalidStrandCount {
            requested: 0,
            min: MIN_HAIR_STRANDS,
            max: MAX_HAIR_STRANDS,
        })
    );
    assert_eq!(
        validate_roughness_bps("longitudinal", 0),
        Err(HairBoundsError::InvalidRoughnessBps {
            axis: "longitudinal",
            requested: 0,
            min: MIN_ROUGHNESS_BPS,
            max: MAX_ROUGHNESS_BPS,
        })
    );
    assert_eq!(
        validate_cuticle_shift_decideg(MIN_CUTICLE_SHIFT_DECIDEG - 1),
        Err(HairBoundsError::InvalidCuticleShiftDecideg {
            requested: MIN_CUTICLE_SHIFT_DECIDEG - 1,
            min: MIN_CUTICLE_SHIFT_DECIDEG,
            max: MAX_CUTICLE_SHIFT_DECIDEG,
        })
    );
    assert!(validate_hair_params(16_384, 2_400, 3_200, -30).is_ok());

    let alloc = allocate_hair_strands_bounded_pure(260_000, 5_000, MAX_HAIR_STRANDS);
    assert!(alloc.invariants_hold());
    assert_eq!(alloc.admitted, 2_144);
    assert_eq!(alloc.culled, 2_856);
    assert_eq!(alloc.new_active, MAX_HAIR_STRANDS);
}

#[test]
fn hair_marschner_evaluators_handle_zero_vectors_and_stay_deterministic() {
    let degenerate = HairShadeFrame {
        tangent: [0.0; 3],
        normal: [0.0; 3],
        light_dir: [0.0; 3],
        view_dir: [0.0; 3],
    };
    let cfg = HairOpticalConfig::default();
    let s1 = evaluate_marschner_lobes(&degenerate, &cfg, 0.0);
    let s2 = evaluate_marschner_lobes(&degenerate, &cfg, 0.0);
    assert_eq!(s1, s2);
    assert!(s1.lobe_r.is_finite() && s1.lobe_tt.is_finite() && s1.lobe_trt.is_finite());

    let ring = evaluate_angel_ring(&degenerate, 0.45, &cfg, 0.0, true);
    assert!(ring.is_finite() && ring >= 0.0);
    assert_eq!(
        evaluate_angel_ring(&degenerate, 0.45, &cfg, 0.0, false),
        0.0
    );

    let clamped = apply_hair_tone_clamp([5.0, 2.5, 1.25], 0.95, true);
    assert!(
        clamped
            .iter()
            .all(|&c| c.is_finite() && (0.0..=1.0).contains(&c))
    );
    assert!((clamped[0] / clamped[1] - 2.0).abs() <= 1.0e-5);
}
