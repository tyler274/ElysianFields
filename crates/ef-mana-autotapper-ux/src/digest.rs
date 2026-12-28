//! Deterministic 64-bit FNV-1a digest helpers.

use serde::Serialize;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Computes the 64-bit FNV-1a hash of a value's canonical compact JSON encoding.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, serde_json::Error> {
    let bytes = serde_json::to_vec(value)?;
    Ok(fnv1a_64(&bytes))
}
