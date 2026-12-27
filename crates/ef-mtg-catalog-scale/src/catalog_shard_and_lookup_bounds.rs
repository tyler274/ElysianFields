//! Pure-integer shard routing index bounds, overflow-safe lookup page slicing,
//! and idempotent cache capacity clamping for large offline MTG catalogs.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations so they remain deterministic and
//! `wasm32`-clean.

#![forbid(unsafe_code)]

use crate::generator::{CANONICAL_AUDIT_CARD_COUNT, CANONICAL_CHUNK_SIZE};
use crate::ratchet::BPS_SCALE;

/// Maximum number of catalog shards supported by deterministic hash routing.
pub const MAX_CATALOG_SHARDS: u32 = 256;

/// Default shard count for offline 28,000+ card catalogs.
pub const DEFAULT_CATALOG_SHARDS: u32 = 16;

/// Maximum entries returned in a single bounded lookup page.
pub const MAX_LOOKUP_PAGE_LEN: usize = 4_096;

/// Minimum supported entry count for the bounded catalog lookup cache.
pub const MIN_CACHE_CAPACITY: usize = 64;

/// Maximum supported entry count for the bounded catalog lookup cache.
pub const MAX_CACHE_CAPACITY: usize = 65_536;

/// Default cache capacity aligned with [`CANONICAL_CHUNK_SIZE`].
pub const DEFAULT_CACHE_CAPACITY: usize = CANONICAL_CHUNK_SIZE;

/// Reference catalog size reused from [`CANONICAL_AUDIT_CARD_COUNT`].
pub const CANONICAL_TOTAL_CARDS: usize = CANONICAL_AUDIT_CARD_COUNT;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const CATALOG_SCALE_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures returned by shard-routing and lookup-page checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogBoundsError {
    /// Requested shard count was zero or exceeded [`MAX_CATALOG_SHARDS`].
    InvalidShardCount { shard_count: u32 },
    /// Computing `offset + len` overflowed `usize`.
    PageRangeOverflow,
    /// Lookup page length exceeded [`MAX_LOOKUP_PAGE_LEN`].
    PageLengthExceeded { len: usize, max_len: usize },
    /// Lookup page extended past the end of the catalog (`offset + len > total`).
    PageOutOfBounds {
        offset: usize,
        len: usize,
        total: usize,
    },
}

/// Validated half-open lookup page `[offset, offset + len)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRange {
    /// Starting zero-based item offset.
    pub offset: usize,
    /// Number of items in this page (`<= MAX_LOOKUP_PAGE_LEN`).
    pub len: usize,
}

impl PageRange {
    /// Returns the exclusive end index if `offset + len` does not overflow.
    #[must_use]
    pub const fn end_checked(self) -> Option<usize> {
        self.offset.checked_add(self.len)
    }
}

/// Clamps a requested shard count into `1..=MAX_CATALOG_SHARDS`.
#[must_use]
pub const fn clamp_shard_count_pure(requested: u32) -> u32 {
    if requested == 0 {
        1
    } else if requested > MAX_CATALOG_SHARDS {
        MAX_CATALOG_SHARDS
    } else {
        requested
    }
}

/// Routes a 64-bit key hash into `0..shard_count`, failing closed when
/// `shard_count` is zero or exceeds [`MAX_CATALOG_SHARDS`].
pub const fn route_shard_index_pure(
    hash: u64,
    shard_count: u32,
) -> Result<u32, CatalogBoundsError> {
    if shard_count == 0 || shard_count > MAX_CATALOG_SHARDS {
        return Err(CatalogBoundsError::InvalidShardCount { shard_count });
    }
    Ok((hash % (shard_count as u64)) as u32)
}

/// Clamps `requested_shards` into `1..=MAX_CATALOG_SHARDS` and routes `hash`
/// strictly inside `0..clamped_shards`.
#[must_use]
pub const fn route_shard_index_clamped_pure(hash: u64, requested_shards: u32) -> u32 {
    let eff = clamp_shard_count_pure(requested_shards);
    (hash % (eff as u64)) as u32
}

/// Clamps a requested cache capacity into `MIN_CACHE_CAPACITY..=MAX_CACHE_CAPACITY`.
#[must_use]
pub const fn clamp_default_cache_capacity_pure(requested: usize) -> usize {
    if requested < MIN_CACHE_CAPACITY {
        MIN_CACHE_CAPACITY
    } else if requested > MAX_CACHE_CAPACITY {
        MAX_CACHE_CAPACITY
    } else {
        requested
    }
}

/// Clamps a requested cache capacity inside an ordered subrange of
/// `0..=MAX_CACHE_CAPACITY`.
#[must_use]
pub const fn clamp_cache_capacity_pure(requested: usize, min_cap: usize, max_cap: usize) -> usize {
    let capped_max = if max_cap > MAX_CACHE_CAPACITY {
        MAX_CACHE_CAPACITY
    } else {
        max_cap
    };
    let eff_min = if min_cap > capped_max {
        capped_max
    } else {
        min_cap
    };
    if requested < eff_min {
        eff_min
    } else if requested > capped_max {
        capped_max
    } else {
        requested
    }
}

/// Strictly validates a lookup page against [`MAX_LOOKUP_PAGE_LEN`], `usize`
/// overflow, and total catalog cardinality.
pub const fn validate_lookup_page_pure(
    offset: usize,
    len: usize,
    total: usize,
) -> Result<PageRange, CatalogBoundsError> {
    if len > MAX_LOOKUP_PAGE_LEN {
        return Err(CatalogBoundsError::PageLengthExceeded {
            len,
            max_len: MAX_LOOKUP_PAGE_LEN,
        });
    }
    let Some(end) = offset.checked_add(len) else {
        return Err(CatalogBoundsError::PageRangeOverflow);
    };
    if end > total {
        return Err(CatalogBoundsError::PageOutOfBounds { offset, len, total });
    }
    Ok(PageRange { offset, len })
}

/// Clamps a lookup request into a guaranteed-valid [`PageRange`] where
/// `offset + len <= total` and `len <= MAX_LOOKUP_PAGE_LEN`.
#[must_use]
pub const fn slice_lookup_page_clamped_pure(
    offset: usize,
    requested_len: usize,
    total: usize,
) -> PageRange {
    if offset >= total {
        return PageRange {
            offset: total,
            len: 0,
        };
    }
    let remaining = total - offset;
    let max_allowed = if remaining < MAX_LOOKUP_PAGE_LEN {
        remaining
    } else {
        MAX_LOOKUP_PAGE_LEN
    };
    let len = if requested_len > max_allowed {
        max_allowed
    } else {
        requested_len
    };
    PageRange { offset, len }
}

/// Computes a shard's share of total catalog items in basis points
/// (`0..=BPS_SCALE`) using overflow-free `u128` integer arithmetic.
#[must_use]
pub const fn shard_load_share_bps_pure(shard_items: u64, total_items: u64) -> u32 {
    if total_items == 0 {
        return 0;
    }
    let bounded = if shard_items > total_items {
        total_items
    } else {
        shard_items
    };
    let num = (bounded as u128) * (BPS_SCALE as u128);
    (num / (total_items as u128)) as u32
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        BPS_SCALE, MAX_CACHE_CAPACITY, MAX_CATALOG_SHARDS, MAX_LOOKUP_PAGE_LEN, MIN_CACHE_CAPACITY,
        clamp_default_cache_capacity_pure, clamp_shard_count_pure, route_shard_index_clamped_pure,
        route_shard_index_pure, shard_load_share_bps_pure, slice_lookup_page_clamped_pure,
        validate_lookup_page_pure,
    };

    #[kani::proof]
    fn kani_shard_routing_and_cache_capacity_bounds() {
        let hash: u64 = kani::any();
        let shard_count: u32 = kani::any();
        let requested_cap: usize = kani::any();

        let routed = route_shard_index_pure(hash, shard_count);
        let valid_shards = shard_count >= 1 && shard_count <= MAX_CATALOG_SHARDS;
        assert_eq!(routed.is_ok(), valid_shards);
        if let Ok(idx) = routed {
            assert!(idx < shard_count);
            assert!(idx < MAX_CATALOG_SHARDS);
        }

        let clamped_shards = clamp_shard_count_pure(shard_count);
        assert!(clamped_shards >= 1 && clamped_shards <= MAX_CATALOG_SHARDS);
        assert!(route_shard_index_clamped_pure(hash, shard_count) < clamped_shards);

        let cap = clamp_default_cache_capacity_pure(requested_cap);
        assert!(cap >= MIN_CACHE_CAPACITY && cap <= MAX_CACHE_CAPACITY);
        assert_eq!(clamp_default_cache_capacity_pure(cap), cap);
    }

    #[kani::proof]
    fn kani_lookup_page_bounds_and_overflow_safe() {
        let offset: usize = kani::any();
        let len: usize = kani::any();
        let total: usize = kani::any();
        let shard_items: u64 = kani::any();
        let total_items: u64 = kani::any();

        let valid = validate_lookup_page_pure(offset, len, total);
        let expected_ok =
            len <= MAX_LOOKUP_PAGE_LEN && offset.checked_add(len).is_some_and(|end| end <= total);
        assert_eq!(valid.is_ok(), expected_ok);

        let clamped = slice_lookup_page_clamped_pure(offset, len, total);
        assert!(clamped.len <= MAX_LOOKUP_PAGE_LEN);
        assert!(clamped.offset <= total);
        assert!(clamped.end_checked().is_some_and(|end| end <= total));

        let bps = shard_load_share_bps_pure(shard_items, total_items);
        assert!(bps <= BPS_SCALE);
        if total_items == 0 {
            assert_eq!(bps, 0);
        }
    }
}
