//! G141 integration QA tests for `ef-gpu-golden` covering empty-backend and
//! tampered-PNG rejections, monotonic PSNR ratchet and rect overflow guards,
//! heatmap emission on regression, and LFS fail-closed gating.

#![forbid(unsafe_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use ef_gpu_golden::{
    DEFAULT_PSNR_THRESHOLD_CDB, GoldenBoundsError, GoldenImageDimensions, GoldenRect,
    GpuBackendTarget, GpuGoldenError, MAX_GOLDEN_IMAGE_DIM, capture_golden_baseline,
    ratchet_psnr_floor_cdb, validate_rect_in_image, verify_against_goldens,
};
use ef_mtg_importer::canonical_gitattributes;

static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct ScopedGoldenDir(PathBuf);

impl ScopedGoldenDir {
    fn new(tag: &str) -> Self {
        let id = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ef_g141_gpu_golden_{tag}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScopedGoldenDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn empty_backends_zero_resolution_and_tampered_png_oid_fail_closed() {
    let dir = ScopedGoldenDir::new("tamper");

    assert!(matches!(
        capture_golden_baseline(dir.path(), 0, &[GpuBackendTarget::SoftwareReference]),
        Err(GpuGoldenError::InvalidResolution(0))
    ));
    assert!(matches!(
        capture_golden_baseline(dir.path(), 8, &[]),
        Err(GpuGoldenError::EmptyBackends)
    ));

    let manifest = capture_golden_baseline(dir.path(), 8, &[GpuBackendTarget::SoftwareReference])
        .expect("capture baseline");
    assert!(!manifest.entries.is_empty());

    // Tampering with a single byte in a golden PNG triggers GoldenIntegrityMismatch.
    let target_png = dir.path().join(&manifest.entries[0].relative_png_path);
    let mut bytes = fs::read(&target_png).expect("read golden png");
    bytes[0] ^= 0xff;
    fs::write(&target_png, bytes).expect("write tampered png");

    assert!(matches!(
        verify_against_goldens(dir.path(), 8, 0.0, canonical_gitattributes()),
        Err(GpuGoldenError::GoldenIntegrityMismatch { .. })
    ));
}

#[test]
fn golden_rect_x_overflow_square_dims_and_monotonic_psnr_ratchet() {
    assert!(GoldenImageDimensions::square(0).is_err());
    assert!(GoldenImageDimensions::square(MAX_GOLDEN_IMAGE_DIM + 1).is_err());
    assert_eq!(
        GoldenImageDimensions::square(32)
            .expect("valid 32x32")
            .pixel_count_u64(),
        1_024
    );

    assert_eq!(
        validate_rect_in_image(GoldenRect::new(u32::MAX, 0, 1, 1), 64, 64),
        Err(GoldenBoundsError::RectCoordinateOverflow {
            x: u32::MAX,
            y: 0,
            width: 1,
            height: 1,
        })
    );
    assert_eq!(
        validate_rect_in_image(GoldenRect::new(60, 0, 5, 4), 64, 64),
        Err(GoldenBoundsError::RectOutOfBounds {
            rect_right: 65,
            rect_bottom: 4,
            img_width: 64,
            img_height: 64,
        })
    );

    assert_eq!(ratchet_psnr_floor_cdb(0, 0), Ok(0));
    assert_eq!(
        ratchet_psnr_floor_cdb(DEFAULT_PSNR_THRESHOLD_CDB, DEFAULT_PSNR_THRESHOLD_CDB),
        Ok(DEFAULT_PSNR_THRESHOLD_CDB)
    );
    assert_eq!(
        ratchet_psnr_floor_cdb(DEFAULT_PSNR_THRESHOLD_CDB, DEFAULT_PSNR_THRESHOLD_CDB - 1),
        Err(GoldenBoundsError::PsnrFloorRegression {
            previous_cdb: DEFAULT_PSNR_THRESHOLD_CDB,
            next_cdb: DEFAULT_PSNR_THRESHOLD_CDB - 1,
        })
    );
}

#[test]
fn clean_verify_passes_without_heatmaps_and_empty_gitattributes_fails_lfs_gate() {
    let dir = ScopedGoldenDir::new("lfs_heatmap");
    let _manifest = capture_golden_baseline(dir.path(), 8, &[GpuBackendTarget::SoftwareReference])
        .expect("capture baseline");

    let clean = verify_against_goldens(dir.path(), 8, 0.0, canonical_gitattributes())
        .expect("clean verify");
    assert!(clean.passed);
    assert!(clean.lfs_audit_passed);
    for out in &clean.outcomes {
        assert!(out.passed);
        assert_eq!(out.heatmap_path, None);
        assert_eq!(out.nan_or_inf_count, 0);
        assert!((out.psnr_db - 100.0).abs() < 1e-4);
        assert!((out.ssim - 1.0).abs() < 1e-4);
    }

    // Empty .gitattributes fails the LFS binary tracking gate closed.
    let no_lfs = verify_against_goldens(dir.path(), 8, 0.0, "").expect("verify without lfs");
    assert!(!no_lfs.lfs_audit_passed);
    assert!(!no_lfs.passed);

    // Perturbation triggers heatmap emission and records heatmap_path.
    let regressed = verify_against_goldens(dir.path(), 8, 0.30, canonical_gitattributes())
        .expect("perturbed verify");
    assert!(!regressed.passed);
    assert!(
        regressed
            .outcomes
            .iter()
            .any(|o| !o.passed && o.heatmap_path.is_some())
    );
}
