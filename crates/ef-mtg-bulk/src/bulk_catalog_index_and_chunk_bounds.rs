//! Pure-integer bulk catalog chunk slicing (`offset + len <= total`,
//! overflow-safe), chunk-size ceiling clamping, and exact
//! `processed + skipped + rejected` accounting for `ef-mtg-bulk`.

/// Minimum allowed bulk catalog chunk size.
pub const MIN_BULK_CHUNK_SIZE: usize = 1;

/// Maximum allowed bulk catalog chunk size.
pub const MAX_BULK_CHUNK_SIZE: usize = 4_096;

/// Default bulk catalog chunk size when unspecified.
pub const DEFAULT_BULK_CHUNK_SIZE: usize = 256;

/// Number of unconditional Kani proof harnesses in this module.
pub const BULK_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded bulk chunk validation or accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkBoundsError {
    /// Incrementing an accounting counter would overflow `u32::MAX`.
    CounterOverflow,
    /// Requested chunk `[offset, offset + len)` overflowed or exceeded `total`.
    ChunkOutOfBounds,
}

/// Disposition recorded for each record inside a bulk catalog chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkChunkDisposition {
    /// Record parsed and imported successfully.
    Processed,
    /// Record skipped idempotently.
    Skipped,
    /// Record rejected due to validation or parsing failure.
    Rejected,
}

/// Overflow-safe chunk slice bounded strictly within `0..=total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkChunkSlice {
    /// Clamped starting index (`<= total`).
    pub offset: usize,
    /// Clamped chunk element count (`offset + len <= total`).
    pub len: usize,
    /// Total catalog size used to bound this slice.
    pub total: usize,
}

impl BulkChunkSlice {
    /// Returns `true` when `offset + len` does not overflow and is `<= total`.
    #[must_use]
    pub const fn is_within_bounds(self) -> bool {
        match self.offset.checked_add(self.len) {
            Some(end) => end <= self.total,
            None => false,
        }
    }

    /// Returns the exclusive end index, clamped to `total` if invalid.
    #[must_use]
    pub const fn end_offset(self) -> usize {
        let end = self.offset.saturating_add(self.len);
        if end > self.total { self.total } else { end }
    }
}

/// Exact disposition counters for a bulk catalog chunk.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BulkChunkAccounting {
    /// Successfully processed record count.
    pub processed: u32,
    /// Skipped record count.
    pub skipped: u32,
    /// Rejected record count.
    pub rejected: u32,
}

impl BulkChunkAccounting {
    /// Exact total across `processed`, `skipped`, and `rejected`.
    #[must_use]
    pub const fn total_accounted(self) -> u64 {
        (self.processed as u64) + (self.skipped as u64) + (self.rejected as u64)
    }

    /// Returns `true` when `processed + skipped + rejected == submitted`.
    #[must_use]
    pub const fn is_conserved(self, submitted: u64) -> bool {
        self.total_accounted() == submitted
    }

    /// Advances the matching counter by exact `1`, failing closed on `u32::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`BulkBoundsError::CounterOverflow`] if the target counter is
    /// already at `u32::MAX`.
    pub const fn step_checked(
        mut self,
        disposition: BulkChunkDisposition,
    ) -> Result<Self, BulkBoundsError> {
        let slot = match disposition {
            BulkChunkDisposition::Processed => &mut self.processed,
            BulkChunkDisposition::Skipped => &mut self.skipped,
            BulkChunkDisposition::Rejected => &mut self.rejected,
        };
        let Some(next) = slot.checked_add(1) else {
            return Err(BulkBoundsError::CounterOverflow);
        };
        *slot = next;
        Ok(self)
    }
}

/// Clamps a requested chunk size into
/// `[MIN_BULK_CHUNK_SIZE, MAX_BULK_CHUNK_SIZE]`.
#[must_use]
pub const fn clamp_bulk_chunk_size_pure(requested_len: usize) -> usize {
    if requested_len < MIN_BULK_CHUNK_SIZE {
        MIN_BULK_CHUNK_SIZE
    } else if requested_len > MAX_BULK_CHUNK_SIZE {
        MAX_BULK_CHUNK_SIZE
    } else {
        requested_len
    }
}

/// Produces an overflow-safe [`BulkChunkSlice`] satisfying
/// `offset + len <= total` and `len <= clamp_bulk_chunk_size_pure(requested_len)`.
#[must_use]
pub const fn slice_bulk_catalog_chunk_pure(
    total: usize,
    offset: usize,
    requested_len: usize,
) -> BulkChunkSlice {
    let eff_cap = clamp_bulk_chunk_size_pure(requested_len);
    let eff_offset = if offset > total { total } else { offset };
    let remaining = total - eff_offset;
    let len = if remaining > eff_cap {
        eff_cap
    } else {
        remaining
    };
    BulkChunkSlice {
        offset: eff_offset,
        len,
        total,
    }
}

/// Strictly validates that `[offset, offset + len)` does not overflow and stays
/// within `total`.
///
/// # Errors
///
/// Returns [`BulkBoundsError::ChunkOutOfBounds`] on `usize` overflow or when
/// `offset + len > total`.
pub const fn slice_chunk_checked_pure(
    total: usize,
    offset: usize,
    len: usize,
) -> Result<BulkChunkSlice, BulkBoundsError> {
    match offset.checked_add(len) {
        Some(end) if end <= total => Ok(BulkChunkSlice { offset, len, total }),
        _ => Err(BulkBoundsError::ChunkOutOfBounds),
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_bulk_chunk_slice_overflow_safe_and_bounded() {
        let total: usize = kani::any();
        let offset: usize = kani::any();
        let requested_len: usize = kani::any();

        let eff_cap = clamp_bulk_chunk_size_pure(requested_len);
        assert!(eff_cap >= MIN_BULK_CHUNK_SIZE);
        assert!(eff_cap <= MAX_BULK_CHUNK_SIZE);

        let slice = slice_bulk_catalog_chunk_pure(total, offset, requested_len);
        assert!(slice.is_within_bounds());
        assert!(slice.offset <= total);
        assert!(slice.len <= eff_cap);
        assert_eq!(slice.total, total);
        assert!(slice.end_offset() <= total);

        match slice_chunk_checked_pure(total, offset, requested_len) {
            Ok(checked) => {
                assert!(checked.is_within_bounds());
                assert_eq!(checked.offset, offset);
                assert_eq!(checked.len, requested_len);
                assert_eq!(checked.total, total);
            }
            Err(BulkBoundsError::ChunkOutOfBounds) => {
                let valid = match offset.checked_add(requested_len) {
                    Some(end) => end <= total,
                    None => false,
                };
                assert!(!valid);
            }
            Err(BulkBoundsError::CounterOverflow) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_bulk_chunk_accounting_exact_conservation() {
        let processed: u32 = kani::any();
        let skipped: u32 = kani::any();
        let rejected: u32 = kani::any();
        let tag: u8 = kani::any();

        let disp = match tag % 3 {
            0 => BulkChunkDisposition::Processed,
            1 => BulkChunkDisposition::Skipped,
            _ => BulkChunkDisposition::Rejected,
        };
        let acct = BulkChunkAccounting {
            processed,
            skipped,
            rejected,
        };

        match acct.step_checked(disp) {
            Ok(next) => {
                assert_eq!(next.total_accounted(), acct.total_accounted() + 1);
                match disp {
                    BulkChunkDisposition::Processed => {
                        assert_eq!(next.processed, processed + 1);
                        assert_eq!(next.skipped, skipped);
                        assert_eq!(next.rejected, rejected);
                    }
                    BulkChunkDisposition::Skipped => {
                        assert_eq!(next.processed, processed);
                        assert_eq!(next.skipped, skipped + 1);
                        assert_eq!(next.rejected, rejected);
                    }
                    BulkChunkDisposition::Rejected => {
                        assert_eq!(next.processed, processed);
                        assert_eq!(next.skipped, skipped);
                        assert_eq!(next.rejected, rejected + 1);
                    }
                }
            }
            Err(BulkBoundsError::CounterOverflow) => match disp {
                BulkChunkDisposition::Processed => assert_eq!(processed, u32::MAX),
                BulkChunkDisposition::Skipped => assert_eq!(skipped, u32::MAX),
                BulkChunkDisposition::Rejected => assert_eq!(rejected, u32::MAX),
            },
            Err(BulkBoundsError::ChunkOutOfBounds) => unreachable!(),
        }
    }
}
