//! Deterministic 64-bit FNV-1a digest helpers backed by `ef-core`.

pub use ef_core::digest::fnv1a_64;
use serde::Serialize;

/// Computes a deterministic 64-bit FNV-1a digest over a serializable value's canonical JSON.
#[must_use]
pub fn json_digest<T: Serialize>(value: &T) -> u64 {
    match serde_json::to_vec(value) {
        Ok(bytes) => fnv1a_64(&bytes),
        Err(_) => ef_core::digest::FNV1A_OFFSET_BASIS_64,
    }
}
