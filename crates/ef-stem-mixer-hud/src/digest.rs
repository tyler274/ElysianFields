//! Pure-integer FNV-1a 64-bit deterministic hashing helpers backed by `ef-core`.

pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_PRIME, fnv1a_64,
    fnv1a_hex_u64 as fnv1a_hex,
};

#[inline]
pub(crate) fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    *hash = ef_core::digest::fnv1a_64_update(*hash, bytes);
}

#[inline]
pub(crate) fn hash_bool(hash: &mut u64, value: bool) {
    hash_bytes(hash, &[u8::from(value)]);
}

#[inline]
pub(crate) fn hash_i32(hash: &mut u64, value: i32) {
    hash_bytes(hash, &value.to_le_bytes());
}

#[inline]
pub(crate) fn hash_u32(hash: &mut u64, value: u32) {
    hash_bytes(hash, &value.to_le_bytes());
}

#[inline]
pub(crate) fn hash_u64(hash: &mut u64, value: u64) {
    hash_bytes(hash, &value.to_le_bytes());
}

#[inline]
pub(crate) fn hash_str(hash: &mut u64, text: &str) {
    hash_u64(hash, text.len() as u64);
    hash_bytes(hash, text.as_bytes());
}
