#![forbid(unsafe_code)]
//! Pure-integer per-frame streaming byte-budget, prefetch queue cap, and
//! overflow-safe cache eviction conservation bounds.

use crate::engine::{DEFAULT_MAX_RETAINED_BLOCKS, RECENT_DELTA_RING_CAPACITY};

/// Minimum allowed per-frame streaming byte budget (1 KiB).
pub const MIN_FRAME_STREAM_BYTES: u64 = 1_024;

/// Default per-frame streaming byte budget (256 KiB).
pub const DEFAULT_FRAME_STREAM_BYTES: u64 = 262_144;

/// Maximum allowed per-frame streaming byte budget (4 MiB).
pub const MAX_FRAME_STREAM_BYTES: u64 = 4_194_304;

/// Minimum allowed prefetch queue capacity.
pub const MIN_PREFETCH_QUEUE_CAP: usize = 1;

/// Default prefetch queue capacity, matching the delta ring capacity.
pub const DEFAULT_PREFETCH_QUEUE_CAP: usize = RECENT_DELTA_RING_CAPACITY;

/// Maximum allowed prefetch queue capacity, matching default retained blocks.
pub const MAX_PREFETCH_QUEUE_CAP: usize = DEFAULT_MAX_RETAINED_BLOCKS;

/// Number of unconditional Kani verification harnesses exported by this module.
pub const STREAMING_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed errors emitted by pure streaming budget and eviction validators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamingBoundError {
    /// Per-frame streaming byte budget fell outside `MIN_FRAME_STREAM_BYTES..=MAX_FRAME_STREAM_BYTES`.
    FrameBudgetOutOfRange { bytes: u64 },
    /// Prefetch queue capacity fell outside `MIN_PREFETCH_QUEUE_CAP..=MAX_PREFETCH_QUEUE_CAP`.
    PrefetchQueueCapOutOfRange { cap: usize },
    /// Eviction accounting violated `retained_bytes + evicted_bytes == prior_bytes`.
    EvictionConservationViolation {
        prior_bytes: u64,
        retained_bytes: u64,
        evicted_bytes: u64,
    },
    /// Retained cache bytes exceeded the configured cache byte ceiling.
    CacheBudgetExceeded {
        retained_bytes: u64,
        max_cache_bytes: u64,
    },
}

/// Overflow-safe outcome of planning cache eviction down to `max_cache_bytes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CacheEvictionOutcome {
    /// Cache byte usage before eviction.
    pub prior_bytes: u64,
    /// Configured maximum cache byte ceiling.
    pub max_cache_bytes: u64,
    /// Cache bytes retained after eviction (`<= max_cache_bytes`).
    pub retained_bytes: u64,
    /// Cache bytes evicted (`prior_bytes - retained_bytes`).
    pub evicted_bytes: u64,
}

/// Clamp a per-frame streaming byte budget into `MIN_FRAME_STREAM_BYTES..=MAX_FRAME_STREAM_BYTES`.
#[must_use]
pub const fn clamp_frame_stream_bytes_pure(bytes: u64) -> u64 {
    if bytes < MIN_FRAME_STREAM_BYTES {
        MIN_FRAME_STREAM_BYTES
    } else if bytes > MAX_FRAME_STREAM_BYTES {
        MAX_FRAME_STREAM_BYTES
    } else {
        bytes
    }
}

/// Validate that a per-frame streaming byte budget lies in `MIN_FRAME_STREAM_BYTES..=MAX_FRAME_STREAM_BYTES`.
pub const fn validate_frame_stream_bytes_pure(bytes: u64) -> Result<u64, StreamingBoundError> {
    if bytes < MIN_FRAME_STREAM_BYTES || bytes > MAX_FRAME_STREAM_BYTES {
        Err(StreamingBoundError::FrameBudgetOutOfRange { bytes })
    } else {
        Ok(bytes)
    }
}

/// Clamp a prefetch queue capacity into `MIN_PREFETCH_QUEUE_CAP..=MAX_PREFETCH_QUEUE_CAP`.
#[must_use]
pub const fn clamp_prefetch_queue_cap_pure(cap: usize) -> usize {
    if cap < MIN_PREFETCH_QUEUE_CAP {
        MIN_PREFETCH_QUEUE_CAP
    } else if cap > MAX_PREFETCH_QUEUE_CAP {
        MAX_PREFETCH_QUEUE_CAP
    } else {
        cap
    }
}

/// Validate that a prefetch queue capacity lies in `MIN_PREFETCH_QUEUE_CAP..=MAX_PREFETCH_QUEUE_CAP`.
pub const fn validate_prefetch_queue_cap_pure(cap: usize) -> Result<usize, StreamingBoundError> {
    if cap < MIN_PREFETCH_QUEUE_CAP || cap > MAX_PREFETCH_QUEUE_CAP {
        Err(StreamingBoundError::PrefetchQueueCapOutOfRange { cap })
    } else {
        Ok(cap)
    }
}

/// Plan an overflow-safe cache eviction so `retained_bytes <= max_cache_bytes`
/// and `retained_bytes + evicted_bytes == prior_bytes`.
#[must_use]
pub const fn plan_cache_eviction_pure(
    prior_bytes: u64,
    max_cache_bytes: u64,
) -> CacheEvictionOutcome {
    let retained_bytes = if prior_bytes > max_cache_bytes {
        max_cache_bytes
    } else {
        prior_bytes
    };
    let evicted_bytes = prior_bytes - retained_bytes;
    CacheEvictionOutcome {
        prior_bytes,
        max_cache_bytes,
        retained_bytes,
        evicted_bytes,
    }
}

/// Strictly verify cache-budget compliance and exact byte conservation on an eviction outcome.
pub const fn validate_cache_eviction_pure(
    outcome: CacheEvictionOutcome,
) -> Result<(), StreamingBoundError> {
    if outcome.retained_bytes > outcome.max_cache_bytes {
        return Err(StreamingBoundError::CacheBudgetExceeded {
            retained_bytes: outcome.retained_bytes,
            max_cache_bytes: outcome.max_cache_bytes,
        });
    }
    match outcome.retained_bytes.checked_add(outcome.evicted_bytes) {
        Some(total) if total == outcome.prior_bytes => Ok(()),
        _ => Err(StreamingBoundError::EvictionConservationViolation {
            prior_bytes: outcome.prior_bytes,
            retained_bytes: outcome.retained_bytes,
            evicted_bytes: outcome.evicted_bytes,
        }),
    }
}

/// Admit as many `incoming_bytes` as fit inside the clamped per-frame budget
/// after `queued_bytes`, returning `(admitted_bytes, deferred_bytes)`.
#[must_use]
pub const fn admit_frame_bytes_pure(
    queued_bytes: u64,
    incoming_bytes: u64,
    frame_budget_bytes: u64,
) -> (u64, u64) {
    let eff_budget = clamp_frame_stream_bytes_pure(frame_budget_bytes);
    let remaining = eff_budget.saturating_sub(queued_bytes);
    let admitted = if incoming_bytes < remaining {
        incoming_bytes
    } else {
        remaining
    };
    let deferred = incoming_bytes - admitted;
    (admitted, deferred)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_frame_stream_budget_and_prefetch_queue_bounds() {
        let raw_budget: u64 = kani::any();
        let eff_budget = clamp_frame_stream_bytes_pure(raw_budget);
        assert!(eff_budget >= MIN_FRAME_STREAM_BYTES && eff_budget <= MAX_FRAME_STREAM_BYTES);
        assert!(validate_frame_stream_bytes_pure(eff_budget).is_ok());

        let raw_cap: usize = kani::any();
        let eff_cap = clamp_prefetch_queue_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_PREFETCH_QUEUE_CAP && eff_cap <= MAX_PREFETCH_QUEUE_CAP);
        assert!(validate_prefetch_queue_cap_pure(eff_cap).is_ok());

        let queued: u64 = kani::any();
        let incoming: u64 = kani::any();
        let (admitted, deferred) = admit_frame_bytes_pure(queued, incoming, raw_budget);
        assert!(admitted <= eff_budget);
        assert!(admitted <= incoming);
        assert!(admitted.checked_add(deferred) == Some(incoming));
    }

    #[kani::proof]
    fn kani_cache_eviction_conservation_exact() {
        let prior_bytes: u64 = kani::any();
        let max_cache_bytes: u64 = kani::any();

        let outcome = plan_cache_eviction_pure(prior_bytes, max_cache_bytes);
        assert!(outcome.retained_bytes <= outcome.max_cache_bytes);
        assert!(outcome.retained_bytes <= outcome.prior_bytes);
        assert!(outcome.retained_bytes.checked_add(outcome.evicted_bytes) == Some(prior_bytes));
        assert!(validate_cache_eviction_pure(outcome).is_ok());
    }
}
