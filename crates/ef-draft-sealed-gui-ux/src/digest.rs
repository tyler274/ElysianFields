//! Deterministic FNV-1a 64-bit hashing helpers for UI snapshots and reports.

use serde::Serialize;

use crate::error::LimitedUiError;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic 64-bit FNV-1a digest over raw bytes.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Computes a deterministic 64-bit FNV-1a digest over canonical serde JSON bytes.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, LimitedUiError> {
    let bytes = serde_json::to_vec(value)?;
    Ok(fnv1a_64(&bytes))
}
