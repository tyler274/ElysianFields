//! Deterministic FNV-1a 64-bit digest helpers backed by `ef-core`.

pub use ef_core::digest::fnv1a_64;
use serde::Serialize;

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
