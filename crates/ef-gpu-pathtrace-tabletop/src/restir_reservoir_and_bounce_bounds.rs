//! Pure-integer ReSTIR temporal M-cap clamping, ray-bounce depth clamping, and
//! overflow-safe VRAM tile-buffer byte-size bounds for `ef-gpu-pathtrace-tabletop`.
//!
//! Crate-root `#![forbid(unsafe_code)]` applies. Zero floats, zero unordered maps,
//! zero clocks, zero randomness, zero local hash helpers, and `wasm32`-clean.
//! Reuses `crate::error::MAX_PATHTRACE_DIMENSION` and `crate::gpu_ctx::ARENA_ALIGNMENT_BYTES`.

use thiserror::Error;

use crate::error::MAX_PATHTRACE_DIMENSION;
use crate::gpu_ctx::ARENA_ALIGNMENT_BYTES;

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const PATHTRACE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Minimum ReSTIR temporal reservoir history weight cap (`M`).
pub const MIN_RESTIR_M_CAP: u32 = 1;
/// Default ReSTIR temporal reservoir history weight cap (`M`).
pub const DEFAULT_RESTIR_M_CAP: u32 = 20;
/// Maximum permitted ReSTIR temporal reservoir history weight cap (`M`).
pub const MAX_RESTIR_M_CAP: u32 = 64;

/// Minimum path-tracer ray-bounce depth.
pub const MIN_RAY_BOUNCES: u32 = 1;
/// Default path-tracer ray-bounce depth.
pub const DEFAULT_RAY_BOUNCES: u32 = 4;
/// Maximum permitted path-tracer ray-bounce depth.
pub const MAX_RAY_BOUNCES: u32 = 16;

/// Maximum allowed tile-buffer width or height in pixels, reused from `crate::error`.
pub const MAX_TILE_DIM: u32 = MAX_PATHTRACE_DIMENSION;
/// Required byte alignment for VRAM tile buffers, reused from `crate::gpu_ctx`.
pub const TILE_BUFFER_ALIGN_BYTES: u64 = ARENA_ALIGNMENT_BYTES;
/// Minimum allowed bytes per pixel in a VRAM tile buffer.
pub const MIN_BYTES_PER_PIXEL: u32 = 4;
/// Maximum allowed bytes per pixel in a VRAM tile buffer.
pub const MAX_BYTES_PER_PIXEL: u32 = 128;
/// Hard ceiling on a single VRAM tile-buffer allocation (256 MiB).
pub const MAX_VRAM_TILE_BUFFER_BYTES: u64 = 268_435_456;

/// Bounded ReSTIR temporal sample-count tracker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestirTemporalState {
    pub sample_count_m: u32,
    pub m_cap: u32,
}

impl Default for RestirTemporalState {
    fn default() -> Self {
        Self::new(DEFAULT_RESTIR_M_CAP)
    }
}

impl RestirTemporalState {
    /// Constructs a temporal reservoir state with clamped M-cap.
    #[must_use]
    pub const fn new(requested_m_cap: u32) -> Self {
        Self {
            sample_count_m: MIN_RESTIR_M_CAP,
            m_cap: clamp_restir_m_cap(requested_m_cap),
        }
    }

    /// Accumulates previous and candidate sample weights, saturating and clamping into `1..=m_cap`.
    #[must_use]
    pub const fn accumulate_temporal(self, prev_m: u32, candidate_m: u32) -> Self {
        let cap = clamp_restir_m_cap(self.m_cap);
        let combined = prev_m.saturating_add(candidate_m);
        Self {
            sample_count_m: clamp_restir_m(combined, cap),
            m_cap: cap,
        }
    }
}

/// Validated, alignment-rounded VRAM tile-buffer allocation specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileBufferSpec {
    pub width: u32,
    pub height: u32,
    pub bytes_per_pixel: u32,
    pub layer_count: u32,
    pub aligned_bytes: u64,
}

/// Fail-closed validation errors for VRAM tile-buffer byte-size calculations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PathtraceBoundsError {
    #[error("tile buffer dimensions must be non-zero, got {width}x{height}")]
    ZeroTileDimension { width: u32, height: u32 },
    #[error("tile buffer dimensions {width}x{height} exceed max {max_dim}")]
    TileDimensionTooLarge {
        width: u32,
        height: u32,
        max_dim: u32,
    },
    #[error(
        "bytes_per_pixel {bytes_per_pixel} outside {MIN_BYTES_PER_PIXEL}..={MAX_BYTES_PER_PIXEL}"
    )]
    InvalidBytesPerPixel { bytes_per_pixel: u32 },
    #[error("tile buffer layer_count must be at least 1")]
    ZeroLayerCount,
    #[error("tile buffer byte calculation overflowed u64")]
    TileBufferByteOverflow,
    #[error("tile buffer requires {required_bytes} B, exceeding budget {budget_bytes} B")]
    TileBufferBudgetExceeded {
        required_bytes: u64,
        budget_bytes: u64,
    },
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

/// Clamps a ReSTIR temporal M-cap into `[MIN_RESTIR_M_CAP, MAX_RESTIR_M_CAP]`.
#[must_use]
pub const fn clamp_restir_m_cap(requested_m_cap: u32) -> u32 {
    clamp_u32(requested_m_cap, MIN_RESTIR_M_CAP, MAX_RESTIR_M_CAP)
}

/// Clamps a ReSTIR temporal sample count `M` into `[MIN_RESTIR_M_CAP, clamp_restir_m_cap(m_cap)]`.
#[must_use]
pub const fn clamp_restir_m(sample_m: u32, m_cap: u32) -> u32 {
    clamp_u32(sample_m, MIN_RESTIR_M_CAP, clamp_restir_m_cap(m_cap))
}

/// Clamps ray-bounce depth into `[MIN_RAY_BOUNCES, MAX_RAY_BOUNCES]`.
#[must_use]
pub const fn clamp_ray_bounces(requested_bounces: u32) -> u32 {
    clamp_u32(requested_bounces, MIN_RAY_BOUNCES, MAX_RAY_BOUNCES)
}

/// Overflow-safe upward byte alignment for any non-zero `align`.
#[must_use]
pub const fn align_up_checked_u64(bytes: u64, align: u64) -> Option<u64> {
    if align == 0 {
        return None;
    }
    let rem = bytes % align;
    if rem == 0 {
        Some(bytes)
    } else {
        bytes.checked_add(align - rem)
    }
}

/// Computes an overflow-safe, aligned VRAM tile-buffer byte allocation and enforces `budget_bytes`
/// capped at `MAX_VRAM_TILE_BUFFER_BYTES`.
pub const fn checked_tile_buffer_bytes(
    width: u32,
    height: u32,
    bytes_per_pixel: u32,
    layer_count: u32,
    budget_bytes: u64,
) -> Result<TileBufferSpec, PathtraceBoundsError> {
    if width == 0 || height == 0 {
        return Err(PathtraceBoundsError::ZeroTileDimension { width, height });
    }
    if width > MAX_TILE_DIM || height > MAX_TILE_DIM {
        return Err(PathtraceBoundsError::TileDimensionTooLarge {
            width,
            height,
            max_dim: MAX_TILE_DIM,
        });
    }
    if bytes_per_pixel < MIN_BYTES_PER_PIXEL || bytes_per_pixel > MAX_BYTES_PER_PIXEL {
        return Err(PathtraceBoundsError::InvalidBytesPerPixel { bytes_per_pixel });
    }
    if layer_count == 0 {
        return Err(PathtraceBoundsError::ZeroLayerCount);
    }

    let pixels = match (width as u64).checked_mul(height as u64) {
        Some(p) => p,
        None => return Err(PathtraceBoundsError::TileBufferByteOverflow),
    };
    let per_layer = match pixels.checked_mul(bytes_per_pixel as u64) {
        Some(b) => b,
        None => return Err(PathtraceBoundsError::TileBufferByteOverflow),
    };
    let raw_bytes = match per_layer.checked_mul(layer_count as u64) {
        Some(b) => b,
        None => return Err(PathtraceBoundsError::TileBufferByteOverflow),
    };
    let aligned_bytes = match align_up_checked_u64(raw_bytes, TILE_BUFFER_ALIGN_BYTES) {
        Some(a) => a,
        None => return Err(PathtraceBoundsError::TileBufferByteOverflow),
    };

    let effective_budget = if budget_bytes > MAX_VRAM_TILE_BUFFER_BYTES {
        MAX_VRAM_TILE_BUFFER_BYTES
    } else {
        budget_bytes
    };
    if aligned_bytes > effective_budget {
        return Err(PathtraceBoundsError::TileBufferBudgetExceeded {
            required_bytes: aligned_bytes,
            budget_bytes: effective_budget,
        });
    }

    Ok(TileBufferSpec {
        width,
        height,
        bytes_per_pixel,
        layer_count,
        aligned_bytes,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_restir_m_cap_and_ray_bounce_bounds() {
        let raw_m: u32 = kani::any();
        let raw_m_cap: u32 = kani::any();
        let cand_m: u32 = kani::any();
        let raw_bounces: u32 = kani::any();

        let eff_cap = clamp_restir_m_cap(raw_m_cap);
        assert!(eff_cap >= MIN_RESTIR_M_CAP && eff_cap <= MAX_RESTIR_M_CAP);
        assert!(clamp_restir_m_cap(eff_cap) == eff_cap);

        let clamped_m = clamp_restir_m(raw_m, raw_m_cap);
        assert!(clamped_m >= MIN_RESTIR_M_CAP && clamped_m <= eff_cap);
        assert!(clamp_restir_m(clamped_m, eff_cap) == clamped_m);

        let acc = RestirTemporalState::new(raw_m_cap).accumulate_temporal(raw_m, cand_m);
        assert!(acc.m_cap == eff_cap);
        assert!(acc.sample_count_m >= MIN_RESTIR_M_CAP && acc.sample_count_m <= eff_cap);

        let bounces = clamp_ray_bounces(raw_bounces);
        assert!(bounces >= MIN_RAY_BOUNCES && bounces <= MAX_RAY_BOUNCES);
        assert!(clamp_ray_bounces(bounces) == bounces);
    }

    #[kani::proof]
    fn kani_vram_tile_buffer_bytes_overflow_safe() {
        let width: u32 = kani::any();
        let height: u32 = kani::any();
        let bpp: u32 = kani::any();
        let layers: u32 = kani::any();
        let budget: u64 = kani::any();

        match checked_tile_buffer_bytes(width, height, bpp, layers, budget) {
            Ok(spec) => {
                assert!(width >= 1 && width <= MAX_TILE_DIM);
                assert!(height >= 1 && height <= MAX_TILE_DIM);
                assert!(bpp >= MIN_BYTES_PER_PIXEL && bpp <= MAX_BYTES_PER_PIXEL);
                assert!(layers >= 1);
                assert!(spec.aligned_bytes > 0);
                assert!(spec.aligned_bytes % TILE_BUFFER_ALIGN_BYTES == 0);
                assert!(spec.aligned_bytes <= MAX_VRAM_TILE_BUFFER_BYTES);
                assert!(spec.aligned_bytes <= budget);
            }
            Err(PathtraceBoundsError::ZeroTileDimension { .. }) => {
                assert!(width == 0 || height == 0);
            }
            Err(PathtraceBoundsError::TileDimensionTooLarge { .. }) => {
                assert!(width > MAX_TILE_DIM || height > MAX_TILE_DIM);
            }
            Err(PathtraceBoundsError::InvalidBytesPerPixel { .. }) => {
                assert!(bpp < MIN_BYTES_PER_PIXEL || bpp > MAX_BYTES_PER_PIXEL);
            }
            Err(PathtraceBoundsError::ZeroLayerCount) => {
                assert!(layers == 0);
            }
            Err(PathtraceBoundsError::TileBufferBudgetExceeded {
                required_bytes,
                budget_bytes,
            }) => {
                assert!(required_bytes > budget_bytes);
            }
            Err(PathtraceBoundsError::TileBufferByteOverflow) => {}
        }
    }
}
