//! Deterministic 64-bit FNV-1a hashing and SplitMix64 utilities (`wasm32`-clean).

use ef_core::digest::fnv1a_64_update;
pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_64_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_64_PRIME,
};

/// Deterministic platform-independent FNV-1a 64-bit digest builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fnv1a64 {
    state: u64,
}

impl Fnv1a64 {
    /// Creates a new hasher initialized with [`FNV1A_64_OFFSET_BASIS`].
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV1A_64_OFFSET_BASIS,
        }
    }

    /// Feeds raw bytes into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        self.state = fnv1a_64_update(self.state, bytes);
    }

    /// Feeds a length-prefixed UTF-8 string into the digest.
    pub fn write_str(&mut self, s: &str) {
        self.write_u64(s.len() as u64);
        self.write_bytes(s.as_bytes());
    }

    /// Feeds a `u8` byte into the digest.
    pub fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    /// Feeds a `bool` as `0` or `1`.
    pub fn write_bool(&mut self, v: bool) {
        self.write_u8(u8::from(v));
    }

    /// Feeds a `u32` in little-endian byte order.
    pub fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Feeds an `i32` in little-endian byte order.
    pub fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Feeds a `u64` in little-endian byte order.
    pub fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    /// Feeds a `usize` width-independently as `u64`.
    pub fn write_len(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    /// Returns the finalized 64-bit digest.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

/// Canonical `SplitMix64` PRNG re-exported from `ef-core`.
pub use ef_core::prng::SplitMix64;

/// Fisher-Yates shuffle helper preserving exact unwind library ordering.
pub trait SplitMixShuffleExt {
    /// Deterministically Fisher-Yates shuffles a slice in place.
    fn shuffle<T>(&mut self, slice: &mut [T]);
}

impl SplitMixShuffleExt for SplitMix64 {
    fn shuffle<T>(&mut self, slice: &mut [T]) {
        let len = slice.len();
        if len <= 1 {
            return;
        }
        for i in (1..len).rev() {
            let j = (self.next_u64() % ((i as u64) + 1)) as usize;
            slice.swap(i, j);
        }
    }
}
