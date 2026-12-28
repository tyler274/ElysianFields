//! Deterministic 64-bit FNV-1a digest helpers backed by `ef-core`.

pub use ef_core::digest::fnv1a_64;
use serde::Serialize;

/// Computes a deterministic 64-bit FNV-1a digest over canonical JSON serialization.
///
/// Falls back to hashing the error message if serialization unexpectedly fails.
#[must_use]
pub fn json_digest<T: Serialize>(value: &T) -> u64 {
    match serde_json::to_vec(value) {
        Ok(bytes) => fnv1a_64(&bytes),
        Err(err) => fnv1a_64(err.to_string().as_bytes()),
    }
}
