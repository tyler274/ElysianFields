#![forbid(unsafe_code)]
//! Headless pure-Rust rendering differential testing crate.
//!
//! Provides deterministic RGBA8 and HDR RGBAf32 frame buffers, sRGB/linear/OKLab
//! color math, PSNR/SSIM/Sobel-OKLab perceptual diff metrics, HDR non-finite
//! detection, diff-heatmap PNG emission, four canonical ray-traced optical
//! scenes built on `ef-render-pathtrace` and `ef-cloth-hair-sim`, and a
//! cross-tier differential verification suite.

pub mod diff_pixel_tolerance_and_psnr_bounds;
pub mod image_buffer;
pub mod metrics;
pub mod scenes;
pub mod suite;

use thiserror::Error;

pub use diff_pixel_tolerance_and_psnr_bounds::{
    BPS_SCALE, DIFF_BOUNDS_KANI_HARNESS_COUNT, MAX_FRAME_PIXELS, MAX_PIXEL_CHANNEL_DELTA,
    PixelBoundsError, PixelDiffSummary, channel_abs_delta_pure, checked_pixel_total_pure,
    clamp_pixel_delta_tolerance_pure, error_budget_bps_pure, evaluate_frame_pixel_bounds,
    pixel_exceeds_tolerance_pure, rgba_max_channel_delta_pure, tolerance_from_threshold,
    validate_error_budget_pure, validate_pixel_conservation_pure,
};

pub use image_buffer::{
    RgbaF32Frame, RgbaFrame, encode_frame_png, fnv1a_frame_hash, linear_to_srgb, oklab_delta_e,
    srgb_to_linear, srgb_to_oklab,
};
pub use metrics::{
    RenderDiffMetrics, RenderDiffReport, RenderDiffThreshold, compare_frames,
    render_diff_heatmap_png,
};
pub use scenes::{CanonicalDiffScene, RenderMode, render_canonical_scene};
pub use suite::{RenderDiffSuiteConfig, RenderDiffSuiteReport, run_render_diff_suite};

/// Errors produced by frame validation, metric computation, scene rendering, or PNG emission.
#[derive(Debug, Error)]
pub enum DiffRenderError {
    /// Two frames supplied to a comparison or heatmap emitter differed in dimensions.
    #[error(
        "frame dimension mismatch: expected {expected_width}x{expected_height}, got {actual_width}x{actual_height}"
    )]
    DimensionMismatch {
        /// Reference width in pixels.
        expected_width: u32,
        /// Reference height in pixels.
        expected_height: u32,
        /// Candidate width in pixels.
        actual_width: u32,
        /// Candidate height in pixels.
        actual_height: u32,
    },
    /// Frame dimensions were zero, overflowed, or did not match pixel slice length.
    #[error(
        "invalid frame buffer {width}x{height}: expected {expected_len} pixels, got {actual_len}"
    )]
    InvalidBuffer {
        /// Frame width in pixels.
        width: u32,
        /// Frame height in pixels.
        height: u32,
        /// Expected pixel count.
        expected_len: usize,
        /// Observed pixel count.
        actual_len: usize,
    },
    /// Requested canonical scene or suite resolution was outside supported bounds.
    #[error("invalid render resolution {0}: must be within 1..=1024")]
    InvalidResolution(u32),
    /// Caller provided an invalid or non-finite parameter.
    #[error("invalid diff-render parameter: {0}")]
    InvalidParameter(&'static str),
    /// Heatmap output path failed filename sanitization.
    #[error("invalid heatmap output filename: {0}")]
    InvalidOutputPath(String),
    /// PNG encoding failure from `ef-card-assets`.
    #[error("png encoding error: {0}")]
    Encode(#[from] ef_card_assets::CardAssetError),
    /// Optical or BVH error from `ef-render-pathtrace`.
    #[error("path-tracing scene error: {0}")]
    PathTrace(#[from] ef_render_pathtrace::PathTraceError),
    /// Filesystem I/O failure while emitting heatmap PNGs.
    #[error("heatmap io error: {0}")]
    Io(#[from] std::io::Error),
}
