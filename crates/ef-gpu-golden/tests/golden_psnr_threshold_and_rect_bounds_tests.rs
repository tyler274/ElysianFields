//! Integration tests for `ef_gpu_golden::golden_psnr_threshold_and_rect_bounds`.

use ef_gpu_golden::{
    DEFAULT_PSNR_THRESHOLD_CDB, EXPECTED_GOLDEN_SCHEMA_VERSION, GOLDEN_MANIFEST_SCHEMA_VERSION,
    GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT, GoldenBoundsError, GoldenImageDimensions, GoldenRect,
    MAX_GOLDEN_IMAGE_DIM, MAX_PSNR_THRESHOLD_CDB, MIN_PSNR_THRESHOLD_CDB,
    check_psnr_meets_threshold, clamp_psnr_threshold_cdb, ratchet_psnr_floor_cdb,
    validate_golden_image_dims, validate_rect_in_image,
};

#[test]
fn psnr_centi_db_clamping_and_monotonic_ratchet_hold() {
    assert_eq!(GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(
        EXPECTED_GOLDEN_SCHEMA_VERSION,
        GOLDEN_MANIFEST_SCHEMA_VERSION
    );

    assert_eq!(
        clamp_psnr_threshold_cdb(MIN_PSNR_THRESHOLD_CDB),
        MIN_PSNR_THRESHOLD_CDB
    );
    assert_eq!(
        clamp_psnr_threshold_cdb(DEFAULT_PSNR_THRESHOLD_CDB),
        DEFAULT_PSNR_THRESHOLD_CDB
    );
    assert_eq!(clamp_psnr_threshold_cdb(u32::MAX), MAX_PSNR_THRESHOLD_CDB);

    assert_eq!(check_psnr_meets_threshold(3_600, 3_500), Ok(3_600));
    assert_eq!(check_psnr_meets_threshold(3_500, 3_500), Ok(3_500));
    assert_eq!(
        check_psnr_meets_threshold(3_499, 3_500),
        Err(GoldenBoundsError::PsnrBelowThreshold {
            observed_cdb: 3_499,
            floor_cdb: 3_500,
        })
    );

    // Values above MAX_PSNR_THRESHOLD_CDB clamp cleanly without regressing.
    assert_eq!(
        ratchet_psnr_floor_cdb(3_500, u32::MAX),
        Ok(MAX_PSNR_THRESHOLD_CDB)
    );
    assert_eq!(
        ratchet_psnr_floor_cdb(4_200, 4_199),
        Err(GoldenBoundsError::PsnrFloorRegression {
            previous_cdb: 4_200,
            next_cdb: 4_199,
        })
    );
}

#[test]
fn golden_image_dims_and_rect_containment_fail_closed() {
    let dims = GoldenImageDimensions::square(256).expect("valid square resolution");
    assert_eq!(dims.width(), 256);
    assert_eq!(dims.height(), 256);
    assert_eq!(dims.pixel_count_u64(), 65_536);

    assert_eq!(
        validate_golden_image_dims(0, 64),
        Err(GoldenBoundsError::ZeroImageDimension {
            width: 0,
            height: 64,
        })
    );
    assert_eq!(
        validate_golden_image_dims(MAX_GOLDEN_IMAGE_DIM + 1, 64),
        Err(GoldenBoundsError::ImageDimensionTooLarge {
            width: MAX_GOLDEN_IMAGE_DIM + 1,
            height: 64,
            max_dim: MAX_GOLDEN_IMAGE_DIM,
        })
    );

    let inside = GoldenRect::new(16, 32, 64, 128);
    assert_eq!(validate_rect_in_image(inside, 256, 256), Ok(inside));
    assert_eq!(inside.area_u64(), 8_192);

    assert_eq!(
        validate_rect_in_image(GoldenRect::new(0, 0, 0, 10), 256, 256),
        Err(GoldenBoundsError::ZeroRectDimension {
            width: 0,
            height: 10,
        })
    );
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(u32::MAX, 0, 1, 1), 256, 256),
        Err(GoldenBoundsError::RectCoordinateOverflow {
            x: u32::MAX,
            y: 0,
            width: 1,
            height: 1,
        })
    );
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(200, 10, 64, 16), 256, 256),
        Err(GoldenBoundsError::RectOutOfBounds {
            rect_right: 264,
            rect_bottom: 26,
            img_width: 256,
            img_height: 256,
        })
    );
}
