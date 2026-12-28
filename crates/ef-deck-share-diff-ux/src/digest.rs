//! Pure-integer FNV-1a 64-bit digest helpers.

use serde::Serialize;

use crate::error::ShareDiffError;

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Serializes `value` to canonical JSON bytes and computes its FNV-1a 64-bit digest.
pub fn json_digest<T: Serialize>(value: &T) -> Result<u64, ShareDiffError> {
    let bytes = serde_json::to_vec(value).map_err(|err| ShareDiffError::JsonCodec {
        message: err.to_string(),
    })?;
    Ok(fnv1a_64(&bytes))
}
