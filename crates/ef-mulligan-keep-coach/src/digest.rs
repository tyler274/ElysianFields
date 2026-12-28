//! Deterministic FNV-1a 64-bit digest helpers.

use serde::Serialize;

use crate::error::CoachError;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Computes the FNV-1a 64-bit digest of a serializable value's canonical JSON bytes.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, CoachError> {
    let bytes = serde_json::to_vec(value)?;
    Ok(fnv1a_64(&bytes))
}
