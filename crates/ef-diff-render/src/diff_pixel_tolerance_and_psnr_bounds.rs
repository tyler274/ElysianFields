//! Pure-integer pixel-delta tolerance clamping, mismatch pixel conservation,
//! and overflow-safe error-budget basis-point checks for differential rendering.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::image_buffer::RgbaFrame;
use crate::metrics::RenderDiffThreshold;

/// Maximum per-channel delta for 8-bit sRGB pixels (`0..=255`).
pub const MAX_PIXEL_CHANNEL_DELTA: u8 = 255;

/// Basis-point denominator (`100.00% = 10_000 bps`).
pub const BPS_SCALE: u32 = 10_000;

/// Maximum pixel count accepted by bounded frame evaluation checks (`8K`-class).
pub const MAX_FRAME_PIXELS: u64 = 64_000_000;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const DIFF_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by pure-integer pixel tolerance and budget checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelBoundsError {
    /// Width and height multiplication produced zero pixels.
    EmptyFrame,
    /// Total pixel count exceeded [`MAX_FRAME_PIXELS`].
    PixelCountExceeded { total_pixels: u64, max_pixels: u64 },
    /// Frame dimensions did not match between reference and candidate buffers.
    FrameDimensionMismatch,
    /// Reference or candidate pixel slice length did not match declared dimensions.
    InvalidPixelBufferLength,
    /// `mismatch + matching` overflowed `u64` or did not equal `total_pixels`.
    PixelConservationMismatch {
        mismatch: u64,
        matching: u64,
        total_pixels: u64,
    },
    /// Computed mismatch error budget exceeded the caller's basis-point limit.
    ErrorBudgetExceeded { error_bps: u32, max_budget_bps: u32 },
}

/// Exact integer summary of a pixel-tolerance comparison between two frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelDiffSummary {
    /// Total pixel count evaluated (`width * height`).
    pub total_pixels: u64,
    /// Number of pixels whose maximum RGBA channel delta exceeded tolerance.
    pub mismatch_pixels: u64,
    /// Number of pixels whose maximum RGBA channel delta was within tolerance.
    pub matching_pixels: u64,
    /// Largest per-channel absolute delta observed across the entire frame.
    pub max_channel_delta: u8,
    /// Mismatch ratio expressed in basis points (`0..=10_000`).
    pub error_bps: u32,
}

impl PixelDiffSummary {
    /// Returns `true` iff `mismatch_pixels + matching_pixels == total_pixels`
    /// without integer overflow.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        match self.mismatch_pixels.checked_add(self.matching_pixels) {
            Some(sum) => sum == self.total_pixels,
            None => false,
        }
    }
}

/// Clamps a requested pixel-delta tolerance into `0..=cap` (and always `0..=255`).
#[must_use]
pub const fn clamp_pixel_delta_tolerance_pure(requested: u16, cap: u8) -> u8 {
    let cap_u16 = cap as u16;
    if requested > cap_u16 {
        cap
    } else {
        requested as u8
    }
}

/// Extracts the integer outlier channel-delta tolerance from a [`RenderDiffThreshold`].
#[must_use]
pub const fn tolerance_from_threshold(threshold: &RenderDiffThreshold) -> u8 {
    threshold.outlier_channel_delta
}

/// Returns the overflow-free absolute difference between two 8-bit channel values.
#[must_use]
pub const fn channel_abs_delta_pure(a: u8, b: u8) -> u8 {
    a.abs_diff(b)
}

/// Returns the maximum absolute channel delta across all four RGBA channels.
#[must_use]
pub const fn rgba_max_channel_delta_pure(a: [u8; 4], b: [u8; 4]) -> u8 {
    let dr = a[0].abs_diff(b[0]);
    let dg = a[1].abs_diff(b[1]);
    let db = a[2].abs_diff(b[2]);
    let da = a[3].abs_diff(b[3]);
    let m1 = if dr > dg { dr } else { dg };
    let m2 = if db > da { db } else { da };
    if m1 > m2 { m1 } else { m2 }
}

/// Returns `true` iff any RGBA channel differs by strictly more than `tolerance`.
#[must_use]
pub const fn pixel_exceeds_tolerance_pure(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
    rgba_max_channel_delta_pure(a, b) > tolerance
}

/// Computes `width * height` in `u64` and verifies `1..=MAX_FRAME_PIXELS`.
pub const fn checked_pixel_total_pure(width: u32, height: u32) -> Result<u64, PixelBoundsError> {
    let total = (width as u64) * (height as u64);
    if total == 0 {
        return Err(PixelBoundsError::EmptyFrame);
    }
    if total > MAX_FRAME_PIXELS {
        return Err(PixelBoundsError::PixelCountExceeded {
            total_pixels: total,
            max_pixels: MAX_FRAME_PIXELS,
        });
    }
    Ok(total)
}

/// Verifies `mismatch + matching == total_pixels` without integer overflow.
pub const fn validate_pixel_conservation_pure(
    mismatch: u64,
    matching: u64,
    total_pixels: u64,
) -> Result<u64, PixelBoundsError> {
    match mismatch.checked_add(matching) {
        Some(sum) if sum == total_pixels => Ok(sum),
        _ => Err(PixelBoundsError::PixelConservationMismatch {
            mismatch,
            matching,
            total_pixels,
        }),
    }
}

/// Computes `mismatch_pixels / total_pixels` in basis points (`0..=10_000`)
/// using overflow-free `u128` intermediate integer arithmetic.
///
/// Returns `0` when `total_pixels == 0` and clamps `mismatch_pixels > total_pixels`
/// to [`BPS_SCALE`].
#[must_use]
pub const fn error_budget_bps_pure(mismatch_pixels: u64, total_pixels: u64) -> u32 {
    if total_pixels == 0 {
        return 0;
    }
    let bounded = if mismatch_pixels > total_pixels {
        total_pixels
    } else {
        mismatch_pixels
    };
    let num = (bounded as u128) * (BPS_SCALE as u128);
    (num / (total_pixels as u128)) as u32
}

/// Validates that the computed mismatch ratio stays within `min(max_budget_bps, BPS_SCALE)`.
pub const fn validate_error_budget_pure(
    mismatch_pixels: u64,
    total_pixels: u64,
    max_budget_bps: u32,
) -> Result<u32, PixelBoundsError> {
    let error_bps = error_budget_bps_pure(mismatch_pixels, total_pixels);
    let clamped_budget = if max_budget_bps > BPS_SCALE {
        BPS_SCALE
    } else {
        max_budget_bps
    };
    if error_bps > clamped_budget {
        return Err(PixelBoundsError::ErrorBudgetExceeded {
            error_bps,
            max_budget_bps: clamped_budget,
        });
    }
    Ok(error_bps)
}

/// Evaluates pure-integer pixel tolerance, conservation, and basis-point error
/// budget across two [`RgbaFrame`] buffers.
pub fn evaluate_frame_pixel_bounds(
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
    tolerance: u8,
    max_budget_bps: u32,
) -> Result<PixelDiffSummary, PixelBoundsError> {
    if reference.width != candidate.width || reference.height != candidate.height {
        return Err(PixelBoundsError::FrameDimensionMismatch);
    }
    let total_pixels = checked_pixel_total_pure(reference.width, reference.height)?;
    if (reference.pixels.len() as u64) != total_pixels
        || (candidate.pixels.len() as u64) != total_pixels
    {
        return Err(PixelBoundsError::InvalidPixelBufferLength);
    }

    let mut mismatch_pixels: u64 = 0;
    let mut matching_pixels: u64 = 0;
    let mut max_channel_delta: u8 = 0;
    for (&ref_px, &cand_px) in reference.pixels.iter().zip(candidate.pixels.iter()) {
        let delta = rgba_max_channel_delta_pure(ref_px, cand_px);
        if delta > max_channel_delta {
            max_channel_delta = delta;
        }
        if delta > tolerance {
            mismatch_pixels = mismatch_pixels.saturating_add(1);
        } else {
            matching_pixels = matching_pixels.saturating_add(1);
        }
    }

    validate_pixel_conservation_pure(mismatch_pixels, matching_pixels, total_pixels)?;
    let error_bps = validate_error_budget_pure(mismatch_pixels, total_pixels, max_budget_bps)?;

    Ok(PixelDiffSummary {
        total_pixels,
        mismatch_pixels,
        matching_pixels,
        max_channel_delta,
        error_bps,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        BPS_SCALE, MAX_PIXEL_CHANNEL_DELTA, clamp_pixel_delta_tolerance_pure,
        error_budget_bps_pure, pixel_exceeds_tolerance_pure, rgba_max_channel_delta_pure,
        validate_error_budget_pure, validate_pixel_conservation_pure,
    };

    #[kani::proof]
    fn kani_pixel_tolerance_clamp_and_channel_delta_bounds() {
        let requested: u16 = kani::any();
        let cap: u8 = kani::any();
        let a: [u8; 4] = kani::any();
        let b: [u8; 4] = kani::any();

        let tol = clamp_pixel_delta_tolerance_pure(requested, cap);
        assert!(tol <= cap);
        assert!(tol <= MAX_PIXEL_CHANNEL_DELTA);
        let expected_tol = if requested > (cap as u16) {
            cap
        } else {
            requested as u8
        };
        assert_eq!(tol, expected_tol);

        let delta_ab = rgba_max_channel_delta_pure(a, b);
        let delta_ba = rgba_max_channel_delta_pure(b, a);
        assert_eq!(delta_ab, delta_ba);
        assert_eq!(rgba_max_channel_delta_pure(a, a), 0);
        assert!(!pixel_exceeds_tolerance_pure(a, a, tol));
        assert!(!pixel_exceeds_tolerance_pure(a, b, MAX_PIXEL_CHANNEL_DELTA));
    }

    #[kani::proof]
    fn kani_pixel_conservation_and_error_budget_bps_bounds() {
        let mismatch: u64 = kani::any();
        let matching: u64 = kani::any();
        let total_pixels: u64 = kani::any();
        let max_budget_bps: u32 = kani::any();

        let conserved = validate_pixel_conservation_pure(mismatch, matching, total_pixels);
        assert_eq!(
            conserved.is_ok(),
            mismatch.checked_add(matching) == Some(total_pixels)
        );

        let bps = error_budget_bps_pure(mismatch, total_pixels);
        assert!(bps <= BPS_SCALE);
        assert_eq!(error_budget_bps_pure(0, total_pixels), 0);
        if total_pixels > 0 {
            assert_eq!(error_budget_bps_pure(total_pixels, total_pixels), BPS_SCALE);
        } else {
            assert_eq!(bps, 0);
        }

        let clamped_budget = if max_budget_bps > BPS_SCALE {
            BPS_SCALE
        } else {
            max_budget_bps
        };
        assert_eq!(
            validate_error_budget_pure(mismatch, total_pixels, max_budget_bps).is_ok(),
            bps <= clamped_budget
        );
    }
}
