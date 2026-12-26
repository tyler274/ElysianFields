//! Pure-integer FNV-1a 64-bit digest helpers.

use serde::Serialize;

use crate::error::ShareDiffError;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Computes the deterministic FNV-1a 64-bit hash of `bytes`.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Serializes `value` to canonical JSON bytes and computes its FNV-1a 64-bit digest.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, ShareDiffError> {
    let bytes = serde_json::to_vec(value).map_err(|err| ShareDiffError::JsonCodec {
        message: err.to_string(),
    })?;
    Ok(fnv1a_64(&bytes))
}
