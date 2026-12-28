#![forbid(unsafe_code)]
//! End-to-end invariant tests for `ef-gpu-golden`:
//! pure-integer PSNR threshold clamping and monotonic floor ratcheting,
//! `u32::MAX` overflow-safe crop rect validation, and fail-closed verification
//! error handling on zero/oversized/non-finite parameters.

use std::path::Path;

use ef_gpu_golden::{
    GoldenBoundsError, GoldenRect, MAX_GOLDEN_IMAGE_DIM, MAX_PSNR_THRESHOLD_CDB,
    check_psnr_meets_threshold, clamp_psnr_threshold_cdb, ratchet_psnr_floor_cdb,
    validate_golden_image_dims, validate_rect_in_image, verify_against_goldens,
};

#[test]
fn psnr_threshold_clamp_and_monotonic_ratchet_invariants() {
    assert_eq!(clamp_psnr_threshold_cdb(0), 0);
    assert_eq!(clamp_psnr_threshold_cdb(u32::MAX), MAX_PSNR_THRESHOLD_CDB);
    assert!(check_psnr_meets_threshold(3_500, 3_500).is_ok());
    assert!(matches!(
        check_psnr_meets_threshold(3_499, 3_500),
        Err(GoldenBoundsError::PsnrBelowThreshold { .. })
    ));
    assert_eq!(ratchet_psnr_floor_cdb(3_500, 4_200), Ok(4_200));
    assert_eq!(
        ratchet_psnr_floor_cdb(4_200, u32::MAX),
        Ok(MAX_PSNR_THRESHOLD_CDB)
    );
    assert!(matches!(
        ratchet_psnr_floor_cdb(4_200, 4_199),
        Err(GoldenBoundsError::PsnrFloorRegression { .. })
    ));
}

#[test]
fn golden_rect_and_verify_guards_reject_overflow_and_non_finite_perturbation() {
    assert!(matches!(
        validate_golden_image_dims(0, 64),
        Err(GoldenBoundsError::ZeroImageDimension { .. })
    ));
    assert!(matches!(
        validate_golden_image_dims(MAX_GOLDEN_IMAGE_DIM + 1, 64),
        Err(GoldenBoundsError::ImageDimensionTooLarge { .. })
    ));
    assert!(matches!(
        validate_rect_in_image(GoldenRect::new(0, 0, 0, 10), 64, 64),
        Err(GoldenBoundsError::ZeroRectDimension { .. })
    ));
    assert!(matches!(
        validate_rect_in_image(GoldenRect::new(u32::MAX, 0, 16, 16), 64, 64),
        Err(GoldenBoundsError::RectCoordinateOverflow { .. })
    ));
    assert!(matches!(
        validate_rect_in_image(GoldenRect::new(60, 0, 10, 10), 64, 64),
        Err(GoldenBoundsError::RectOutOfBounds { .. })
    ));
    assert!(validate_rect_in_image(GoldenRect::new(0, 0, 64, 64), 64, 64).is_ok());

    let dummy_dir = Path::new("nonexistent_golden_dir");
    assert!(verify_against_goldens(dummy_dir, 0, 0.0, "").is_err());
    assert!(verify_against_goldens(dummy_dir, MAX_GOLDEN_IMAGE_DIM + 1, 0.0, "").is_err());
    assert!(verify_against_goldens(dummy_dir, 64, -0.1, "").is_err());
    assert!(verify_against_goldens(dummy_dir, 64, f32::NAN, "").is_err());
    assert!(verify_against_goldens(dummy_dir, 64, f32::INFINITY, "").is_err());
}
