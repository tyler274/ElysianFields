//! Deterministic FNV-1a 64-bit digest helpers.

use serde::Serialize;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Computes a deterministic lowercase 16-hex-char FNV-1a 64-bit digest of a serializable value.
#[must_use]
pub fn json_digest<T: Serialize>(value: &T) -> String {
    let encoded = serde_json::to_string(value).unwrap_or_default();
    format!("{:016x}", fnv1a_64(encoded.as_bytes()))
}
