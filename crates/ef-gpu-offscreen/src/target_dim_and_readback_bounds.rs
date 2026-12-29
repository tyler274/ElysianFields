#![forbid(unsafe_code)]
//! Pure-integer offscreen render-target dimension, WebGPU 256-byte row-pitch
//! alignment, and checked readback byte-budget bounds.

use crate::harness::{CANONICAL_CAPTURE_SIZE, MAX_OFFSCREEN_DIMENSION};

/// Minimum allowed offscreen render-target dimension along either axis.
pub const MIN_TARGET_DIM: u32 = 1;

/// Maximum allowed offscreen render-target dimension along either axis.
pub const MAX_TARGET_DIM: u32 = MAX_OFFSCREEN_DIMENSION;

/// Default canonical square offscreen render-target dimension.
pub const DEFAULT_TARGET_DIM: u32 = CANONICAL_CAPTURE_SIZE;

/// Minimum supported bytes per pixel (single 8-bit channel).
pub const MIN_BYTES_PER_PIXEL: u32 = 1;

/// Default bytes per pixel (tightly packed RGBA8).
pub const DEFAULT_BYTES_PER_PIXEL: u32 = 4;

/// Maximum supported bytes per pixel (RGBA32F / 128-bit texel).
pub const MAX_BYTES_PER_PIXEL: u32 = 16;

/// Required WebGPU `COPY_BYTES_PER_ROW_ALIGNMENT` in bytes.
pub const COPY_BYTES_PER_ROW_ALIGNMENT: u64 = 256;

/// Maximum allowed aligned readback buffer size in bytes (64 MiB).
pub const MAX_READBACK_BYTES: u64 =
    (MAX_TARGET_DIM as u64) * (MAX_TARGET_DIM as u64) * (MAX_BYTES_PER_PIXEL as u64);

/// Number of unconditional Kani verification harnesses exported by this module.
pub const OFFSCREEN_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors returned by pure offscreen dimension and readback validators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetReadbackBoundError {
    /// Width or height fell outside `MIN_TARGET_DIM..=MAX_TARGET_DIM`.
    InvalidDimension { width: u32, height: u32 },
    /// Bytes per pixel fell outside `MIN_BYTES_PER_PIXEL..=MAX_BYTES_PER_PIXEL`.
    InvalidBytesPerPixel { bytes_per_pixel: u32 },
    /// Checked integer arithmetic overflowed while computing row pitch or total bytes.
    ArithmeticOverflow,
    /// Aligned readback byte size exceeded `MAX_READBACK_BYTES`.
    ReadbackBudgetExceeded { required_bytes: u64, max_bytes: u64 },
    /// Row pitch was not a multiple of `COPY_BYTES_PER_ROW_ALIGNMENT`.
    UnalignedRowPitch { row_pitch_bytes: u64 },
}

/// Validated WebGPU-compliant offscreen readback buffer layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffscreenReadbackLayout {
    /// Validated width in pixels.
    pub width: u32,
    /// Validated height in pixels.
    pub height: u32,
    /// Validated bytes per pixel.
    pub bytes_per_pixel: u32,
    /// Tightly packed row size in bytes (`width * bytes_per_pixel`).
    pub unpadded_row_bytes: u64,
    /// Row pitch rounded up to a multiple of `COPY_BYTES_PER_ROW_ALIGNMENT`.
    pub padded_row_bytes: u64,
    /// Total readback byte size (`padded_row_bytes * height`).
    pub total_readback_bytes: u64,
}

/// Clamp a single render-target dimension into `MIN_TARGET_DIM..=MAX_TARGET_DIM`.
#[must_use]
pub const fn clamp_target_dim_pure(dim: u32) -> u32 {
    if dim < MIN_TARGET_DIM {
        MIN_TARGET_DIM
    } else if dim > MAX_TARGET_DIM {
        MAX_TARGET_DIM
    } else {
        dim
    }
}

/// Validate that a single render-target dimension lies in `MIN_TARGET_DIM..=MAX_TARGET_DIM`.
pub const fn validate_target_dim_pure(dim: u32) -> Result<u32, TargetReadbackBoundError> {
    if dim < MIN_TARGET_DIM || dim > MAX_TARGET_DIM {
        Err(TargetReadbackBoundError::InvalidDimension {
            width: dim,
            height: dim,
        })
    } else {
        Ok(dim)
    }
}

/// Validate that both render-target dimensions lie in `MIN_TARGET_DIM..=MAX_TARGET_DIM`.
pub const fn validate_target_dims_pure(
    width: u32,
    height: u32,
) -> Result<(u32, u32), TargetReadbackBoundError> {
    if width < MIN_TARGET_DIM
        || width > MAX_TARGET_DIM
        || height < MIN_TARGET_DIM
        || height > MAX_TARGET_DIM
    {
        Err(TargetReadbackBoundError::InvalidDimension { width, height })
    } else {
        Ok((width, height))
    }
}

/// Clamp bytes per pixel into `MIN_BYTES_PER_PIXEL..=MAX_BYTES_PER_PIXEL`.
#[must_use]
pub const fn clamp_bytes_per_pixel_pure(bytes_per_pixel: u32) -> u32 {
    if bytes_per_pixel < MIN_BYTES_PER_PIXEL {
        MIN_BYTES_PER_PIXEL
    } else if bytes_per_pixel > MAX_BYTES_PER_PIXEL {
        MAX_BYTES_PER_PIXEL
    } else {
        bytes_per_pixel
    }
}

/// Validate that bytes per pixel lies in `MIN_BYTES_PER_PIXEL..=MAX_BYTES_PER_PIXEL`.
pub const fn validate_bytes_per_pixel_pure(
    bytes_per_pixel: u32,
) -> Result<u32, TargetReadbackBoundError> {
    if bytes_per_pixel < MIN_BYTES_PER_PIXEL || bytes_per_pixel > MAX_BYTES_PER_PIXEL {
        Err(TargetReadbackBoundError::InvalidBytesPerPixel { bytes_per_pixel })
    } else {
        Ok(bytes_per_pixel)
    }
}

/// Round an unpadded row byte length up to the next multiple of 256 bytes,
/// returning `None` on `u64` overflow.
#[must_use]
pub const fn align_row_pitch_256_checked_pure(unpadded_row_bytes: u64) -> Option<u64> {
    let mask = COPY_BYTES_PER_ROW_ALIGNMENT - 1;
    match unpadded_row_bytes.checked_add(mask) {
        Some(sum) => Some(sum & !mask),
        None => None,
    }
}

/// Compute and strictly validate an offscreen readback layout against dimension,
/// bytes-per-pixel, 256-byte row-pitch alignment, and `MAX_READBACK_BYTES` limits.
pub const fn compute_readback_layout_pure(
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
) -> Result<OffscreenReadbackLayout, TargetReadbackBoundError> {
    let (w, h) = match validate_target_dims_pure(width, height) {
        Ok(pair) => pair,
        Err(err) => return Err(err),
    };
    let bpp = match validate_bytes_per_pixel_pure(bytes_per_pixel) {
        Ok(v) => v,
        Err(err) => return Err(err),
    };
    let unpadded_row_bytes = match (w as u64).checked_mul(bpp as u64) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    let padded_row_bytes = match align_row_pitch_256_checked_pure(unpadded_row_bytes) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    let total_readback_bytes = match padded_row_bytes.checked_mul(h as u64) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    if total_readback_bytes > MAX_READBACK_BYTES {
        return Err(TargetReadbackBoundError::ReadbackBudgetExceeded {
            required_bytes: total_readback_bytes,
            max_bytes: MAX_READBACK_BYTES,
        });
    }
    Ok(OffscreenReadbackLayout {
        width: w,
        height: h,
        bytes_per_pixel: bpp,
        unpadded_row_bytes,
        padded_row_bytes,
        total_readback_bytes,
    })
}

/// Clamp dimensions and bytes per pixel into valid bounds before computing a
/// WebGPU-compliant offscreen readback layout.
pub const fn compute_clamped_readback_layout_pure(
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
) -> Result<OffscreenReadbackLayout, TargetReadbackBoundError> {
    compute_readback_layout_pure(
        clamp_target_dim_pure(width),
        clamp_target_dim_pure(height),
        clamp_bytes_per_pixel_pure(bytes_per_pixel),
    )
}

/// Verify every invariant on an [`OffscreenReadbackLayout`].
pub const fn validate_readback_layout_pure(
    layout: OffscreenReadbackLayout,
) -> Result<(), TargetReadbackBoundError> {
    if let Err(err) = validate_target_dims_pure(layout.width, layout.height) {
        return Err(err);
    }
    if let Err(err) = validate_bytes_per_pixel_pure(layout.bytes_per_pixel) {
        return Err(err);
    }
    let expected_unpadded = match (layout.width as u64).checked_mul(layout.bytes_per_pixel as u64) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    if layout.unpadded_row_bytes != expected_unpadded {
        return Err(TargetReadbackBoundError::ArithmeticOverflow);
    }
    if !layout
        .padded_row_bytes
        .is_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
    {
        return Err(TargetReadbackBoundError::UnalignedRowPitch {
            row_pitch_bytes: layout.padded_row_bytes,
        });
    }
    let expected_padded = match align_row_pitch_256_checked_pure(expected_unpadded) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    if layout.padded_row_bytes != expected_padded {
        return Err(TargetReadbackBoundError::UnalignedRowPitch {
            row_pitch_bytes: layout.padded_row_bytes,
        });
    }
    let expected_total = match layout.padded_row_bytes.checked_mul(layout.height as u64) {
        Some(v) => v,
        None => return Err(TargetReadbackBoundError::ArithmeticOverflow),
    };
    if layout.total_readback_bytes != expected_total {
        return Err(TargetReadbackBoundError::ArithmeticOverflow);
    }
    if layout.total_readback_bytes > MAX_READBACK_BYTES {
        return Err(TargetReadbackBoundError::ReadbackBudgetExceeded {
            required_bytes: layout.total_readback_bytes,
            max_bytes: MAX_READBACK_BYTES,
        });
    }
    Ok(())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_target_dim_and_row_pitch_256_alignment_bounds() {
        let raw_dim: u32 = kani::any();
        let clamped_dim = clamp_target_dim_pure(raw_dim);
        assert!(clamped_dim >= MIN_TARGET_DIM && clamped_dim <= MAX_TARGET_DIM);
        assert!(validate_target_dim_pure(clamped_dim).is_ok());

        let raw_bpp: u32 = kani::any();
        let clamped_bpp = clamp_bytes_per_pixel_pure(raw_bpp);
        assert!(clamped_bpp >= MIN_BYTES_PER_PIXEL && clamped_bpp <= MAX_BYTES_PER_PIXEL);
        assert!(validate_bytes_per_pixel_pure(clamped_bpp).is_ok());

        let raw_row_bytes: u64 = kani::any();
        let max_alignable = u64::MAX - (COPY_BYTES_PER_ROW_ALIGNMENT - 1);
        match align_row_pitch_256_checked_pure(raw_row_bytes) {
            Some(padded) => {
                assert!(raw_row_bytes <= max_alignable);
                assert!(padded >= raw_row_bytes);
                assert!(padded - raw_row_bytes < COPY_BYTES_PER_ROW_ALIGNMENT);
                assert!(padded.is_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT));
            }
            None => {
                assert!(raw_row_bytes > max_alignable);
            }
        }
    }

    #[kani::proof]
    fn kani_checked_readback_byte_budget_bounds() {
        let raw_w: u32 = kani::any();
        let raw_h: u32 = kani::any();
        let raw_bpp: u32 = kani::any();

        let layout = compute_clamped_readback_layout_pure(raw_w, raw_h, raw_bpp)
            .expect("clamped inputs must always fit inside MAX_READBACK_BYTES");

        assert!(layout.width >= MIN_TARGET_DIM && layout.width <= MAX_TARGET_DIM);
        assert!(layout.height >= MIN_TARGET_DIM && layout.height <= MAX_TARGET_DIM);
        assert!(
            layout.bytes_per_pixel >= MIN_BYTES_PER_PIXEL
                && layout.bytes_per_pixel <= MAX_BYTES_PER_PIXEL
        );
        assert!(layout.padded_row_bytes >= layout.unpadded_row_bytes);
        assert!(
            layout
                .padded_row_bytes
                .is_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
        );
        assert!(layout.total_readback_bytes == layout.padded_row_bytes * u64::from(layout.height));
        assert!(layout.total_readback_bytes <= MAX_READBACK_BYTES);
        assert!(validate_readback_layout_pure(layout).is_ok());
    }
}
