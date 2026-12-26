//! Deterministic FNV-1a 64-bit digest helpers.

use serde::Serialize;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic FNV-1a 64-bit hash over raw bytes.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Computes a deterministic lowercase 16-hex-char FNV-1a 64-bit digest of a serializable value.
#[must_use]
pub fn json_digest<T: Serialize>(value: &T) -> String {
    format!("{:016x}", json_digest_u64(value))
}

/// Computes a deterministic 64-bit FNV-1a digest of a serializable value's JSON representation.
#[must_use]
pub fn json_digest_u64<T: Serialize>(value: &T) -> u64 {
    let encoded = serde_json::to_vec(value).unwrap_or_default();
    fnv1a_64(&encoded)
}
