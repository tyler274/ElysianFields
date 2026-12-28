//! Bounded VRAM streaming residency budgets, monotonic mip clamping, and
//! in-flight async I/O queue caps.
//!
//! Pure integer, zero floats, zero unordered maps, zero wall-clock calls, zero
//! randomness, `wasm32`-clean, and strictly ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::io_backends::fnv1a_64;
use crate::virtual_texture::{MAX_TRACKED_MIPS, MipResidencyMask};

/// Minimum allowed streaming residency budget in bytes (1 MiB).
pub const MIN_STREAMING_BUDGET_BYTES: u64 = 1024 * 1024;
/// Maximum allowed streaming residency budget in bytes (8 GiB).
pub const MAX_STREAMING_BUDGET_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Minimum allowed in-flight async I/O queue depth.
pub const MIN_IN_FLIGHT_IO_QUEUE_CAP: u32 = 1;
/// Maximum allowed in-flight async I/O queue depth.
pub const MAX_IN_FLIGHT_IO_QUEUE_CAP: u32 = 256;
/// Number of unconditional Kani proof harnesses in this module.
pub const STREAMING_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by fail-closed streaming residency and queue guards.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum StreamingBoundsError {
    /// Budget bytes fell outside `MIN_STREAMING_BUDGET_BYTES..=MAX_STREAMING_BUDGET_BYTES`.
    #[error(
        "invalid streaming budget {budget_bytes}; expected {MIN_STREAMING_BUDGET_BYTES}..={MAX_STREAMING_BUDGET_BYTES}"
    )]
    InvalidBudgetBytes {
        /// Requested budget in bytes.
        budget_bytes: u64,
    },
    /// Allocation request was zero bytes.
    #[error("residency allocation request must be greater than zero bytes")]
    ZeroAllocationBytes,
    /// Allocation would exceed configured VRAM budget without prior eviction.
    #[error(
        "residency overflow: resident {resident_bytes} + requested {requested_bytes} > budget {budget_bytes}"
    )]
    ResidencyOverflow {
        /// Current resident bytes.
        resident_bytes: u64,
        /// Requested allocation bytes.
        requested_bytes: u64,
        /// Budget ceiling in bytes.
        budget_bytes: u64,
    },
    /// Attempted to evict more bytes than are currently resident.
    #[error("eviction underflow: evict {evict_bytes} > resident {resident_bytes}")]
    EvictionUnderflow {
        /// Current resident bytes.
        resident_bytes: u64,
        /// Requested eviction bytes.
        evict_bytes: u64,
    },
    /// Mip range violated `mip_min <= mip_max < MAX_TRACKED_MIPS`.
    #[error("invalid mip range [{mip_min}, {mip_max}]; max tracked is {MAX_TRACKED_MIPS}")]
    InvalidMipRange {
        /// Requested minimum mip level.
        mip_min: u8,
        /// Requested maximum mip level.
        mip_max: u8,
    },
    /// In-flight I/O queue cap fell outside `MIN_IN_FLIGHT_IO_QUEUE_CAP..=MAX_IN_FLIGHT_IO_QUEUE_CAP`.
    #[error(
        "invalid IO queue cap {cap}; expected {MIN_IN_FLIGHT_IO_QUEUE_CAP}..={MAX_IN_FLIGHT_IO_QUEUE_CAP}"
    )]
    InvalidIoQueueCap {
        /// Requested queue cap.
        cap: u32,
    },
    /// In-flight I/O queue has reached its ceiling.
    #[error("IO queue full: in_flight {in_flight} >= cap {cap}")]
    IoQueueFull {
        /// Current in-flight operations.
        in_flight: u32,
        /// Configured cap.
        cap: u32,
    },
    /// Cannot complete an I/O operation when none are in flight.
    #[error("IO queue empty: no in-flight operations to complete")]
    IoQueueEmpty,
}

/// Clamps any raw budget into `MIN_STREAMING_BUDGET_BYTES..=MAX_STREAMING_BUDGET_BYTES`.
#[must_use]
pub const fn clamp_streaming_budget_bytes_pure(raw: u64) -> u64 {
    if raw < MIN_STREAMING_BUDGET_BYTES {
        MIN_STREAMING_BUDGET_BYTES
    } else if raw > MAX_STREAMING_BUDGET_BYTES {
        MAX_STREAMING_BUDGET_BYTES
    } else {
        raw
    }
}

/// Clamps any raw queue cap into `MIN_IN_FLIGHT_IO_QUEUE_CAP..=MAX_IN_FLIGHT_IO_QUEUE_CAP`.
#[must_use]
pub const fn clamp_io_queue_cap_pure(raw: u32) -> u32 {
    if raw < MIN_IN_FLIGHT_IO_QUEUE_CAP {
        MIN_IN_FLIGHT_IO_QUEUE_CAP
    } else if raw > MAX_IN_FLIGHT_IO_QUEUE_CAP {
        MAX_IN_FLIGHT_IO_QUEUE_CAP
    } else {
        raw
    }
}

/// Normalizes `(mip_min, mip_max)` and clamps `target` into `min_bounded..=max_bounded`
/// strictly below `MAX_TRACKED_MIPS`.
#[must_use]
pub const fn clamp_mip_target_pure(target: u8, mip_min: u8, mip_max: u8) -> u8 {
    let max_allowed = MAX_TRACKED_MIPS - 1;
    let max_bounded = if mip_max > max_allowed {
        max_allowed
    } else {
        mip_max
    };
    let min_bounded = if mip_min > max_bounded {
        max_bounded
    } else {
        mip_min
    };
    if target < min_bounded {
        min_bounded
    } else if target > max_bounded {
        max_bounded
    } else {
        target
    }
}

/// Pure fail-closed residency reservation helper.
///
/// Returns `(new_resident, evicted_needed, admitted)`:
/// - Always guarantees `new_resident <= budget_bytes`.
/// - When `admitted == true`, `evicted_needed == 0` and
///   `new_resident == resident_bytes.min(budget_bytes) + request_bytes`.
/// - When `admitted == false`, `new_resident` stays unchanged at `resident_bytes.min(budget_bytes)`
///   and `evicted_needed > 0` indicates exact bytes to evict before retrying.
#[must_use]
pub const fn try_reserve_residency_pure(
    resident_bytes: u64,
    budget_bytes: u64,
    request_bytes: u64,
) -> (u64, u64, bool) {
    let eff_resident = if resident_bytes < budget_bytes {
        resident_bytes
    } else {
        budget_bytes
    };
    let headroom = budget_bytes - eff_resident;
    if request_bytes <= headroom {
        (eff_resident + request_bytes, 0, true)
    } else {
        (eff_resident, request_bytes - headroom, false)
    }
}

/// Pure in-flight I/O enqueue helper preserving `new_in_flight <= cap`.
#[must_use]
pub const fn enqueue_io_pure(in_flight: u32, cap: u32) -> (u32, bool) {
    let eff = if in_flight < cap { in_flight } else { cap };
    if eff < cap {
        (eff + 1, true)
    } else {
        (eff, false)
    }
}

/// Pure in-flight I/O completion helper preserving `new_in_flight <= in_flight.min(cap)`.
#[must_use]
pub const fn complete_io_pure(in_flight: u32, cap: u32) -> (u32, bool) {
    let eff = if in_flight < cap { in_flight } else { cap };
    if eff > 0 { (eff - 1, true) } else { (0, false) }
}

#[derive(Deserialize)]
struct RawStreamingResidencyBudgetGuard {
    budget_bytes: u64,
    resident_bytes: u64,
    evicted_bytes_total: u64,
    io_queue_cap: u32,
    in_flight_io: u32,
    mip_min: u8,
    mip_max: u8,
    current_mip: u8,
    residency_mask: MipResidencyMask,
}

/// Deterministic streaming residency, mip-range, and async I/O queue guard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawStreamingResidencyBudgetGuard")]
pub struct StreamingResidencyBudgetGuard {
    budget_bytes: u64,
    resident_bytes: u64,
    evicted_bytes_total: u64,
    io_queue_cap: u32,
    in_flight_io: u32,
    mip_min: u8,
    mip_max: u8,
    current_mip: u8,
    residency_mask: MipResidencyMask,
}

impl TryFrom<RawStreamingResidencyBudgetGuard> for StreamingResidencyBudgetGuard {
    type Error = StreamingBoundsError;

    fn try_from(raw: RawStreamingResidencyBudgetGuard) -> Result<Self, Self::Error> {
        if raw.budget_bytes < MIN_STREAMING_BUDGET_BYTES
            || raw.budget_bytes > MAX_STREAMING_BUDGET_BYTES
        {
            return Err(StreamingBoundsError::InvalidBudgetBytes {
                budget_bytes: raw.budget_bytes,
            });
        }
        if raw.resident_bytes > raw.budget_bytes {
            return Err(StreamingBoundsError::ResidencyOverflow {
                resident_bytes: raw.resident_bytes,
                requested_bytes: 0,
                budget_bytes: raw.budget_bytes,
            });
        }
        if raw.io_queue_cap < MIN_IN_FLIGHT_IO_QUEUE_CAP
            || raw.io_queue_cap > MAX_IN_FLIGHT_IO_QUEUE_CAP
        {
            return Err(StreamingBoundsError::InvalidIoQueueCap {
                cap: raw.io_queue_cap,
            });
        }
        if raw.in_flight_io > raw.io_queue_cap {
            return Err(StreamingBoundsError::IoQueueFull {
                in_flight: raw.in_flight_io,
                cap: raw.io_queue_cap,
            });
        }
        if raw.mip_min > raw.mip_max
            || raw.mip_max >= MAX_TRACKED_MIPS
            || raw.current_mip < raw.mip_min
            || raw.current_mip > raw.mip_max
        {
            return Err(StreamingBoundsError::InvalidMipRange {
                mip_min: raw.mip_min,
                mip_max: raw.mip_max,
            });
        }
        Ok(Self {
            budget_bytes: raw.budget_bytes,
            resident_bytes: raw.resident_bytes,
            evicted_bytes_total: raw.evicted_bytes_total,
            io_queue_cap: raw.io_queue_cap,
            in_flight_io: raw.in_flight_io,
            mip_min: raw.mip_min,
            mip_max: raw.mip_max,
            current_mip: raw.current_mip,
            residency_mask: raw.residency_mask,
        })
    }
}

impl StreamingResidencyBudgetGuard {
    /// Creates a validated streaming budget guard.
    ///
    /// # Errors
    /// Returns [`StreamingBoundsError`] when budget, queue cap, or mip range is invalid.
    pub const fn new(
        budget_bytes: u64,
        io_queue_cap: u32,
        mip_min: u8,
        mip_max: u8,
    ) -> Result<Self, StreamingBoundsError> {
        if budget_bytes < MIN_STREAMING_BUDGET_BYTES || budget_bytes > MAX_STREAMING_BUDGET_BYTES {
            return Err(StreamingBoundsError::InvalidBudgetBytes { budget_bytes });
        }
        if io_queue_cap < MIN_IN_FLIGHT_IO_QUEUE_CAP || io_queue_cap > MAX_IN_FLIGHT_IO_QUEUE_CAP {
            return Err(StreamingBoundsError::InvalidIoQueueCap { cap: io_queue_cap });
        }
        if mip_min > mip_max || mip_max >= MAX_TRACKED_MIPS {
            return Err(StreamingBoundsError::InvalidMipRange { mip_min, mip_max });
        }
        Ok(Self {
            budget_bytes,
            resident_bytes: 0,
            evicted_bytes_total: 0,
            io_queue_cap,
            in_flight_io: 0,
            mip_min,
            mip_max,
            current_mip: mip_max,
            residency_mask: MipResidencyMask::EMPTY,
        })
    }

    /// Configured VRAM budget ceiling in bytes.
    #[must_use]
    pub const fn budget_bytes(&self) -> u64 {
        self.budget_bytes
    }

    /// Currently resident bytes.
    #[must_use]
    pub const fn resident_bytes(&self) -> u64 {
        self.resident_bytes
    }

    /// Remaining byte headroom before eviction is required.
    #[must_use]
    pub const fn headroom_bytes(&self) -> u64 {
        self.budget_bytes.saturating_sub(self.resident_bytes)
    }

    /// Total bytes evicted over the guard's lifetime.
    #[must_use]
    pub const fn evicted_bytes_total(&self) -> u64 {
        self.evicted_bytes_total
    }

    /// Configured in-flight async I/O queue cap.
    #[must_use]
    pub const fn io_queue_cap(&self) -> u32 {
        self.io_queue_cap
    }

    /// Current in-flight async I/O count.
    #[must_use]
    pub const fn in_flight_io(&self) -> u32 {
        self.in_flight_io
    }

    /// Current clamped mip level.
    #[must_use]
    pub const fn current_mip(&self) -> u8 {
        self.current_mip
    }

    /// Current mip residency bitmask.
    #[must_use]
    pub const fn residency_mask(&self) -> MipResidencyMask {
        self.residency_mask
    }

    /// Checks all residency, queue-cap, and mip-range invariants simultaneously.
    #[must_use]
    pub const fn is_budget_conserved(&self) -> bool {
        self.resident_bytes <= self.budget_bytes
            && self.in_flight_io <= self.io_queue_cap
            && self.mip_min <= self.current_mip
            && self.current_mip <= self.mip_max
            && self.mip_max < MAX_TRACKED_MIPS
    }

    /// Reserves `bytes` of resident VRAM fail-closed without mutating state on overflow.
    ///
    /// # Errors
    /// Returns [`StreamingBoundsError::ZeroAllocationBytes`] or
    /// [`StreamingBoundsError::ResidencyOverflow`].
    pub fn try_allocate_bytes(&mut self, bytes: u64) -> Result<u64, StreamingBoundsError> {
        if bytes == 0 {
            return Err(StreamingBoundsError::ZeroAllocationBytes);
        }
        let (new_resident, _evict_needed, admitted) =
            try_reserve_residency_pure(self.resident_bytes, self.budget_bytes, bytes);
        if !admitted {
            return Err(StreamingBoundsError::ResidencyOverflow {
                resident_bytes: self.resident_bytes,
                requested_bytes: bytes,
                budget_bytes: self.budget_bytes,
            });
        }
        self.resident_bytes = new_resident;
        Ok(self.resident_bytes)
    }

    /// Evicts `bytes` from the resident count fail-closed.
    ///
    /// # Errors
    /// Returns [`StreamingBoundsError::EvictionUnderflow`] if `bytes > resident_bytes`.
    pub fn evict_bytes(&mut self, bytes: u64) -> Result<u64, StreamingBoundsError> {
        if bytes > self.resident_bytes {
            return Err(StreamingBoundsError::EvictionUnderflow {
                resident_bytes: self.resident_bytes,
                evict_bytes: bytes,
            });
        }
        self.resident_bytes -= bytes;
        self.evicted_bytes_total = self.evicted_bytes_total.saturating_add(bytes);
        Ok(self.resident_bytes)
    }

    /// Clamps `target` monotonically into `mip_min..=mip_max` and marks its residency bit.
    pub fn set_target_mip(&mut self, target: u8) -> u8 {
        let clamped = clamp_mip_target_pure(target, self.mip_min, self.mip_max);
        self.current_mip = clamped;
        let bit = 1u16 << clamped;
        self.residency_mask = MipResidencyMask::from_raw(self.residency_mask.bits() | bit);
        clamped
    }

    /// Enqueues one in-flight async I/O request fail-closed.
    ///
    /// # Errors
    /// Returns [`StreamingBoundsError::IoQueueFull`] when at `io_queue_cap`.
    pub fn enqueue_io(&mut self) -> Result<u32, StreamingBoundsError> {
        let (next, ok) = enqueue_io_pure(self.in_flight_io, self.io_queue_cap);
        if !ok {
            return Err(StreamingBoundsError::IoQueueFull {
                in_flight: self.in_flight_io,
                cap: self.io_queue_cap,
            });
        }
        self.in_flight_io = next;
        Ok(self.in_flight_io)
    }

    /// Completes one in-flight async I/O request fail-closed.
    ///
    /// # Errors
    /// Returns [`StreamingBoundsError::IoQueueEmpty`] when no I/O is in flight.
    pub fn complete_io(&mut self) -> Result<u32, StreamingBoundsError> {
        let (next, ok) = complete_io_pure(self.in_flight_io, self.io_queue_cap);
        if !ok {
            return Err(StreamingBoundsError::IoQueueEmpty);
        }
        self.in_flight_io = next;
        Ok(self.in_flight_io)
    }

    /// Computes a deterministic 64-bit state digest reusing `crate::io_backends::fnv1a_64`.
    #[must_use]
    pub fn digest_u64(&self) -> u64 {
        let mut buf = Vec::with_capacity(40);
        buf.extend_from_slice(&self.budget_bytes.to_le_bytes());
        buf.extend_from_slice(&self.resident_bytes.to_le_bytes());
        buf.extend_from_slice(&self.evicted_bytes_total.to_le_bytes());
        buf.extend_from_slice(&self.io_queue_cap.to_le_bytes());
        buf.extend_from_slice(&self.in_flight_io.to_le_bytes());
        buf.push(self.mip_min);
        buf.push(self.mip_max);
        buf.push(self.current_mip);
        buf.extend_from_slice(&self.residency_mask.bits().to_le_bytes());
        fnv1a_64(&buf)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_residency_budget_and_eviction_bounds() {
        let resident_bytes: u64 = kani::any();
        let budget_bytes: u64 = kani::any();
        let request_bytes: u64 = kani::any();

        let clamped_budget = clamp_streaming_budget_bytes_pure(budget_bytes);
        assert!(
            (MIN_STREAMING_BUDGET_BYTES..=MAX_STREAMING_BUDGET_BYTES).contains(&clamped_budget)
        );

        let (new_resident, evicted_needed, admitted) =
            try_reserve_residency_pure(resident_bytes, budget_bytes, request_bytes);
        let eff_resident = if resident_bytes < budget_bytes {
            resident_bytes
        } else {
            budget_bytes
        };
        assert!(new_resident <= budget_bytes);
        if admitted {
            assert!(evicted_needed == 0);
            assert!(new_resident == eff_resident + request_bytes);
        } else {
            assert!(evicted_needed > 0);
            assert!(new_resident == eff_resident);
            assert!(request_bytes > budget_bytes - eff_resident);
        }
    }

    #[kani::proof]
    fn kani_mip_monotonic_and_io_queue_cap_bounds() {
        let target: u8 = kani::any();
        let mip_min: u8 = kani::any();
        let mip_max: u8 = kani::any();

        let max_allowed = MAX_TRACKED_MIPS - 1;
        let max_bounded = if mip_max > max_allowed {
            max_allowed
        } else {
            mip_max
        };
        let min_bounded = if mip_min > max_bounded {
            max_bounded
        } else {
            mip_min
        };
        let clamped = clamp_mip_target_pure(target, mip_min, mip_max);
        assert!(clamped < MAX_TRACKED_MIPS);
        assert!(min_bounded <= clamped && clamped <= max_bounded);
        assert!(clamp_mip_target_pure(clamped, mip_min, mip_max) == clamped);

        let in_flight: u32 = kani::any();
        let raw_cap: u32 = kani::any();
        let cap = clamp_io_queue_cap_pure(raw_cap);
        assert!((MIN_IN_FLIGHT_IO_QUEUE_CAP..=MAX_IN_FLIGHT_IO_QUEUE_CAP).contains(&cap));

        let (after_enq, _enq_ok) = enqueue_io_pure(in_flight, cap);
        assert!(after_enq <= cap);
        let (after_cmp, _cmp_ok) = complete_io_pure(after_enq, cap);
        assert!(after_cmp <= after_enq);
    }
}
