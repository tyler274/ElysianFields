//! Deterministic 64-bit FNV-1a hasher delegating directly to `ef_core::digest`.

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};

#[derive(Debug, Clone, Copy)]
pub(crate) struct Fnv1a64(u64);

impl Fnv1a64 {
    pub(crate) const fn new() -> Self {
        Self(FNV1A_OFFSET_BASIS_64)
    }

    pub(crate) const fn write_bytes(&mut self, bytes: &[u8]) {
        self.0 = fnv1a_64_update(self.0, bytes);
    }

    pub(crate) fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    pub(crate) const fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    pub(crate) const fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }
}
