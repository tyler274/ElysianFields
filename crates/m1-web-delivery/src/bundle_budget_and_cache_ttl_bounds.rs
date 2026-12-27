#![forbid(unsafe_code)]
//! Pure-integer WASM bundle compressed byte-budget clamping, cache TTL second
//! bounds, and checked chunk-count sizing for `m1-web-delivery`.
//!
//! Reuses [`MOUNT_PREFIX`] from [`crate::subpath`]. Zero floats, zero unordered
//! maps, zero wall-clock APIs, zero PRNG, and `wasm32`-clean.

use std::fmt;

use crate::subpath::MOUNT_PREFIX;

/// Re-exported canonical mount prefix (`"/elysianfields"`).
pub const WEB_DELIVERY_MOUNT_PREFIX: &str = MOUNT_PREFIX;

/// Maximum compressed WASM bundle byte budget (16 MiB).
pub const MAX_WASM_BUNDLE_BYTES: u64 = 16 * 1024 * 1024;

/// Default target compressed WASM bundle byte budget (8 MiB).
pub const DEFAULT_WASM_BUNDLE_BUDGET_BYTES: u64 = 8 * 1024 * 1024;

/// Minimum allowed HTTP cache TTL in seconds (`0` = no caching).
pub const MIN_CACHE_TTL_SECONDS: u32 = 0;

/// Default HTTP cache TTL in seconds (`1` hour).
pub const DEFAULT_CACHE_TTL_SECONDS: u32 = 3_600;

/// Maximum allowed HTTP cache TTL in seconds (`365` days).
pub const MAX_CACHE_TTL_SECONDS: u32 = 31_536_000;

/// Minimum allowed streaming bundle chunk size in bytes (`64` KiB).
pub const MIN_BUNDLE_CHUNK_BYTES: u64 = 64 * 1024;

/// Default streaming bundle chunk size in bytes (`512` KiB).
pub const DEFAULT_BUNDLE_CHUNK_BYTES: u64 = 512 * 1024;

/// Maximum allowed streaming bundle chunk size in bytes (`4` MiB).
pub const MAX_BUNDLE_CHUNK_BYTES: u64 = 4 * 1024 * 1024;

/// Number of unconditional Kani proof harnesses provided by this module.
pub const WEB_DELIVERY_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Typed validation errors emitted by fail-closed web delivery bounds checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WebDeliveryBoundsError {
    /// Compressed WASM bundle exceeded `max_bytes`.
    BundleExceedsBudget {
        /// Observed or requested compressed byte size.
        size_bytes: u64,
        /// Maximum allowed compressed byte size.
        max_bytes: u64,
    },
    /// Cache TTL exceeded `max` seconds.
    InvalidCacheTtlSeconds {
        /// Requested cache TTL in seconds.
        requested: u32,
        /// Maximum allowed cache TTL in seconds.
        max: u32,
    },
    /// Chunk size fell outside `[min, max]` bytes.
    InvalidChunkSizeBytes {
        /// Requested chunk size in bytes.
        requested: u64,
        /// Minimum allowed chunk size in bytes.
        min: u64,
        /// Maximum allowed chunk size in bytes.
        max: u64,
    },
}

impl fmt::Display for WebDeliveryBoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BundleExceedsBudget {
                size_bytes,
                max_bytes,
            } => write!(
                f,
                "wasm bundle size {size_bytes} bytes exceeds budget {max_bytes}"
            ),
            Self::InvalidCacheTtlSeconds { requested, max } => {
                write!(f, "cache TTL {requested}s exceeds max {max}s")
            }
            Self::InvalidChunkSizeBytes {
                requested,
                min,
                max,
            } => write!(f, "chunk size {requested} bytes outside [{min}, {max}]"),
        }
    }
}

impl std::error::Error for WebDeliveryBoundsError {}

/// Clamps a compressed WASM bundle byte size into `[0, MAX_WASM_BUNDLE_BYTES]`.
#[must_use]
pub const fn clamp_wasm_bundle_bytes_pure(requested_bytes: u64) -> u64 {
    if requested_bytes > MAX_WASM_BUNDLE_BYTES {
        MAX_WASM_BUNDLE_BYTES
    } else {
        requested_bytes
    }
}

/// Fail-closed check ensuring a compressed WASM bundle fits within budget.
pub const fn validate_wasm_bundle_bytes_pure(
    size_bytes: u64,
) -> Result<u64, WebDeliveryBoundsError> {
    if size_bytes > MAX_WASM_BUNDLE_BYTES {
        return Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        });
    }
    Ok(size_bytes)
}

/// Clamps a cache TTL into `[MIN_CACHE_TTL_SECONDS, MAX_CACHE_TTL_SECONDS]`.
#[must_use]
pub const fn clamp_cache_ttl_seconds_pure(requested_seconds: u32) -> u32 {
    if requested_seconds > MAX_CACHE_TTL_SECONDS {
        MAX_CACHE_TTL_SECONDS
    } else {
        requested_seconds
    }
}

/// Fail-closed check ensuring a cache TTL does not exceed `MAX_CACHE_TTL_SECONDS`.
pub const fn validate_cache_ttl_seconds_pure(
    requested_seconds: u32,
) -> Result<u32, WebDeliveryBoundsError> {
    if requested_seconds > MAX_CACHE_TTL_SECONDS {
        return Err(WebDeliveryBoundsError::InvalidCacheTtlSeconds {
            requested: requested_seconds,
            max: MAX_CACHE_TTL_SECONDS,
        });
    }
    Ok(requested_seconds)
}

/// Clamps a streaming bundle chunk size into `[MIN_BUNDLE_CHUNK_BYTES, MAX_BUNDLE_CHUNK_BYTES]`.
#[must_use]
pub const fn clamp_bundle_chunk_bytes_pure(requested_bytes: u64) -> u64 {
    if requested_bytes < MIN_BUNDLE_CHUNK_BYTES {
        MIN_BUNDLE_CHUNK_BYTES
    } else if requested_bytes > MAX_BUNDLE_CHUNK_BYTES {
        MAX_BUNDLE_CHUNK_BYTES
    } else {
        requested_bytes
    }
}

/// Computes the exact ceiling chunk count for a validated bundle and chunk size.
pub const fn compute_bundle_chunk_count_checked_pure(
    bundle_bytes: u64,
    chunk_bytes: u64,
) -> Result<u64, WebDeliveryBoundsError> {
    if bundle_bytes > MAX_WASM_BUNDLE_BYTES {
        return Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes: bundle_bytes,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        });
    }
    if chunk_bytes < MIN_BUNDLE_CHUNK_BYTES || chunk_bytes > MAX_BUNDLE_CHUNK_BYTES {
        return Err(WebDeliveryBoundsError::InvalidChunkSizeBytes {
            requested: chunk_bytes,
            min: MIN_BUNDLE_CHUNK_BYTES,
            max: MAX_BUNDLE_CHUNK_BYTES,
        });
    }
    if bundle_bytes == 0 {
        return Ok(0);
    }
    Ok(((bundle_bytes - 1) / chunk_bytes) + 1)
}

/// Clamps both inputs and returns the overflow-free ceiling chunk count.
#[must_use]
pub const fn compute_bundle_chunk_count_clamped_pure(bundle_bytes: u64, chunk_bytes: u64) -> u64 {
    let eff_bundle = clamp_wasm_bundle_bytes_pure(bundle_bytes);
    let eff_chunk = clamp_bundle_chunk_bytes_pure(chunk_bytes);
    if eff_bundle == 0 {
        return 0;
    }
    ((eff_bundle - 1) / eff_chunk) + 1
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_wasm_bundle_budget_and_cache_ttl_bounds() {
        let bundle_bytes: u64 = kani::any();
        let ttl_seconds: u32 = kani::any();

        let clamped_bundle = clamp_wasm_bundle_bytes_pure(bundle_bytes);
        assert!(clamped_bundle <= MAX_WASM_BUNDLE_BYTES);
        assert!(
            validate_wasm_bundle_bytes_pure(bundle_bytes).is_ok()
                == (bundle_bytes <= MAX_WASM_BUNDLE_BYTES)
        );

        let clamped_ttl = clamp_cache_ttl_seconds_pure(ttl_seconds);
        assert!(clamped_ttl <= MAX_CACHE_TTL_SECONDS);
        assert!(
            validate_cache_ttl_seconds_pure(ttl_seconds).is_ok()
                == (ttl_seconds <= MAX_CACHE_TTL_SECONDS)
        );
    }

    #[kani::proof]
    fn proof_bundle_chunk_count_ceiling_exact_and_bounded() {
        let bundle_bytes: u64 = kani::any();
        let chunk_bytes: u64 = kani::any();

        let eff_bundle = clamp_wasm_bundle_bytes_pure(bundle_bytes);
        let eff_chunk = clamp_bundle_chunk_bytes_pure(chunk_bytes);
        let chunks = compute_bundle_chunk_count_clamped_pure(bundle_bytes, chunk_bytes);

        let max_chunks = MAX_WASM_BUNDLE_BYTES / MIN_BUNDLE_CHUNK_BYTES;
        assert!(chunks <= max_chunks);
        if eff_bundle == 0 {
            assert!(chunks == 0);
        } else {
            assert!(chunks >= 1);
            assert!(chunks * eff_chunk >= eff_bundle);
            assert!((chunks - 1) * eff_chunk < eff_bundle);
        }

        let checked = compute_bundle_chunk_count_checked_pure(bundle_bytes, chunk_bytes);
        let inputs_ok = bundle_bytes <= MAX_WASM_BUNDLE_BYTES
            && chunk_bytes >= MIN_BUNDLE_CHUNK_BYTES
            && chunk_bytes <= MAX_BUNDLE_CHUNK_BYTES;
        assert!(checked.is_ok() == inputs_ok);
        if inputs_ok {
            assert!(checked == Ok(chunks));
        }
    }
}
