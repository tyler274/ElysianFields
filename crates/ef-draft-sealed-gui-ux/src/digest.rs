//! Deterministic FNV-1a 64-bit hashing helpers for UI snapshots and reports.

use serde::Serialize;

use crate::error::LimitedUiError;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Computes a deterministic 64-bit FNV-1a digest over canonical serde JSON bytes.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, LimitedUiError> {
    let bytes = serde_json::to_vec(value)?;
    Ok(fnv1a_64(&bytes))
}
