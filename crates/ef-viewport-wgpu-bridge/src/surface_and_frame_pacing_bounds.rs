//! WebGPU-safe surface width/height clamping, overflow-safe pixel count sizing,
//! and pure-integer frame-pacing FPS / microsecond budget clamping.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Minimum allowed surface dimension in pixels.
pub const MIN_SURFACE_DIM: u32 = 1;

/// WebGPU guaranteed maximum 2D surface dimension in pixels.
pub const MAX_SURFACE_DIM: u32 = 8_192;

/// Minimum supported frame-pacing target FPS.
pub const MIN_TARGET_FPS: u32 = 15;

/// Maximum supported frame-pacing target FPS.
pub const MAX_TARGET_FPS: u32 = 240;

/// Default frame-pacing target FPS.
pub const DEFAULT_TARGET_FPS: u32 = 60;

/// Microseconds per second (`1_000_000`).
pub const MICROS_PER_SECOND: u64 = 1_000_000;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const VIEWPORT_WGPU_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by surface sizing and frame-pacing bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfacePacingBoundsError {
    #[error("surface {axis} dimension must be at least 1 pixel")]
    ZeroSurfaceDim { axis: char },
    #[error("surface {axis} dimension {value} exceeds maximum {max}")]
    SurfaceDimTooLarge { axis: char, value: u32, max: u32 },
    #[error("surface pixel count overflows u64")]
    PixelCountOverflow,
}

/// Clamps a single surface dimension strictly inside `MIN_SURFACE_DIM..=MAX_SURFACE_DIM`.
#[must_use]
pub const fn clamp_surface_dim_pure(raw_dim: u32) -> u32 {
    if raw_dim < MIN_SURFACE_DIM {
        MIN_SURFACE_DIM
    } else if raw_dim > MAX_SURFACE_DIM {
        MAX_SURFACE_DIM
    } else {
        raw_dim
    }
}

/// Clamps a `(width, height)` surface size strictly inside WebGPU-safe limits.
#[must_use]
pub const fn clamp_surface_size_pure(width: u32, height: u32) -> (u32, u32) {
    (
        clamp_surface_dim_pure(width),
        clamp_surface_dim_pure(height),
    )
}

/// Validates that both surface dimensions lie strictly inside `1..=MAX_SURFACE_DIM`.
pub const fn validate_surface_size_pure(
    width: u32,
    height: u32,
) -> Result<(u32, u32), SurfacePacingBoundsError> {
    if width < MIN_SURFACE_DIM {
        return Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'W' });
    }
    if width > MAX_SURFACE_DIM {
        return Err(SurfacePacingBoundsError::SurfaceDimTooLarge {
            axis: 'W',
            value: width,
            max: MAX_SURFACE_DIM,
        });
    }
    if height < MIN_SURFACE_DIM {
        return Err(SurfacePacingBoundsError::ZeroSurfaceDim { axis: 'H' });
    }
    if height > MAX_SURFACE_DIM {
        return Err(SurfacePacingBoundsError::SurfaceDimTooLarge {
            axis: 'H',
            value: height,
            max: MAX_SURFACE_DIM,
        });
    }
    Ok((width, height))
}

/// Validates surface dimensions and computes exact overflow-safe pixel count.
pub const fn checked_surface_pixel_count_pure(
    width: u32,
    height: u32,
) -> Result<u64, SurfacePacingBoundsError> {
    if let Err(err) = validate_surface_size_pure(width, height) {
        return Err(err);
    }
    match (width as u64).checked_mul(height as u64) {
        Some(count) => Ok(count),
        None => Err(SurfacePacingBoundsError::PixelCountOverflow),
    }
}

/// Clamps a target frame rate strictly inside `MIN_TARGET_FPS..=MAX_TARGET_FPS`.
#[must_use]
pub const fn clamp_target_fps_pure(raw_fps: u32) -> u32 {
    if raw_fps < MIN_TARGET_FPS {
        MIN_TARGET_FPS
    } else if raw_fps > MAX_TARGET_FPS {
        MAX_TARGET_FPS
    } else {
        raw_fps
    }
}

/// Computes the integer microsecond frame budget corresponding to `clamp_target_fps_pure(raw_fps)`.
#[must_use]
pub const fn frame_budget_us_for_fps_pure(raw_fps: u32) -> u64 {
    let fps = clamp_target_fps_pure(raw_fps) as u64;
    MICROS_PER_SECOND / fps
}

/// Returns `true` when `frame_time_us` stays within the clamped FPS pacing budget.
#[must_use]
pub const fn is_frame_within_pacing_budget_pure(frame_time_us: u64, target_fps: u32) -> bool {
    frame_time_us <= frame_budget_us_for_fps_pure(target_fps)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that surface clamping bounds dimensions within
    /// `1..=MAX_SURFACE_DIM` and checked pixel counting never overflows `u64`.
    #[kani::proof]
    fn proof_surface_dims_and_pixel_count_bounded() {
        let w: u32 = kani::any();
        let h: u32 = kani::any();

        let (cw, ch) = clamp_surface_size_pure(w, h);
        assert!(cw >= MIN_SURFACE_DIM && cw <= MAX_SURFACE_DIM);
        assert!(ch >= MIN_SURFACE_DIM && ch <= MAX_SURFACE_DIM);

        let max_pixels = (MAX_SURFACE_DIM as u64) * (MAX_SURFACE_DIM as u64);
        match checked_surface_pixel_count_pure(w, h) {
            Ok(px) => {
                assert!(w >= MIN_SURFACE_DIM && w <= MAX_SURFACE_DIM);
                assert!(h >= MIN_SURFACE_DIM && h <= MAX_SURFACE_DIM);
                assert!(px >= 1 && px <= max_pixels);
            }
            Err(_) => {
                assert!(
                    w < MIN_SURFACE_DIM
                        || w > MAX_SURFACE_DIM
                        || h < MIN_SURFACE_DIM
                        || h > MAX_SURFACE_DIM
                );
            }
        }
    }

    /// Proves unconditionally that FPS clamping and microsecond frame budget
    /// derivation are bounded and anti-monotonic (`fps_a <= fps_b => budget_a >= budget_b`).
    #[kani::proof]
    fn proof_frame_pacing_fps_and_us_budget_monotonic() {
        let fps_a: u32 = kani::any();
        let fps_b: u32 = kani::any();

        let ca = clamp_target_fps_pure(fps_a);
        let cb = clamp_target_fps_pure(fps_b);
        assert!(ca >= MIN_TARGET_FPS && ca <= MAX_TARGET_FPS);
        assert!(cb >= MIN_TARGET_FPS && cb <= MAX_TARGET_FPS);

        let ba = frame_budget_us_for_fps_pure(fps_a);
        let bb = frame_budget_us_for_fps_pure(fps_b);
        assert!(ba >= MICROS_PER_SECOND / (MAX_TARGET_FPS as u64));
        assert!(ba <= MICROS_PER_SECOND / (MIN_TARGET_FPS as u64));
        if ca <= cb {
            assert!(ba >= bb);
        }
    }
}
