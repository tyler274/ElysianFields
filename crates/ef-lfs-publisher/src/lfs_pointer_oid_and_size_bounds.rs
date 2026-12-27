#![forbid(unsafe_code)]
//! Git-LFS pointer OID lowercase 64-hex validation, object size ceiling clamping,
//! and overflow-safe batch byte accounting.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use serde::{Deserialize, Serialize};

use crate::pack_index::CDN_PACK_SCHEMA_VERSION;

/// Required length of a canonical Git-LFS lowercase hexadecimal OID string.
pub const LFS_OID_HEX_LEN: usize = 64;

/// Minimum legal payload size for a tracked LFS object in bytes.
pub const MIN_LFS_OBJECT_SIZE_BYTES: u64 = 1;

/// Default maximum payload size for a single LFS object (512 MiB).
pub const DEFAULT_MAX_LFS_OBJECT_BYTES: u64 = 512 * 1024 * 1024;

/// Hard maximum payload size ceiling for a single LFS object (2 GiB).
pub const HARD_MAX_LFS_OBJECT_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Default cumulative byte budget for a single publication batch (4 GiB).
pub const DEFAULT_MAX_LFS_BATCH_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Re-exported CDN pack schema version from [`crate::pack_index`].
pub const PUBLISHER_CDN_PACK_SCHEMA_VERSION: u32 = CDN_PACK_SCHEMA_VERSION;

/// Deterministic error returned when LFS pointer OID, size, or batch bounds fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LfsPointerBoundError {
    /// OID byte slice length did not equal [`LFS_OID_HEX_LEN`].
    InvalidOidLength { actual_len: usize },
    /// OID contained an uppercase hex digit or non-hex byte.
    InvalidOidCharacter { index: usize, byte: u8 },
    /// Object size was zero or exceeded the clamped ceiling.
    ObjectSizeOutOfBounds { size_bytes: u64, max_bytes: u64 },
    /// Cumulative batch byte count overflowed `u64` or exceeded `max_batch_bytes`.
    BatchByteBudgetExceeded {
        accumulated: u64,
        object_bytes: u64,
        max_batch_bytes: u64,
    },
    /// Batch object counter overflowed `u32`.
    BatchObjectCountOverflow,
}

/// Returns `true` iff `b` is a lowercase ASCII hexadecimal digit (`0-9` or `a-f`).
#[must_use]
pub const fn is_lower_hex_byte_pure(b: u8) -> bool {
    b.is_ascii_digit() || (b >= b'a' && b <= b'f')
}

/// Validates a raw byte slice is exactly [`LFS_OID_HEX_LEN`] lowercase ASCII hex bytes.
pub const fn validate_lfs_oid_bytes_pure(oid: &[u8]) -> Result<(), LfsPointerBoundError> {
    if oid.len() != LFS_OID_HEX_LEN {
        return Err(LfsPointerBoundError::InvalidOidLength {
            actual_len: oid.len(),
        });
    }
    let mut i = 0;
    while i < LFS_OID_HEX_LEN {
        let b = oid[i];
        if !is_lower_hex_byte_pure(b) {
            return Err(LfsPointerBoundError::InvalidOidCharacter { index: i, byte: b });
        }
        i += 1;
    }
    Ok(())
}

/// Validates a string slice is a strict 64-character lowercase hexadecimal LFS OID.
pub fn validate_lfs_oid_hex_pure(oid: &str) -> Result<&str, LfsPointerBoundError> {
    validate_lfs_oid_bytes_pure(oid.as_bytes())?;
    Ok(oid)
}

/// Clamps a requested per-object size ceiling into
/// `[MIN_LFS_OBJECT_SIZE_BYTES, HARD_MAX_LFS_OBJECT_BYTES]`.
#[must_use]
pub const fn clamp_lfs_object_size_ceiling_pure(requested_ceiling: u64) -> u64 {
    if requested_ceiling < MIN_LFS_OBJECT_SIZE_BYTES {
        MIN_LFS_OBJECT_SIZE_BYTES
    } else if requested_ceiling > HARD_MAX_LFS_OBJECT_BYTES {
        HARD_MAX_LFS_OBJECT_BYTES
    } else {
        requested_ceiling
    }
}

/// Validates that `size_bytes` lies inside `[MIN_LFS_OBJECT_SIZE_BYTES, clamped_ceiling]`.
pub const fn validate_lfs_object_size_pure(
    size_bytes: u64,
    requested_ceiling: u64,
) -> Result<u64, LfsPointerBoundError> {
    let eff_ceiling = clamp_lfs_object_size_ceiling_pure(requested_ceiling);
    if size_bytes < MIN_LFS_OBJECT_SIZE_BYTES || size_bytes > eff_ceiling {
        return Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
            size_bytes,
            max_bytes: eff_ceiling,
        });
    }
    Ok(size_bytes)
}

/// Overflow-safe cumulative batch byte accumulator bounded by `max_batch_bytes`.
#[must_use]
pub const fn checked_accumulate_lfs_batch_bytes_pure(
    accumulated: u64,
    object_bytes: u64,
    max_batch_bytes: u64,
) -> Option<u64> {
    match accumulated.checked_add(object_bytes) {
        Some(total) if total <= max_batch_bytes => Some(total),
        _ => None,
    }
}

/// Overflow-safe batch byte ledger tracking validated LFS objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LfsBatchByteLedger {
    pub object_count: u32,
    pub total_bytes: u64,
    pub max_batch_bytes: u64,
}

impl LfsBatchByteLedger {
    /// Creates an empty batch byte ledger bounded by `max_batch_bytes`.
    #[must_use]
    pub const fn new(max_batch_bytes: u64) -> Self {
        Self {
            object_count: 0,
            total_bytes: 0,
            max_batch_bytes,
        }
    }

    /// Validates OID format, object size ceiling, count overflow, and batch byte budget
    /// atomically (leaving state unchanged on error).
    pub fn record_object(
        &mut self,
        oid_hex: &str,
        size_bytes: u64,
        object_ceiling: u64,
    ) -> Result<u64, LfsPointerBoundError> {
        let _ = validate_lfs_oid_hex_pure(oid_hex)?;
        let valid_size = validate_lfs_object_size_pure(size_bytes, object_ceiling)?;
        let Some(next_count) = self.object_count.checked_add(1) else {
            return Err(LfsPointerBoundError::BatchObjectCountOverflow);
        };
        let Some(next_total) = checked_accumulate_lfs_batch_bytes_pure(
            self.total_bytes,
            valid_size,
            self.max_batch_bytes,
        ) else {
            return Err(LfsPointerBoundError::BatchByteBudgetExceeded {
                accumulated: self.total_bytes,
                object_bytes: valid_size,
                max_batch_bytes: self.max_batch_bytes,
            });
        };
        self.object_count = next_count;
        self.total_bytes = next_total;
        Ok(next_total)
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_lfs_oid_byte_guard_and_size_ceiling_bounds() {
        let b: u8 = kani::any();
        let is_hex = is_lower_hex_byte_pure(b);
        assert!(is_hex == ((b >= b'0' && b <= b'9') || (b >= b'a' && b <= b'f')));
        if b >= b'A' && b <= b'F' {
            assert!(!is_hex);
        }

        let requested_ceiling: u64 = kani::any();
        let size_bytes: u64 = kani::any();
        let eff_ceiling = clamp_lfs_object_size_ceiling_pure(requested_ceiling);
        assert!(eff_ceiling >= MIN_LFS_OBJECT_SIZE_BYTES);
        assert!(eff_ceiling <= HARD_MAX_LFS_OBJECT_BYTES);

        match validate_lfs_object_size_pure(size_bytes, requested_ceiling) {
            Ok(sz) => {
                assert!(sz == size_bytes);
                assert!(sz >= MIN_LFS_OBJECT_SIZE_BYTES);
                assert!(sz <= eff_ceiling);
            }
            Err(LfsPointerBoundError::ObjectSizeOutOfBounds {
                size_bytes: bad_sz,
                max_bytes,
            }) => {
                assert!(bad_sz == size_bytes);
                assert!(max_bytes == eff_ceiling);
                assert!(size_bytes < MIN_LFS_OBJECT_SIZE_BYTES || size_bytes > eff_ceiling);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }

    #[kani::proof]
    fn kani_lfs_batch_byte_accumulation_overflow_safe() {
        let accumulated: u64 = kani::any();
        let object_bytes: u64 = kani::any();
        let max_batch_bytes: u64 = kani::any();

        match checked_accumulate_lfs_batch_bytes_pure(accumulated, object_bytes, max_batch_bytes) {
            Some(total) => {
                assert!(total >= accumulated);
                assert!(total >= object_bytes);
                assert!(total <= max_batch_bytes);
                assert!(total - accumulated == object_bytes);
            }
            None => {
                let overflow_or_over_cap = match accumulated.checked_add(object_bytes) {
                    Some(sum) => sum > max_batch_bytes,
                    None => true,
                };
                assert!(overflow_or_over_cap);
            }
        }
    }
}
