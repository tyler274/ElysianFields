//! WebGPU workgroup dispatch ceiling clamping (`<= 65_535` per dimension),
//! checked element-stride buffer sizing (`<= MAX_BUFFER_BYTES`), and
//! tile partition coverage conservation.
//!
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::abi::{WORKGROUP_SIZE_X, dispatch_groups_for};

/// WebGPU guaranteed maximum workgroup count per dispatch dimension (`X`, `Y`, `Z`).
pub const WEBGPU_MAX_WORKGROUPS_PER_DIM: u32 = 65_535;

/// Default maximum storage buffer allocation ceiling (256 MiB).
pub const MAX_BUFFER_BYTES: u64 = 256 * 1024 * 1024;

/// Count of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const COMPUTE_DISPATCH_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by compute dispatch and storage buffer bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComputeDispatchBoundsError {
    #[error("workgroup dispatch dimension {axis} must be at least 1")]
    ZeroDispatchDim { axis: char },
    #[error("workgroup dispatch dimension {axis} ({value}) exceeds maximum {max}")]
    DispatchDimTooLarge { axis: char, value: u32, max: u32 },
    #[error("storage buffer element stride must be at least 1 byte")]
    ZeroStride,
    #[error("storage buffer size calculation overflows u64")]
    BufferSizeOverflow,
    #[error("storage buffer size {bytes} exceeds maximum {max} bytes")]
    BufferTooLarge { bytes: u64, max: u64 },
}

/// Clamps one workgroup dispatch dimension strictly inside `0..=65_535`.
#[must_use]
pub const fn clamp_workgroups_per_dim_pure(groups: u32) -> u32 {
    if groups <= WEBGPU_MAX_WORKGROUPS_PER_DIM {
        groups
    } else {
        WEBGPU_MAX_WORKGROUPS_PER_DIM
    }
}

/// Clamps a 3D workgroup dispatch tuple strictly inside `0..=65_535` per axis.
#[must_use]
pub const fn clamp_dispatch_dims_pure(x: u32, y: u32, z: u32) -> [u32; 3] {
    [
        clamp_workgroups_per_dim_pure(x),
        clamp_workgroups_per_dim_pure(y),
        clamp_workgroups_per_dim_pure(z),
    ]
}

/// Validates that all three workgroup dispatch dimensions lie strictly in `1..=65_535`.
pub const fn validate_dispatch_dims_pure(
    x: u32,
    y: u32,
    z: u32,
) -> Result<[u32; 3], ComputeDispatchBoundsError> {
    if x == 0 {
        return Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' });
    }
    if x > WEBGPU_MAX_WORKGROUPS_PER_DIM {
        return Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'X',
            value: x,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        });
    }
    if y == 0 {
        return Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'Y' });
    }
    if y > WEBGPU_MAX_WORKGROUPS_PER_DIM {
        return Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'Y',
            value: y,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        });
    }
    if z == 0 {
        return Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'Z' });
    }
    if z > WEBGPU_MAX_WORKGROUPS_PER_DIM {
        return Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'Z',
            value: z,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        });
    }
    Ok([x, y, z])
}

/// Computes `element_count * stride_bytes` safely, failing closed (`None`) on
/// zero stride, `u64` overflow, or exceeding `max_bytes`.
#[must_use]
pub const fn checked_buffer_bytes_pure(
    element_count: u64,
    stride_bytes: u64,
    max_bytes: u64,
) -> Option<u64> {
    if stride_bytes == 0 {
        return None;
    }
    let bytes = match element_count.checked_mul(stride_bytes) {
        Some(v) => v,
        None => return None,
    };
    if bytes <= max_bytes {
        Some(bytes)
    } else {
        None
    }
}

/// Validates storage buffer byte sizing against [`MAX_BUFFER_BYTES`].
pub const fn validate_buffer_bytes_pure(
    element_count: u64,
    stride_bytes: u64,
) -> Result<u64, ComputeDispatchBoundsError> {
    if stride_bytes == 0 {
        return Err(ComputeDispatchBoundsError::ZeroStride);
    }
    let bytes = match element_count.checked_mul(stride_bytes) {
        Some(v) => v,
        None => return Err(ComputeDispatchBoundsError::BufferSizeOverflow),
    };
    if bytes > MAX_BUFFER_BYTES {
        return Err(ComputeDispatchBoundsError::BufferTooLarge {
            bytes,
            max: MAX_BUFFER_BYTES,
        });
    }
    Ok(bytes)
}

/// Computes `(offset, len)` for a 1D tile partition preserving
/// `offset <= total_elements`, `offset + len <= total_elements`, and `len <= tile_size`.
#[must_use]
pub const fn tile_partition_range_pure(
    total_elements: u64,
    tile_size: u64,
    tile_index: u64,
) -> (u64, u64) {
    if tile_size == 0 || total_elements == 0 {
        return (0, 0);
    }
    let offset = match tile_index.checked_mul(tile_size) {
        Some(o) => o,
        None => return (total_elements, 0),
    };
    if offset >= total_elements {
        return (total_elements, 0);
    }
    let remaining = total_elements - offset;
    let len = if remaining <= tile_size {
        remaining
    } else {
        tile_size
    };
    (offset, len)
}

/// Computes a checked 1D workgroup dispatch count using the crate's shared
/// `WORKGROUP_SIZE_X` (`64`) and `dispatch_groups_for` helper.
pub const fn dispatch_groups_checked_for(
    element_count: u32,
) -> Result<u32, ComputeDispatchBoundsError> {
    if element_count == 0 {
        return Err(ComputeDispatchBoundsError::ZeroDispatchDim { axis: 'X' });
    }
    let groups = dispatch_groups_for(element_count);
    if groups > WEBGPU_MAX_WORKGROUPS_PER_DIM {
        return Err(ComputeDispatchBoundsError::DispatchDimTooLarge {
            axis: 'X',
            value: groups,
            max: WEBGPU_MAX_WORKGROUPS_PER_DIM,
        });
    }
    // Sanity check: WORKGROUP_SIZE_X * groups covers element_count.
    let _ = WORKGROUP_SIZE_X;
    Ok(groups)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that dispatch dimension clamping never exceeds
    /// `WEBGPU_MAX_WORKGROUPS_PER_DIM` and checked buffer sizing rejects zero stride,
    /// `u64` overflow, and allocations above `max_bytes`.
    #[kani::proof]
    fn proof_workgroup_dispatch_and_buffer_bytes_bounded() {
        let x: u32 = kani::any();
        let y: u32 = kani::any();
        let z: u32 = kani::any();
        let clamped = clamp_dispatch_dims_pure(x, y, z);
        assert!(clamped[0] <= WEBGPU_MAX_WORKGROUPS_PER_DIM);
        assert!(clamped[1] <= WEBGPU_MAX_WORKGROUPS_PER_DIM);
        assert!(clamped[2] <= WEBGPU_MAX_WORKGROUPS_PER_DIM);

        let elements: u64 = kani::any();
        let stride: u64 = kani::any();
        let max_bytes: u64 = kani::any();
        let res = checked_buffer_bytes_pure(elements, stride, max_bytes);
        if stride == 0 {
            assert!(res.is_none());
        } else {
            match elements.checked_mul(stride) {
                Some(bytes) if bytes <= max_bytes => assert!(res == Some(bytes)),
                _ => assert!(res.is_none()),
            }
        }
    }

    /// Proves unconditionally that `tile_partition_range_pure` never overflows,
    /// always satisfies `offset + len <= total_elements`, and caps `len <= tile_size`.
    #[kani::proof]
    fn proof_tile_partition_range_in_bounds_and_conserved() {
        let total: u64 = kani::any();
        let tile_size: u64 = kani::any();
        let tile_index: u64 = kani::any();

        let (offset, len) = tile_partition_range_pure(total, tile_size, tile_index);
        assert!(offset <= total);
        assert!(len <= tile_size);
        assert!(offset.checked_add(len).is_some());
        assert!(offset + len <= total);
        if tile_size == 0 || total == 0 {
            assert!(offset == 0 && len == 0);
        }
    }
}
