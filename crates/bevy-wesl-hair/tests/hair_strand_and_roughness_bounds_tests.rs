#![forbid(unsafe_code)]

use bevy_wesl_hair::{
    HAIR_BOUNDS_KANI_HARNESS_COUNT, HAIR_BOUNDS_UNIFORM_BYTES, HAIR_PERMUTATION_COUNT,
    HAIR_PRESET_COUNT, HAIR_UNIFORM_BYTES, HairBoundsError, HairPermutation, HairPreset,
    HairStrandAndRoughnessParams, MAX_CUTICLE_SHIFT_DECIDEG, MAX_HAIR_STRANDS, MAX_ROUGHNESS_BPS,
    MIN_CUTICLE_SHIFT_DECIDEG, MIN_HAIR_STRANDS, MIN_ROUGHNESS_BPS,
    allocate_hair_strands_bounded_pure, clamp_cuticle_shift_decideg_pure, clamp_hair_params_pure,
    clamp_hair_strand_count_pure, clamp_roughness_bps_pure, validate_cuticle_shift_decideg,
    validate_hair_params, validate_hair_strand_count, validate_roughness_bps,
};

#[test]
fn hair_strand_count_and_allocation_conserve_strands() {
    assert_eq!(HAIR_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(HAIR_BOUNDS_UNIFORM_BYTES, HAIR_UNIFORM_BYTES);
    assert_eq!(HAIR_PRESET_COUNT, HairPreset::ALL.len());
    assert_eq!(HAIR_PERMUTATION_COUNT, HairPermutation::ALL.len());

    assert_eq!(clamp_hair_strand_count_pure(0), MIN_HAIR_STRANDS);
    assert_eq!(
        clamp_hair_strand_count_pure(MAX_HAIR_STRANDS + 5_000),
        MAX_HAIR_STRANDS
    );
    assert_eq!(clamp_hair_strand_count_pure(4_096), 4_096);

    assert_eq!(
        validate_hair_strand_count(0),
        Err(HairBoundsError::InvalidStrandCount {
            requested: 0,
            min: MIN_HAIR_STRANDS,
            max: MAX_HAIR_STRANDS,
        })
    );
    assert!(validate_hair_strand_count(MAX_HAIR_STRANDS + 1).is_err());
    assert_eq!(validate_hair_strand_count(16_384), Ok(16_384));

    let partial = allocate_hair_strands_bounded_pure(200_000, 100_000, MAX_HAIR_STRANDS);
    assert!(partial.invariants_hold());
    assert_eq!(partial.admitted, 62_144);
    assert_eq!(partial.culled, 37_856);
    assert_eq!(partial.new_active, MAX_HAIR_STRANDS);

    let extreme = allocate_hair_strands_bounded_pure(u32::MAX, 500, 0);
    assert!(extreme.invariants_hold());
    assert_eq!(extreme.max_strands, MIN_HAIR_STRANDS);
    assert_eq!(extreme.prior_active, MIN_HAIR_STRANDS);
    assert_eq!(extreme.admitted, 0);
    assert_eq!(extreme.culled, 500);
    assert_eq!(extreme.new_active, MIN_HAIR_STRANDS);
}

#[test]
fn hair_roughness_bps_and_cuticle_shift_clamp_and_validate() {
    assert_eq!(clamp_roughness_bps_pure(0), MIN_ROUGHNESS_BPS);
    assert_eq!(clamp_roughness_bps_pure(50_000), MAX_ROUGHNESS_BPS);
    assert_eq!(clamp_roughness_bps_pure(3_500), 3_500);

    assert_eq!(
        clamp_cuticle_shift_decideg_pure(-999),
        MIN_CUTICLE_SHIFT_DECIDEG
    );
    assert_eq!(
        clamp_cuticle_shift_decideg_pure(999),
        MAX_CUTICLE_SHIFT_DECIDEG
    );
    assert_eq!(clamp_cuticle_shift_decideg_pure(-30), -30);

    let defaults = HairStrandAndRoughnessParams::default();
    assert!(defaults.invariants_hold());
    assert_eq!(defaults.uniform_bytes(), HAIR_UNIFORM_BYTES);
    assert_eq!(
        defaults.shifted_lobe_angle_decideg(i32::MAX),
        MAX_CUTICLE_SHIFT_DECIDEG
    );
    assert_eq!(
        defaults.shifted_lobe_angle_decideg(i32::MIN),
        MIN_CUTICLE_SHIFT_DECIDEG
    );

    let clamped = clamp_hair_params_pure(0, 10, 99_999, -250);
    assert!(clamped.invariants_hold());
    assert_eq!(clamped.strand_count, MIN_HAIR_STRANDS);
    assert_eq!(clamped.longitudinal_roughness_bps, MIN_ROUGHNESS_BPS);
    assert_eq!(clamped.azimuthal_roughness_bps, MAX_ROUGHNESS_BPS);
    assert_eq!(clamped.cuticle_shift_decideg, MIN_CUTICLE_SHIFT_DECIDEG);

    assert_eq!(
        validate_roughness_bps("longitudinal", 99),
        Err(HairBoundsError::InvalidRoughnessBps {
            axis: "longitudinal",
            requested: 99,
            min: MIN_ROUGHNESS_BPS,
            max: MAX_ROUGHNESS_BPS,
        })
    );
    assert_eq!(
        validate_cuticle_shift_decideg(101),
        Err(HairBoundsError::InvalidCuticleShiftDecideg {
            requested: 101,
            min: MIN_CUTICLE_SHIFT_DECIDEG,
            max: MAX_CUTICLE_SHIFT_DECIDEG,
        })
    );
    assert!(validate_hair_params(16_384, 2_400, 3_200, -30).is_ok());
    assert!(validate_hair_params(16_384, 2_400, 10_001, -30).is_err());
    assert!(validate_hair_params(16_384, 2_400, 3_200, -101).is_err());
}
