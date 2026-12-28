//! Pure-integer batch chunk-size ceiling clamping, overflow-safe ingestion
//! cursor slicing (`offset + len <= total`), and exact
//! `accepted + skipped + rejected == total` conservation for
//! `ef-scryfall-bulk-ingest`.

use crate::types::IngestStats;

/// Minimum allowed Scryfall bulk ingestion chunk size.
pub const MIN_SCRYFALL_CHUNK_SIZE: usize = 1;

/// Maximum allowed Scryfall bulk ingestion chunk size.
pub const MAX_SCRYFALL_CHUNK_SIZE: usize = 4_096;

/// Default Scryfall bulk ingestion chunk size when unspecified.
pub const DEFAULT_SCRYFALL_CHUNK_SIZE: usize = 256;

/// Number of unconditional Kani proof harnesses in this module.
pub const SCRYFALL_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Errors returned by bounded Scryfall chunk, cursor, or accounting checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScryfallBoundsError {
    /// Requested cursor slice `[offset, offset + len)` overflowed or exceeded `total`.
    CursorOutOfBounds,
    /// Accounting violated `accepted + skipped + rejected == total`.
    ConservationMismatch {
        /// Exact `u128` sum of accepted, skipped, and rejected.
        sum: u128,
        /// Declared total record count.
        total: u64,
    },
    /// Arithmetic overflowed target integer width.
    CounterOverflow,
}

/// Overflow-safe ingestion cursor slice strictly bounded within `0..=total`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScryfallCursorSlice {
    /// Clamped start offset (`<= total`).
    pub offset: usize,
    /// Clamped slice length (`offset + len <= total`).
    pub len: usize,
    /// Total source record count.
    pub total: usize,
}

impl ScryfallCursorSlice {
    /// Returns `true` when `offset + len` does not overflow and is `<= total`.
    #[must_use]
    pub const fn is_within_bounds(self) -> bool {
        match self.offset.checked_add(self.len) {
            Some(end) => end <= self.total,
            None => false,
        }
    }

    /// Returns the exclusive end offset clamped safely to `total`.
    #[must_use]
    pub const fn end_offset(self) -> usize {
        let end = self.offset.saturating_add(self.len);
        if end > self.total { self.total } else { end }
    }
}

/// Exact disposition counters conserving
/// `accepted + skipped + rejected == total`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScryfallIngestAccounting {
    /// Records accepted and normalized into canonical entries.
    pub accepted: u64,
    /// Records skipped (non-playable or duplicate printings).
    pub skipped: u64,
    /// Records rejected due to schema or parsing errors.
    pub rejected: u64,
    /// Declared total records processed.
    pub total: u64,
}

impl ScryfallIngestAccounting {
    /// Exact `u128` sum of `accepted`, `skipped`, and `rejected`.
    #[must_use]
    pub const fn sum_u128(self) -> u128 {
        (self.accepted as u128) + (self.skipped as u128) + (self.rejected as u128)
    }

    /// Returns `true` when `accepted + skipped + rejected == total`.
    #[must_use]
    pub const fn is_conserved(self) -> bool {
        self.sum_u128() == (self.total as u128)
    }

    /// Validates exact record conservation, returning `total` on success.
    ///
    /// # Errors
    ///
    /// Returns [`ScryfallBoundsError::ConservationMismatch`] when the sum
    /// differs from `total`.
    pub const fn validate_conservation_pure(self) -> Result<u64, ScryfallBoundsError> {
        let sum = self.sum_u128();
        if sum == (self.total as u128) {
            Ok(self.total)
        } else {
            Err(ScryfallBoundsError::ConservationMismatch {
                sum,
                total: self.total,
            })
        }
    }
}

/// Clamps a requested chunk size into
/// `[MIN_SCRYFALL_CHUNK_SIZE, MAX_SCRYFALL_CHUNK_SIZE]`.
#[must_use]
pub const fn clamp_scryfall_chunk_size_pure(requested_len: usize) -> usize {
    if requested_len < MIN_SCRYFALL_CHUNK_SIZE {
        MIN_SCRYFALL_CHUNK_SIZE
    } else if requested_len > MAX_SCRYFALL_CHUNK_SIZE {
        MAX_SCRYFALL_CHUNK_SIZE
    } else {
        requested_len
    }
}

/// Returns an overflow-safe [`ScryfallCursorSlice`] satisfying
/// `offset + len <= total` and `len <= clamp_scryfall_chunk_size_pure(requested_len)`.
#[must_use]
pub const fn slice_scryfall_cursor_clamped_pure(
    total: usize,
    offset: usize,
    requested_len: usize,
) -> ScryfallCursorSlice {
    let eff_cap = clamp_scryfall_chunk_size_pure(requested_len);
    let eff_offset = if offset > total { total } else { offset };
    let remaining = total - eff_offset;
    let len = if remaining > eff_cap {
        eff_cap
    } else {
        remaining
    };
    ScryfallCursorSlice {
        offset: eff_offset,
        len,
        total,
    }
}

/// Strictly validates that `[offset, offset + len)` does not overflow and lies
/// inside `0..=total`.
///
/// # Errors
///
/// Returns [`ScryfallBoundsError::CursorOutOfBounds`] on `usize` overflow or
/// when `offset + len > total`.
pub const fn slice_scryfall_cursor_checked_pure(
    total: usize,
    offset: usize,
    len: usize,
) -> Result<ScryfallCursorSlice, ScryfallBoundsError> {
    match offset.checked_add(len) {
        Some(end) if end <= total => Ok(ScryfallCursorSlice { offset, len, total }),
        _ => Err(ScryfallBoundsError::CursorOutOfBounds),
    }
}

/// Validates exact conservation on a crate [`IngestStats`] summary:
/// `ingested_cards + skipped_non_playable + skipped_duplicates == input_entries`.
///
/// # Errors
///
/// Returns [`ScryfallBoundsError::ConservationMismatch`] when counts do not
/// reconcile.
pub const fn validate_ingest_stats_conservation(
    stats: &IngestStats,
) -> Result<u64, ScryfallBoundsError> {
    let skipped = (stats.skipped_non_playable as u128) + (stats.skipped_duplicates as u128);
    let sum = (stats.ingested_cards as u128) + skipped;
    if sum == (stats.input_entries as u128) {
        Ok(stats.input_entries as u64)
    } else {
        Err(ScryfallBoundsError::ConservationMismatch {
            sum,
            total: stats.input_entries as u64,
        })
    }
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_scryfall_chunk_and_cursor_overflow_safe() {
        let total: usize = kani::any();
        let offset: usize = kani::any();
        let requested_len: usize = kani::any();

        let eff_cap = clamp_scryfall_chunk_size_pure(requested_len);
        assert!(eff_cap >= MIN_SCRYFALL_CHUNK_SIZE);
        assert!(eff_cap <= MAX_SCRYFALL_CHUNK_SIZE);
        assert_eq!(clamp_scryfall_chunk_size_pure(eff_cap), eff_cap);

        let slice = slice_scryfall_cursor_clamped_pure(total, offset, requested_len);
        assert!(slice.is_within_bounds());
        assert!(slice.offset <= total);
        assert!(slice.len <= eff_cap);
        assert!(slice.end_offset() <= total);

        match slice_scryfall_cursor_checked_pure(total, offset, requested_len) {
            Ok(checked) => {
                assert!(checked.is_within_bounds());
                assert_eq!(checked.offset, offset);
                assert_eq!(checked.len, requested_len);
                assert_eq!(checked.total, total);
            }
            Err(ScryfallBoundsError::CursorOutOfBounds) => {
                let valid = match offset.checked_add(requested_len) {
                    Some(end) => end <= total,
                    None => false,
                };
                assert!(!valid);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_scryfall_ingest_accounting_exact_conservation() {
        let acct = ScryfallIngestAccounting {
            accepted: kani::any(),
            skipped: kani::any(),
            rejected: kani::any(),
            total: kani::any(),
        };
        let expected_sum =
            (acct.accepted as u128) + (acct.skipped as u128) + (acct.rejected as u128);
        assert_eq!(acct.sum_u128(), expected_sum);

        match acct.validate_conservation_pure() {
            Ok(out) => {
                assert_eq!(out, acct.total);
                assert_eq!(expected_sum, acct.total as u128);
            }
            Err(ScryfallBoundsError::ConservationMismatch { sum, total }) => {
                assert_eq!(sum, expected_sum);
                assert_eq!(total, acct.total);
                assert!(expected_sum != acct.total as u128);
            }
            Err(_) => unreachable!(),
        }
    }
}
