//! Pure-integer canvas width/height clamping, DPR basis-point scaling bounds, and
//! frame-step microsecond budget clamping for `ef-desktop-wasm-runner`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::profile::{DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, WindowResolution}`.

use thiserror::Error;

use crate::profile::{DEFAULT_DESKTOP_HEIGHT, DEFAULT_DESKTOP_WIDTH, WindowResolution};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const DESKTOP_WASM_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum allowed canvas dimension in pixels.
pub const MIN_CANVAS_DIM: u32 = 1;
/// Maximum allowed canvas dimension in pixels.
pub const MAX_CANVAS_DIM: u32 = 8_192;

/// Minimum allowed DPR scale in basis points (`0.50x`).
pub const MIN_DPR_SCALE_BPS: u32 = 5_000;
/// Default DPR scale in basis points (`1.00x`).
pub const DEFAULT_DPR_SCALE_BPS: u32 = 10_000;
/// Maximum allowed DPR scale in basis points (`4.00x`).
pub const MAX_DPR_SCALE_BPS: u32 = 40_000;

/// Minimum allowed frame-step budget in microseconds (`1 ms`).
pub const MIN_FRAME_STEP_US: u64 = 1_000;
/// Default frame-step budget in microseconds (~60 Hz).
pub const DEFAULT_FRAME_STEP_US: u64 = 16_667;
/// Maximum allowed frame-step budget in microseconds (`100 ms`).
pub const MAX_FRAME_STEP_US: u64 = 100_000;

const BPS_ONE_X: u64 = DEFAULT_DPR_SCALE_BPS as u64;

/// Fail-closed validation errors for canvas dimensions, DPR scaling, and frame-step budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum RunnerBoundsError {
    #[error("canvas dimensions {width}x{height} outside {MIN_CANVAS_DIM}..={MAX_CANVAS_DIM}")]
    InvalidCanvasDimension { width: u32, height: u32 },
    #[error("DPR scale {dpr_bps} bps outside {MIN_DPR_SCALE_BPS}..={MAX_DPR_SCALE_BPS}")]
    DprScaleOutOfRange { dpr_bps: u32 },
    #[error("frame step {step_us} us outside {MIN_FRAME_STEP_US}..={MAX_FRAME_STEP_US}")]
    FrameStepOutOfRange { step_us: u64 },
}

/// Clamped logical and physical canvas metrics with overflow-safe pixel count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClampedCanvasMetrics {
    pub logical_width: u32,
    pub logical_height: u32,
    pub dpr_bps: u32,
    pub physical_width: u32,
    pub physical_height: u32,
    pub pixel_count_u64: u64,
}

/// Pure `const fn` clamp for `u32`.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Pure `const fn` clamp for `u64`.
#[must_use]
pub const fn clamp_u64(value: u64, lo: u64, hi: u64) -> u64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a canvas width or height into `[MIN_CANVAS_DIM, MAX_CANVAS_DIM]`.
#[must_use]
pub const fn clamp_canvas_dim(dim: u32) -> u32 {
    clamp_u32(dim, MIN_CANVAS_DIM, MAX_CANVAS_DIM)
}

/// Clamps logical canvas dimensions into a bounded [`WindowResolution`].
#[must_use]
pub const fn clamp_canvas_resolution(width: u32, height: u32) -> WindowResolution {
    WindowResolution::new(clamp_canvas_dim(width), clamp_canvas_dim(height))
}

/// Clamps DPR scaling in basis points into `[MIN_DPR_SCALE_BPS, MAX_DPR_SCALE_BPS]`.
#[must_use]
pub const fn clamp_dpr_scale_bps(raw_bps: u32) -> u32 {
    clamp_u32(raw_bps, MIN_DPR_SCALE_BPS, MAX_DPR_SCALE_BPS)
}

/// Clamps frame-step budget in microseconds into `[MIN_FRAME_STEP_US, MAX_FRAME_STEP_US]`.
#[must_use]
pub const fn clamp_frame_step_us(raw_us: u64) -> u64 {
    clamp_u64(raw_us, MIN_FRAME_STEP_US, MAX_FRAME_STEP_US)
}

/// Scales a clamped logical dimension by clamped DPR basis points, clamping physical output.
#[must_use]
pub const fn scale_canvas_dim_by_dpr_clamped(logical_dim: u32, raw_dpr_bps: u32) -> u32 {
    let dim = clamp_canvas_dim(logical_dim) as u64;
    let dpr = clamp_dpr_scale_bps(raw_dpr_bps) as u64;
    let scaled = (dim * dpr) / BPS_ONE_X;
    if scaled > MAX_CANVAS_DIM as u64 {
        MAX_CANVAS_DIM
    } else if scaled < MIN_CANVAS_DIM as u64 {
        MIN_CANVAS_DIM
    } else {
        scaled as u32
    }
}

/// Computes bounded logical and physical canvas metrics and exact `u64` pixel count.
#[must_use]
pub const fn compute_canvas_metrics_clamped(
    width: u32,
    height: u32,
    raw_dpr_bps: u32,
) -> ClampedCanvasMetrics {
    let logical_width = clamp_canvas_dim(width);
    let logical_height = clamp_canvas_dim(height);
    let dpr_bps = clamp_dpr_scale_bps(raw_dpr_bps);
    let physical_width = scale_canvas_dim_by_dpr_clamped(logical_width, dpr_bps);
    let physical_height = scale_canvas_dim_by_dpr_clamped(logical_height, dpr_bps);
    let pixel_count_u64 = (physical_width as u64) * (physical_height as u64);
    ClampedCanvasMetrics {
        logical_width,
        logical_height,
        dpr_bps,
        physical_width,
        physical_height,
        pixel_count_u64,
    }
}

/// Returns default desktop canvas metrics at `1.00x` DPR reusing `crate::profile` constants.
#[must_use]
pub const fn default_desktop_canvas_metrics() -> ClampedCanvasMetrics {
    compute_canvas_metrics_clamped(
        DEFAULT_DESKTOP_WIDTH,
        DEFAULT_DESKTOP_HEIGHT,
        DEFAULT_DPR_SCALE_BPS,
    )
}

/// Validates canvas dimensions, DPR scaling basis points, and frame-step budget fail-closed.
pub const fn validate_canvas_and_step_params(
    width: u32,
    height: u32,
    dpr_bps: u32,
    step_us: u64,
) -> Result<(ClampedCanvasMetrics, u64), RunnerBoundsError> {
    if width < MIN_CANVAS_DIM
        || width > MAX_CANVAS_DIM
        || height < MIN_CANVAS_DIM
        || height > MAX_CANVAS_DIM
    {
        return Err(RunnerBoundsError::InvalidCanvasDimension { width, height });
    }
    if dpr_bps < MIN_DPR_SCALE_BPS || dpr_bps > MAX_DPR_SCALE_BPS {
        return Err(RunnerBoundsError::DprScaleOutOfRange { dpr_bps });
    }
    if step_us < MIN_FRAME_STEP_US || step_us > MAX_FRAME_STEP_US {
        return Err(RunnerBoundsError::FrameStepOutOfRange { step_us });
    }
    Ok((
        compute_canvas_metrics_clamped(width, height, dpr_bps),
        step_us,
    ))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_canvas_dim_and_dpr_scaling_bounds() {
        let w: u32 = kani::any();
        let h: u32 = kani::any();
        let raw_dpr: u32 = kani::any();

        let metrics = compute_canvas_metrics_clamped(w, h, raw_dpr);
        assert!(metrics.logical_width >= MIN_CANVAS_DIM && metrics.logical_width <= MAX_CANVAS_DIM);
        assert!(
            metrics.logical_height >= MIN_CANVAS_DIM && metrics.logical_height <= MAX_CANVAS_DIM
        );
        assert!(metrics.dpr_bps >= MIN_DPR_SCALE_BPS && metrics.dpr_bps <= MAX_DPR_SCALE_BPS);
        assert!(
            metrics.physical_width >= MIN_CANVAS_DIM && metrics.physical_width <= MAX_CANVAS_DIM
        );
        assert!(
            metrics.physical_height >= MIN_CANVAS_DIM && metrics.physical_height <= MAX_CANVAS_DIM
        );
        assert!(
            metrics.pixel_count_u64
                == (metrics.physical_width as u64) * (metrics.physical_height as u64)
        );
        assert!(metrics.pixel_count_u64 <= (MAX_CANVAS_DIM as u64) * (MAX_CANVAS_DIM as u64));
        assert!(clamp_dpr_scale_bps(metrics.dpr_bps) == metrics.dpr_bps);
        assert!(clamp_canvas_dim(metrics.logical_width) == metrics.logical_width);
    }

    #[kani::proof]
    fn kani_frame_step_budget_clamping_and_validation() {
        let w: u32 = kani::any();
        let h: u32 = kani::any();
        let dpr: u32 = kani::any();
        let step_us: u64 = kani::any();

        let clamped_step = clamp_frame_step_us(step_us);
        assert!(clamped_step >= MIN_FRAME_STEP_US && clamped_step <= MAX_FRAME_STEP_US);
        assert!(clamp_frame_step_us(clamped_step) == clamped_step);

        match validate_canvas_and_step_params(w, h, dpr, step_us) {
            Ok((metrics, valid_step)) => {
                assert!(w >= MIN_CANVAS_DIM && w <= MAX_CANVAS_DIM);
                assert!(h >= MIN_CANVAS_DIM && h <= MAX_CANVAS_DIM);
                assert!(dpr >= MIN_DPR_SCALE_BPS && dpr <= MAX_DPR_SCALE_BPS);
                assert!(step_us >= MIN_FRAME_STEP_US && step_us <= MAX_FRAME_STEP_US);
                assert!(valid_step == step_us);
                assert!(metrics.logical_width == w && metrics.logical_height == h);
                assert!(metrics.dpr_bps == dpr);
            }
            Err(RunnerBoundsError::InvalidCanvasDimension { .. }) => {
                assert!(
                    w < MIN_CANVAS_DIM
                        || w > MAX_CANVAS_DIM
                        || h < MIN_CANVAS_DIM
                        || h > MAX_CANVAS_DIM
                );
            }
            Err(RunnerBoundsError::DprScaleOutOfRange { .. }) => {
                assert!(dpr < MIN_DPR_SCALE_BPS || dpr > MAX_DPR_SCALE_BPS);
            }
            Err(RunnerBoundsError::FrameStepOutOfRange { .. }) => {
                assert!(step_us < MIN_FRAME_STEP_US || step_us > MAX_FRAME_STEP_US);
            }
        }
    }
}
