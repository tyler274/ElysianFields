#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-gpu-golden` covering centi-dB PSNR ratcheting,
//! overflow-safe crop rect containment, and manifest integrity rejection.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use ef_gpu_golden::{
    GOLDEN_MANIFEST_FILENAME, GoldenBoundsError, GoldenRect, GpuBackendTarget, GpuGoldenError,
    MAX_GOLDEN_IMAGE_DIM, MAX_PSNR_THRESHOLD_CDB, capture_golden_baseline,
    check_psnr_meets_threshold, clamp_psnr_threshold_cdb, ratchet_psnr_floor_cdb,
    validate_golden_image_dims, validate_rect_in_image, verify_against_goldens,
};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("ef_gpu_golden_g144_{tag}_{nanos}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn psnr_ratchet_and_rect_bounds_reject_regression_and_overflow() {
    assert_eq!(clamp_psnr_threshold_cdb(u32::MAX), MAX_PSNR_THRESHOLD_CDB);
    assert_eq!(check_psnr_meets_threshold(4_000, 3_500), Ok(4_000));
    assert_eq!(
        ratchet_psnr_floor_cdb(4_000, 3_999),
        Err(GoldenBoundsError::PsnrFloorRegression {
            previous_cdb: 4_000,
            next_cdb: 3_999,
        })
    );
    assert!(matches!(
        validate_golden_image_dims(0, 16),
        Err(GoldenBoundsError::ZeroImageDimension { .. })
    ));
    assert!(matches!(
        validate_golden_image_dims(MAX_GOLDEN_IMAGE_DIM + 1, 16),
        Err(GoldenBoundsError::ImageDimensionTooLarge { .. })
    ));
    assert!(matches!(
        validate_rect_in_image(GoldenRect::new(u32::MAX, 0, 2, 2), 64, 64),
        Err(GoldenBoundsError::RectCoordinateOverflow { .. })
    ));
    assert!(matches!(
        validate_rect_in_image(GoldenRect::new(32, 32, 0, 4), 64, 64),
        Err(GoldenBoundsError::ZeroRectDimension { .. })
    ));
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(4, 4, 8, 8), 64, 64),
        Ok(GoldenRect::new(4, 4, 8, 8))
    );
}

#[test]
fn manifest_hash_tamper_fails_closed() {
    let dir = unique_temp_dir("manifest_tamper");
    let mut manifest = capture_golden_baseline(&dir, 8, &[GpuBackendTarget::SoftwareReference])
        .expect("capture baseline");
    manifest.manifest_hash ^= 0x1;
    fs::write(
        dir.join(GOLDEN_MANIFEST_FILENAME),
        serde_json::to_string_pretty(&manifest).expect("serialize"),
    )
    .expect("write tampered manifest");

    assert!(matches!(
        verify_against_goldens(&dir, 8, 0.0, ""),
        Err(GpuGoldenError::ManifestHashMismatch { .. })
    ));
    let _ = fs::remove_dir_all(&dir);
}
