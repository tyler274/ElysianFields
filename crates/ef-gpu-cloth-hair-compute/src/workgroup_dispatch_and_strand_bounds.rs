//! Pure-integer WebGPU compute workgroup dispatch clamping, XPBD hair-strand
//! segment bounds, and overflow-safe GPU buffer byte sizing.
//!
//! Zero floats, zero unordered maps, zero wall-clock calls, zero randomness,
//! `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::scene7_cloth::{CLOTH_VERTEX_BYTES, CLOTH_WORKGROUP_SIZE};
use crate::scene8_hair::{
    HAIR_NODE_BYTES, HAIR_NODES_PER_STRAND, HAIR_STRAND_COUNT, HAIR_WORKGROUP_SIZE,
};

/// WebGPU maximum workgroups per dispatch dimension (`maxComputeWorkgroupsPerDimension`).
pub const MAX_WEBGPU_WORKGROUPS_PER_DIM: u32 = 65_535;
/// Maximum supported workgroup invocation size per dimension.
pub const MAX_WORKGROUP_SIZE: u32 = 256;
/// Hard ceiling on simulated hair strands per dispatch.
pub const MAX_HAIR_STRANDS_CAP: u32 = 16_384;
/// Hard ceiling on segments/nodes per hair strand.
pub const MAX_SEGMENTS_PER_STRAND_CAP: u32 = 64;
/// Hard ceiling on computed storage buffer bytes (256 MiB).
pub const MAX_COMPUTE_BUFFER_BYTES: u64 = 256 * 1024 * 1024;
/// Number of unconditional Kani proof harnesses in this module.
pub const CLOTH_HAIR_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Summary of validated canonical scene dispatch and buffer bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalDispatchBudget {
    /// Cloth dispatch workgroups using `CLOTH_WORKGROUP_SIZE`.
    pub cloth_workgroups: u32,
    /// Cloth vertex buffer bytes.
    pub cloth_buffer_bytes: u64,
    /// Hair dispatch workgroups using `HAIR_WORKGROUP_SIZE`.
    pub hair_workgroups: u32,
    /// Hair node buffer bytes.
    pub hair_buffer_bytes: u64,
}

/// Errors emitted by fail-closed compute dispatch and buffer sizing guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ComputeBoundsError {
    /// Workgroup size was zero.
    #[error("workgroup size must be greater than zero")]
    ZeroWorkgroupSize,
    /// Required workgroups exceeded `MAX_WEBGPU_WORKGROUPS_PER_DIM`.
    #[error("dispatch {groups} workgroups exceeds WebGPU limit {max_groups}")]
    DispatchExceedsWebGpuLimit {
        /// Computed workgroup count.
        groups: u32,
        /// WebGPU per-dimension ceiling.
        max_groups: u32,
    },
    /// Hair strand count exceeded `MAX_HAIR_STRANDS_CAP`.
    #[error("strand count {strands} exceeds cap {max_strands}")]
    StrandCountExceedsCap {
        /// Requested strand count.
        strands: u32,
        /// Hard ceiling.
        max_strands: u32,
    },
    /// Nodes/segments per strand exceeded `MAX_SEGMENTS_PER_STRAND_CAP`.
    #[error("segments per strand {segments} exceeds cap {max_segments}")]
    SegmentsPerStrandExceedsCap {
        /// Requested segments per strand.
        segments: u32,
        /// Hard ceiling.
        max_segments: u32,
    },
    /// Buffer byte-size multiplication overflowed `u64`.
    #[error("compute buffer byte-size calculation overflowed u64")]
    BufferSizeOverflow,
    /// Computed buffer byte size exceeded `max_bytes`.
    #[error("compute buffer size {bytes} exceeds cap {max_bytes}")]
    BufferSizeExceedsCap {
        /// Computed size in bytes.
        bytes: u64,
        /// Configured ceiling in bytes.
        max_bytes: u64,
    },
}

/// Computes a clamped workgroup count strictly within `0..=MAX_WEBGPU_WORKGROUPS_PER_DIM`.
///
/// Zero `workgroup_size` is clamped to `1`; sizes above `MAX_WORKGROUP_SIZE` are clamped down.
#[must_use]
pub const fn clamp_workgroup_dispatch_pure(items: u32, workgroup_size: u32) -> u32 {
    let eff_wg = if workgroup_size == 0 {
        1
    } else if workgroup_size > MAX_WORKGROUP_SIZE {
        MAX_WORKGROUP_SIZE
    } else {
        workgroup_size
    };
    let groups = items.div_ceil(eff_wg);
    if groups > MAX_WEBGPU_WORKGROUPS_PER_DIM {
        MAX_WEBGPU_WORKGROUPS_PER_DIM
    } else {
        groups
    }
}

/// Checked workgroup dispatch calculation failing closed on zero size or limit overflow.
///
/// # Errors
/// Returns [`ComputeBoundsError::ZeroWorkgroupSize`] or
/// [`ComputeBoundsError::DispatchExceedsWebGpuLimit`].
pub const fn checked_workgroup_dispatch_pure(
    items: u32,
    workgroup_size: u32,
) -> Result<u32, ComputeBoundsError> {
    if workgroup_size == 0 {
        return Err(ComputeBoundsError::ZeroWorkgroupSize);
    }
    let groups = items.div_ceil(workgroup_size);
    if groups > MAX_WEBGPU_WORKGROUPS_PER_DIM {
        return Err(ComputeBoundsError::DispatchExceedsWebGpuLimit {
            groups,
            max_groups: MAX_WEBGPU_WORKGROUPS_PER_DIM,
        });
    }
    Ok(groups)
}

/// Clamps hair strand and segment counts into `[0, MAX_HAIR_STRANDS_CAP]` and
/// `[0, MAX_SEGMENTS_PER_STRAND_CAP]`.
#[must_use]
pub const fn clamp_strand_segments_pure(strands: u32, segments_per_strand: u32) -> (u32, u32) {
    let s = if strands > MAX_HAIR_STRANDS_CAP {
        MAX_HAIR_STRANDS_CAP
    } else {
        strands
    };
    let seg = if segments_per_strand > MAX_SEGMENTS_PER_STRAND_CAP {
        MAX_SEGMENTS_PER_STRAND_CAP
    } else {
        segments_per_strand
    };
    (s, seg)
}

/// Computes an overflow-safe GPU buffer byte size bounded by `max_bytes`.
#[must_use]
pub const fn checked_buffer_bytes_pure(
    element_count: u64,
    stride_bytes: u64,
    max_bytes: u64,
) -> Option<u64> {
    match element_count.checked_mul(stride_bytes) {
        Some(bytes) if bytes <= max_bytes => Some(bytes),
        _ => None,
    }
}

/// Computes validated cloth vertex buffer size reusing `CLOTH_VERTEX_BYTES`.
///
/// # Errors
/// Fails closed on multiplication overflow or exceeding `MAX_COMPUTE_BUFFER_BYTES`.
pub const fn checked_cloth_buffer_bytes(
    grid_w: u32,
    grid_h: u32,
) -> Result<u64, ComputeBoundsError> {
    let Some(verts) = (grid_w as u64).checked_mul(grid_h as u64) else {
        return Err(ComputeBoundsError::BufferSizeOverflow);
    };
    let Some(bytes) = verts.checked_mul(CLOTH_VERTEX_BYTES as u64) else {
        return Err(ComputeBoundsError::BufferSizeOverflow);
    };
    if bytes > MAX_COMPUTE_BUFFER_BYTES {
        return Err(ComputeBoundsError::BufferSizeExceedsCap {
            bytes,
            max_bytes: MAX_COMPUTE_BUFFER_BYTES,
        });
    }
    Ok(bytes)
}

/// Computes validated hair node buffer size reusing `HAIR_NODE_BYTES`.
///
/// # Errors
/// Fails closed on strand/segment cap violations, overflow, or exceeding `MAX_COMPUTE_BUFFER_BYTES`.
pub const fn checked_hair_buffer_bytes(
    strands: u32,
    nodes_per_strand: u32,
) -> Result<u64, ComputeBoundsError> {
    if strands > MAX_HAIR_STRANDS_CAP {
        return Err(ComputeBoundsError::StrandCountExceedsCap {
            strands,
            max_strands: MAX_HAIR_STRANDS_CAP,
        });
    }
    if nodes_per_strand > MAX_SEGMENTS_PER_STRAND_CAP {
        return Err(ComputeBoundsError::SegmentsPerStrandExceedsCap {
            segments: nodes_per_strand,
            max_segments: MAX_SEGMENTS_PER_STRAND_CAP,
        });
    }
    let Some(nodes) = (strands as u64).checked_mul(nodes_per_strand as u64) else {
        return Err(ComputeBoundsError::BufferSizeOverflow);
    };
    let Some(bytes) = nodes.checked_mul(HAIR_NODE_BYTES as u64) else {
        return Err(ComputeBoundsError::BufferSizeOverflow);
    };
    if bytes > MAX_COMPUTE_BUFFER_BYTES {
        return Err(ComputeBoundsError::BufferSizeExceedsCap {
            bytes,
            max_bytes: MAX_COMPUTE_BUFFER_BYTES,
        });
    }
    Ok(bytes)
}

/// Computes the canonical Scenes 7 & 8 dispatch and buffer budget summary.
///
/// # Errors
/// Fails closed if canonical constants ever breach WebGPU or buffer caps.
pub const fn canonical_scene_dispatch_budget(
    cloth_grid_w: u32,
    cloth_grid_h: u32,
) -> Result<CanonicalDispatchBudget, ComputeBoundsError> {
    let cloth_buffer_bytes = match checked_cloth_buffer_bytes(cloth_grid_w, cloth_grid_h) {
        Ok(b) => b,
        Err(e) => return Err(e),
    };
    let Some(cloth_verts) = cloth_grid_w.checked_mul(cloth_grid_h) else {
        return Err(ComputeBoundsError::BufferSizeOverflow);
    };
    let cloth_workgroups = match checked_workgroup_dispatch_pure(cloth_verts, CLOTH_WORKGROUP_SIZE)
    {
        Ok(g) => g,
        Err(e) => return Err(e),
    };
    let hair_workgroups =
        match checked_workgroup_dispatch_pure(HAIR_STRAND_COUNT, HAIR_WORKGROUP_SIZE) {
            Ok(g) => g,
            Err(e) => return Err(e),
        };
    let hair_buffer_bytes =
        match checked_hair_buffer_bytes(HAIR_STRAND_COUNT, HAIR_NODES_PER_STRAND) {
            Ok(b) => b,
            Err(e) => return Err(e),
        };
    Ok(CanonicalDispatchBudget {
        cloth_workgroups,
        cloth_buffer_bytes,
        hair_workgroups,
        hair_buffer_bytes,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_workgroup_dispatch_within_webgpu_limit() {
        let items: u32 = kani::any();
        let workgroup_size: u32 = kani::any();

        let clamped = clamp_workgroup_dispatch_pure(items, workgroup_size);
        assert!(clamped <= MAX_WEBGPU_WORKGROUPS_PER_DIM);
        if items == 0 {
            assert!(clamped == 0);
        } else {
            assert!(clamped >= 1);
        }
        if workgroup_size == 0 {
            assert!(matches!(
                checked_workgroup_dispatch_pure(items, workgroup_size),
                Err(ComputeBoundsError::ZeroWorkgroupSize)
            ));
        }
    }

    #[kani::proof]
    fn kani_strand_caps_and_buffer_bytes_overflow_safe() {
        let strands: u32 = kani::any();
        let segments: u32 = kani::any();
        let (cs, cseg) = clamp_strand_segments_pure(strands, segments);
        assert!(cs <= MAX_HAIR_STRANDS_CAP);
        assert!(cseg <= MAX_SEGMENTS_PER_STRAND_CAP);

        let elem_count: u64 = kani::any();
        let stride: u64 = kani::any();
        let max_bytes: u64 = kani::any();
        let math_prod = (elem_count as u128) * (stride as u128);
        match checked_buffer_bytes_pure(elem_count, stride, max_bytes) {
            Some(bytes) => {
                assert!(math_prod <= (max_bytes as u128));
                assert!((bytes as u128) == math_prod);
            }
            None => {
                assert!(math_prod > (max_bytes as u128));
            }
        }
    }
}
