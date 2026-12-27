#![forbid(unsafe_code)]
//! G140 QA integration tests for `ef-gpu-golden`.
//!
//! Covers pure-integer PSNR/rect exact boundary checks, manifest JSON parsing
//! and mismatch rejections (schema version, resolution, manifest hash, invalid
//! JSON, non-finite perturbation), backend deduplication during capture, and
//! deterministic `manifest_hash` / `report_hash` parity and sensitivity.

use std::fs;
use std::path::{Path, PathBuf};

use ef_diff_render::CanonicalDiffScene;
use ef_gpu_golden::{
    GOLDEN_MANIFEST_FILENAME, GOLDEN_MANIFEST_SCHEMA_VERSION, GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT,
    GoldenBoundsError, GoldenImageDimensions, GoldenRect, GpuBackendTarget, GpuGoldenError,
    MAX_GOLDEN_IMAGE_DIM, MAX_PSNR_THRESHOLD_CDB, capture_golden_baseline,
    check_psnr_meets_threshold, clamp_u32, ratchet_psnr_floor_cdb, validate_golden_image_dims,
    validate_rect_in_image, verify_against_goldens,
};
use ef_mtg_importer::canonical_gitattributes;

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("ef_gpu_golden_g140_{label}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn perceptual_psnr_and_rect_exact_boundary_checks() {
    assert_eq!(GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT, 2);

    // clamp_u32 across all segments.
    assert_eq!(clamp_u32(0, 10, 20), 10);
    assert_eq!(clamp_u32(10, 10, 20), 10);
    assert_eq!(clamp_u32(15, 10, 20), 15);
    assert_eq!(clamp_u32(20, 10, 20), 20);
    assert_eq!(clamp_u32(99, 10, 20), 20);

    // PSNR check and ratchet with clamping above MAX_PSNR_THRESHOLD_CDB.
    assert_eq!(
        check_psnr_meets_threshold(u32::MAX, MAX_PSNR_THRESHOLD_CDB),
        Ok(MAX_PSNR_THRESHOLD_CDB)
    );
    assert_eq!(
        ratchet_psnr_floor_cdb(u32::MAX, MAX_PSNR_THRESHOLD_CDB - 1),
        Err(GoldenBoundsError::PsnrFloorRegression {
            previous_cdb: MAX_PSNR_THRESHOLD_CDB,
            next_cdb: MAX_PSNR_THRESHOLD_CDB - 1,
        })
    );

    // Image dimension extremes (1x1, MAX x MAX, height zero, height too large).
    let min_dim = GoldenImageDimensions::new(1, 1).expect("1x1 allowed");
    assert_eq!(min_dim.pixel_count_u64(), 1);
    let max_dim = GoldenImageDimensions::new(MAX_GOLDEN_IMAGE_DIM, MAX_GOLDEN_IMAGE_DIM)
        .expect("max allowed");
    assert_eq!(max_dim.pixel_count_u64(), 1_048_576);
    assert_eq!(
        validate_golden_image_dims(16, 0),
        Err(GoldenBoundsError::ZeroImageDimension {
            width: 16,
            height: 0,
        })
    );
    assert_eq!(
        validate_golden_image_dims(16, MAX_GOLDEN_IMAGE_DIM + 1),
        Err(GoldenBoundsError::ImageDimensionTooLarge {
            width: 16,
            height: MAX_GOLDEN_IMAGE_DIM + 1,
            max_dim: MAX_GOLDEN_IMAGE_DIM,
        })
    );

    // Full-image rect succeeds; zero height, y-overflow, bottom OOB, and bad image dims fail.
    let full = GoldenRect::new(0, 0, 64, 32);
    assert_eq!(validate_rect_in_image(full, 64, 32), Ok(full));
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(0, 0, 8, 0), 64, 32),
        Err(GoldenBoundsError::ZeroRectDimension {
            width: 8,
            height: 0,
        })
    );
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(0, u32::MAX, 1, 1), 64, 32),
        Err(GoldenBoundsError::RectCoordinateOverflow {
            x: 0,
            y: u32::MAX,
            width: 1,
            height: 1,
        })
    );
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(0, 20, 8, 13), 64, 32),
        Err(GoldenBoundsError::RectOutOfBounds {
            rect_right: 8,
            rect_bottom: 33,
            img_width: 64,
            img_height: 32,
        })
    );
    assert_eq!(
        validate_rect_in_image(full, 0, 32),
        Err(GoldenBoundsError::ZeroImageDimension {
            width: 0,
            height: 32,
        })
    );
}

#[test]
fn golden_manifest_parsing_and_mismatch_rejections() {
    let tmp = TempDirGuard::new("mismatch");
    let manifest = capture_golden_baseline(tmp.path(), 16, &[GpuBackendTarget::SoftwareReference])
        .expect("capture baseline");
    let manifest_path = tmp.path().join(GOLDEN_MANIFEST_FILENAME);
    let orig_json = fs::read_to_string(&manifest_path).expect("read manifest");

    // Reject resolution above MAX_GOLDEN_IMAGE_DIM and non-finite/negative perturbation.
    assert!(matches!(
        capture_golden_baseline(
            tmp.path(),
            MAX_GOLDEN_IMAGE_DIM + 1,
            &[GpuBackendTarget::SoftwareReference]
        ),
        Err(GpuGoldenError::InvalidResolution(_))
    ));
    for bad_p in [-0.01_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(
            matches!(
                verify_against_goldens(tmp.path(), 16, bad_p, canonical_gitattributes()),
                Err(GpuGoldenError::InvalidParameter(_))
            ),
            "must reject perturbation {bad_p}"
        );
    }

    // Resolution mismatch rejected.
    assert!(matches!(
        verify_against_goldens(tmp.path(), 32, 0.0, canonical_gitattributes()),
        Err(GpuGoldenError::ResolutionMismatch {
            expected: 16,
            actual: 32,
        })
    ));

    // Unsupported schema version rejected.
    let mut bad_schema: serde_json::Value = serde_json::from_str(&orig_json).expect("parse json");
    bad_schema["schema_version"] = serde_json::json!(GOLDEN_MANIFEST_SCHEMA_VERSION + 98);
    fs::write(
        &manifest_path,
        serde_json::to_string(&bad_schema).expect("encode bad schema"),
    )
    .expect("write bad schema");
    assert!(matches!(
        verify_against_goldens(tmp.path(), 16, 0.0, canonical_gitattributes()),
        Err(GpuGoldenError::UnsupportedSchemaVersion {
            expected: GOLDEN_MANIFEST_SCHEMA_VERSION,
            actual: 99,
        })
    ));

    // Tampered manifest_hash rejected.
    let mut bad_hash: serde_json::Value = serde_json::from_str(&orig_json).expect("parse json");
    bad_hash["manifest_hash"] = serde_json::json!(manifest.manifest_hash ^ 0xA5A5_5A5A);
    fs::write(
        &manifest_path,
        serde_json::to_string(&bad_hash).expect("encode bad hash"),
    )
    .expect("write bad hash");
    assert!(matches!(
        verify_against_goldens(tmp.path(), 16, 0.0, canonical_gitattributes()),
        Err(GpuGoldenError::ManifestHashMismatch { .. })
    ));

    // Malformed manifest JSON rejected cleanly.
    fs::write(&manifest_path, "{broken json").expect("write broken json");
    assert!(matches!(
        verify_against_goldens(tmp.path(), 16, 0.0, canonical_gitattributes()),
        Err(GpuGoldenError::Json(_))
    ));
}

#[test]
fn duplicate_backends_deduplicate_and_report_hash_is_deterministic_and_sensitive() {
    let tmp = TempDirGuard::new("dedup_hash");
    let manifest = capture_golden_baseline(
        tmp.path(),
        16,
        &[
            GpuBackendTarget::SoftwareReference,
            GpuBackendTarget::SoftwareReference,
        ],
    )
    .expect("capture dedup baseline");
    assert_eq!(manifest.entries.len(), CanonicalDiffScene::ALL.len());

    let clean_a = verify_against_goldens(tmp.path(), 16, 0.0, canonical_gitattributes())
        .expect("clean verify a");
    let clean_b = verify_against_goldens(tmp.path(), 16, 0.0, canonical_gitattributes())
        .expect("clean verify b");
    assert!(clean_a.passed);
    assert_eq!(clean_a.report_hash, clean_b.report_hash);

    let regressed = verify_against_goldens(tmp.path(), 16, 0.30, canonical_gitattributes())
        .expect("perturbed verify");
    assert!(!regressed.passed);
    assert_ne!(clean_a.report_hash, regressed.report_hash);
}
