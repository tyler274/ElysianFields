#![forbid(unsafe_code)]
//! Pure-integer centi-dB PSNR threshold clamping, monotonic PSNR floor ratcheting,
//! and overflow-safe crop/comparison rectangle containment bounds for `ef-gpu-golden`.
//!
//! Zero floats, zero unordered maps, zero clocks, zero randomness, zero local hash
//! helpers, and `wasm32`-clean. Reuses `crate::ratchet::GOLDEN_MANIFEST_SCHEMA_VERSION`.

use thiserror::Error;

use crate::ratchet::GOLDEN_MANIFEST_SCHEMA_VERSION;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const GPU_GOLDEN_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Expected golden manifest schema version, reused from `crate::ratchet`.
pub const EXPECTED_GOLDEN_SCHEMA_VERSION: u32 = GOLDEN_MANIFEST_SCHEMA_VERSION;

/// Minimum PSNR threshold in integer centi-decibels (`0.00 dB`).
pub const MIN_PSNR_THRESHOLD_CDB: u32 = 0;
/// Default PSNR threshold in integer centi-decibels (`35.00 dB`).
pub const DEFAULT_PSNR_THRESHOLD_CDB: u32 = 3_500;
/// Maximum PSNR threshold in integer centi-decibels (`100.00 dB`).
pub const MAX_PSNR_THRESHOLD_CDB: u32 = 10_000;

/// Minimum allowed golden image dimension in pixels.
pub const MIN_GOLDEN_IMAGE_DIM: u32 = 1;
/// Maximum allowed golden image dimension in pixels (`1..=1024`).
pub const MAX_GOLDEN_IMAGE_DIM: u32 = 1_024;

/// Integer pixel rectangle for golden crop and region-comparison checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldenRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl GoldenRect {
    /// Constructs a new pixel rectangle.
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Computes exact area in `u64` without overflow.
    #[must_use]
    pub const fn area_u64(self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }
}

/// Validated non-zero golden image dimensions bounded within `1..=MAX_GOLDEN_IMAGE_DIM`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldenImageDimensions {
    width: u32,
    height: u32,
}

impl GoldenImageDimensions {
    /// Validates arbitrary width/height dimensions fail-closed.
    pub const fn new(width: u32, height: u32) -> Result<Self, GoldenBoundsError> {
        validate_golden_image_dims(width, height)
    }

    /// Validates square golden capture dimensions fail-closed.
    pub const fn square(resolution: u32) -> Result<Self, GoldenBoundsError> {
        validate_golden_image_dims(resolution, resolution)
    }

    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }

    /// Computes exact total pixel count in `u64` without overflow.
    #[must_use]
    pub const fn pixel_count_u64(self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }
}

/// Fail-closed validation errors for integer PSNR thresholds and pixel rectangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum GoldenBoundsError {
    #[error("golden image dimensions must be non-zero, got {width}x{height}")]
    ZeroImageDimension { width: u32, height: u32 },
    #[error("golden image dimensions {width}x{height} exceed max {max_dim}")]
    ImageDimensionTooLarge {
        width: u32,
        height: u32,
        max_dim: u32,
    },
    #[error("golden rect dimensions must be non-zero, got {width}x{height}")]
    ZeroRectDimension { width: u32, height: u32 },
    #[error("golden rect overflow: origin=({x},{y}), size={width}x{height}")]
    RectCoordinateOverflow {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    #[error("golden rect ({rect_right},{rect_bottom}) exceeds image ({img_width},{img_height})")]
    RectOutOfBounds {
        rect_right: u32,
        rect_bottom: u32,
        img_width: u32,
        img_height: u32,
    },
    #[error("PSNR {observed_cdb} cDB is below required threshold {floor_cdb} cDB")]
    PsnrBelowThreshold { observed_cdb: u32, floor_cdb: u32 },
    #[error("PSNR ratchet regression: previous floor {previous_cdb} cDB, next {next_cdb} cDB")]
    PsnrFloorRegression { previous_cdb: u32, next_cdb: u32 },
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

/// Clamps an integer centi-dB PSNR threshold into `[MIN_PSNR_THRESHOLD_CDB, MAX_PSNR_THRESHOLD_CDB]`.
#[must_use]
pub const fn clamp_psnr_threshold_cdb(requested_cdb: u32) -> u32 {
    clamp_u32(
        requested_cdb,
        MIN_PSNR_THRESHOLD_CDB,
        MAX_PSNR_THRESHOLD_CDB,
    )
}

/// Checks whether a clamped observed centi-dB PSNR value meets the clamped floor threshold.
pub const fn check_psnr_meets_threshold(
    observed_cdb: u32,
    floor_cdb: u32,
) -> Result<u32, GoldenBoundsError> {
    let observed = clamp_psnr_threshold_cdb(observed_cdb);
    let floor = clamp_psnr_threshold_cdb(floor_cdb);
    if observed < floor {
        return Err(GoldenBoundsError::PsnrBelowThreshold {
            observed_cdb: observed,
            floor_cdb: floor,
        });
    }
    Ok(observed)
}

/// Monotonically advances a centi-dB PSNR floor, rejecting any regression below `previous_floor_cdb`.
pub const fn ratchet_psnr_floor_cdb(
    previous_floor_cdb: u32,
    observed_cdb: u32,
) -> Result<u32, GoldenBoundsError> {
    let previous = clamp_psnr_threshold_cdb(previous_floor_cdb);
    let observed = clamp_psnr_threshold_cdb(observed_cdb);
    if observed < previous {
        return Err(GoldenBoundsError::PsnrFloorRegression {
            previous_cdb: previous,
            next_cdb: observed,
        });
    }
    Ok(observed)
}

/// Validates golden image dimensions fail-closed against zero and `MAX_GOLDEN_IMAGE_DIM`.
pub const fn validate_golden_image_dims(
    width: u32,
    height: u32,
) -> Result<GoldenImageDimensions, GoldenBoundsError> {
    if width < MIN_GOLDEN_IMAGE_DIM || height < MIN_GOLDEN_IMAGE_DIM {
        return Err(GoldenBoundsError::ZeroImageDimension { width, height });
    }
    if width > MAX_GOLDEN_IMAGE_DIM || height > MAX_GOLDEN_IMAGE_DIM {
        return Err(GoldenBoundsError::ImageDimensionTooLarge {
            width,
            height,
            max_dim: MAX_GOLDEN_IMAGE_DIM,
        });
    }
    Ok(GoldenImageDimensions { width, height })
}

/// Validates that `rect` is non-zero, overflow-free, and strictly contained within `img_width x img_height`.
pub const fn validate_rect_in_image(
    rect: GoldenRect,
    img_width: u32,
    img_height: u32,
) -> Result<GoldenRect, GoldenBoundsError> {
    let dims = match validate_golden_image_dims(img_width, img_height) {
        Ok(d) => d,
        Err(err) => return Err(err),
    };
    if rect.width == 0 || rect.height == 0 {
        return Err(GoldenBoundsError::ZeroRectDimension {
            width: rect.width,
            height: rect.height,
        });
    }
    let rect_right = match rect.x.checked_add(rect.width) {
        Some(right) => right,
        None => {
            return Err(GoldenBoundsError::RectCoordinateOverflow {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            });
        }
    };
    let rect_bottom = match rect.y.checked_add(rect.height) {
        Some(bottom) => bottom,
        None => {
            return Err(GoldenBoundsError::RectCoordinateOverflow {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            });
        }
    };
    if rect_right > dims.width || rect_bottom > dims.height {
        return Err(GoldenBoundsError::RectOutOfBounds {
            rect_right,
            rect_bottom,
            img_width: dims.width,
            img_height: dims.height,
        });
    }
    Ok(rect)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_psnr_threshold_clamp_and_monotonic_ratchet() {
        let raw_obs: u32 = kani::any();
        let raw_floor: u32 = kani::any();

        let obs = clamp_psnr_threshold_cdb(raw_obs);
        let floor = clamp_psnr_threshold_cdb(raw_floor);
        assert!(obs <= MAX_PSNR_THRESHOLD_CDB);
        assert!(floor <= MAX_PSNR_THRESHOLD_CDB);
        assert!(clamp_psnr_threshold_cdb(obs) == obs);
        assert!(clamp_psnr_threshold_cdb(floor) == floor);

        let check = check_psnr_meets_threshold(raw_obs, raw_floor);
        assert!(check.is_ok() == (obs >= floor));
        if let Ok(accepted) = check {
            assert!(accepted == obs);
        }

        let ratchet = ratchet_psnr_floor_cdb(raw_floor, raw_obs);
        assert!(ratchet.is_ok() == (obs >= floor));
        if let Ok(next_floor) = ratchet {
            assert!(next_floor >= floor);
            assert!(next_floor <= MAX_PSNR_THRESHOLD_CDB);
        }
    }

    #[kani::proof]
    fn kani_rect_containment_overflow_safe_and_nonzero() {
        let x: u32 = kani::any();
        let y: u32 = kani::any();
        let rw: u32 = kani::any();
        let rh: u32 = kani::any();
        let iw: u32 = kani::any();
        let ih: u32 = kani::any();
        let rect = GoldenRect::new(x, y, rw, rh);

        match validate_rect_in_image(rect, iw, ih) {
            Ok(valid) => {
                assert!(iw >= MIN_GOLDEN_IMAGE_DIM && iw <= MAX_GOLDEN_IMAGE_DIM);
                assert!(ih >= MIN_GOLDEN_IMAGE_DIM && ih <= MAX_GOLDEN_IMAGE_DIM);
                assert!(valid.width > 0 && valid.height > 0);
                let right = valid.x.checked_add(valid.width);
                let bottom = valid.y.checked_add(valid.height);
                assert!(right.is_some() && bottom.is_some());
                assert!(right.unwrap() <= iw);
                assert!(bottom.unwrap() <= ih);
                assert!(valid.area_u64() <= (iw as u64) * (ih as u64));
            }
            Err(GoldenBoundsError::ZeroImageDimension { .. }) => {
                assert!(iw == 0 || ih == 0);
            }
            Err(GoldenBoundsError::ImageDimensionTooLarge { .. }) => {
                assert!(iw > MAX_GOLDEN_IMAGE_DIM || ih > MAX_GOLDEN_IMAGE_DIM);
            }
            Err(GoldenBoundsError::ZeroRectDimension { .. }) => {
                assert!(rw == 0 || rh == 0);
            }
            Err(GoldenBoundsError::RectCoordinateOverflow { .. }) => {
                assert!(x.checked_add(rw).is_none() || y.checked_add(rh).is_none());
            }
            Err(GoldenBoundsError::RectOutOfBounds {
                rect_right,
                rect_bottom,
                ..
            }) => {
                assert!(rect_right > iw || rect_bottom > ih);
            }
            Err(_) => unreachable!(),
        }
    }
}
