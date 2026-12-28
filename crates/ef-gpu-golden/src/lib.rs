#![forbid(unsafe_code)]
//! Multi-backend GPU golden capture specs, monotonic PSNR/SSIM/OKLab-Edge ratchet verifier,
//! diff-heatmap regression emitter, and Git-LFS golden PNG auditing.

pub mod backend;
pub mod golden_psnr_threshold_and_rect_bounds;
pub mod ratchet;

use thiserror::Error;

pub use backend::{
    DriverFingerprint, GoldenCaptureSpec, GpuBackendTarget, backend_render_mode,
    default_threshold_for_scene,
};
pub use golden_psnr_threshold_and_rect_bounds::{
    DEFAULT_PSNR_THRESHOLD_CDB, EXPECTED_GOLDEN_SCHEMA_VERSION,
    GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT, GoldenBoundsError, GoldenImageDimensions, GoldenRect,
    MAX_GOLDEN_IMAGE_DIM, MAX_PSNR_THRESHOLD_CDB, MIN_GOLDEN_IMAGE_DIM, MIN_PSNR_THRESHOLD_CDB,
    check_psnr_meets_threshold, clamp_psnr_threshold_cdb, clamp_u32, ratchet_psnr_floor_cdb,
    validate_golden_image_dims, validate_rect_in_image,
};
pub use ratchet::{
    GOLDEN_LFS_VIRTUAL_PREFIX, GOLDEN_MANIFEST_FILENAME, GOLDEN_MANIFEST_SCHEMA_VERSION,
    GoldenCheckOutcome, GoldenManifest, GoldenManifestEntry, GoldenRatchetReport,
    capture_golden_baseline, verify_against_goldens,
};

/// Errors produced during golden capture, PNG decoding, ratchet verification, or LFS auditing.
#[derive(Debug, Error)]
pub enum GpuGoldenError {
    /// Requested square capture resolution was outside `1..=1024`.
    #[error("invalid golden capture resolution {0}: must be within 1..=1024")]
    InvalidResolution(u32),
    /// Caller supplied an empty backend target slice to [`capture_golden_baseline`].
    #[error("golden capture requires at least one backend target")]
    EmptyBackends,
    /// Caller or manifest supplied invalid or non-finite parameters.
    #[error("invalid gpu-golden parameter: {0}")]
    InvalidParameter(&'static str),
    /// Relative asset or heatmap path failed traversal/character sanitization.
    #[error("invalid relative golden asset path: {0}")]
    InvalidRelativePath(String),
    /// Manifest schema version did not match [`GOLDEN_MANIFEST_SCHEMA_VERSION`].
    #[error("unsupported golden manifest schema version {actual}: expected {expected}")]
    UnsupportedSchemaVersion {
        /// Expected schema version.
        expected: u32,
        /// Observed schema version.
        actual: u32,
    },
    /// Verification resolution did not match the manifest resolution.
    #[error("golden manifest resolution mismatch: expected {expected}, got {actual}")]
    ResolutionMismatch {
        /// Resolution recorded in the manifest.
        expected: u32,
        /// Resolution passed to verification.
        actual: u32,
    },
    /// Manifest digest did not match the canonical hash of its contents.
    #[error("golden manifest hash mismatch: expected {expected:#018x}, got {actual:#018x}")]
    ManifestHashMismatch {
        /// Recomputed canonical manifest hash.
        expected: u64,
        /// Stored manifest hash.
        actual: u64,
    },
    /// Golden PNG SHA-256 OID on disk differed from the manifest entry.
    #[error("golden PNG SHA-256 mismatch for {path}: expected {expected}, got {actual}")]
    GoldenIntegrityMismatch {
        /// Relative path of the mismatched golden PNG.
        path: String,
        /// Expected SHA-256 OID hex digest.
        expected: String,
        /// Observed SHA-256 OID hex digest.
        actual: String,
    },
    /// Decoded golden PNG frame hash differed from the manifest entry.
    #[error("golden frame hash mismatch for {path}: expected {expected:#018x}, got {actual:#018x}")]
    GoldenFrameHashMismatch {
        /// Relative path of the mismatched golden PNG.
        path: String,
        /// Expected FNV-1a frame hash.
        expected: u64,
        /// Observed FNV-1a frame hash.
        actual: u64,
    },
    /// Baseline capture produced non-finite HDR pixels and was rejected fail-closed.
    #[error("baseline capture for {backend}/{scene} contained {count} non-finite HDR pixel(s)")]
    NonFiniteBaseline {
        /// Canonical scene display name.
        scene: String,
        /// Backend display name.
        backend: String,
        /// Count of non-finite HDR pixels.
        count: usize,
    },
    /// Stored golden PNG bytes were malformed or used an unsupported encoding.
    #[error("invalid golden PNG: {0}")]
    InvalidPng(String),
    /// Differential rendering or comparison error.
    #[error("diff-render error: {0}")]
    DiffRender(#[from] ef_diff_render::DiffRenderError),
    /// Git-LFS directory audit error.
    #[error("git-lfs audit error: {0}")]
    LfsAudit(#[from] ef_mtg_importer::ImporterError),
    /// JSON manifest serialization or deserialization error.
    #[error("manifest json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Filesystem I/O error with associated path context.
    #[error("io error at {path}: {source}")]
    Io {
        /// Path associated with the failed operation.
        path: String,
        /// Underlying OS I/O error.
        #[source]
        source: std::io::Error,
    },
}
