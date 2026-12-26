//! Deterministic 64-bit FNV-1a digest helpers for replay and store integrity checks.

use serde::Serialize;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Computes a deterministic 64-bit FNV-1a hash over raw bytes.
#[must_use]
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// Computes a deterministic 64-bit FNV-1a digest over a serializable value's canonical JSON.
///
/// Struct fields serialize in declaration order and `BTreeMap`/`BTreeSet` collections
/// serialize in sorted key order, keeping digests stable across native and `wasm32`.
#[must_use]
pub fn json_digest<T: Serialize>(value: &T) -> u64 {
    match serde_json::to_vec(value) {
        Ok(bytes) => fnv1a_64(&bytes),
        Err(_) => FNV_OFFSET_BASIS,
    }
}
