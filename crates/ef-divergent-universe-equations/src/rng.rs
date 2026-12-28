//! Deterministic SplitMix64 pseudorandom generator and replay digest folding.

use std::fmt;

use serde::{Deserialize, Serialize};

use ef_core::digest::FNV1A_OFFSET_BASIS_64;
use ef_core::prng::SPLITMIX_INCREMENT;
pub use ef_core::prng::mix64;
const BASIS_POINTS_SCALE: u64 = 10_000;

/// Canonical `SplitMix64` generator re-exported from `ef-core`.
pub use ef_core::prng::SplitMix64;

/// Bias-free range, basis-point, and shuffle helpers over [`SplitMix64`].
pub trait SplitMixExt {
    /// Returns a bias-free index in `0..upper_exclusive`.
    ///
    /// # Panics
    ///
    /// Panics when `upper_exclusive` is zero.
    fn gen_range(&mut self, upper_exclusive: usize) -> usize;

    /// Rolls a deterministic basis-point value in `0..10_000`.
    fn roll_bps(&mut self) -> u32;

    /// Shuffles `items` in place with the Fisher-Yates algorithm.
    fn shuffle<T>(&mut self, items: &mut [T]);
}

impl SplitMixExt for SplitMix64 {
    fn gen_range(&mut self, upper_exclusive: usize) -> usize {
        assert!(
            upper_exclusive > 0,
            "SplitMix64::gen_range upper bound must be non-zero"
        );
        let bound = upper_exclusive as u64;
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return usize::try_from(value % bound).unwrap_or(0);
            }
        }
    }

    fn roll_bps(&mut self) -> u32 {
        let threshold = BASIS_POINTS_SCALE.wrapping_neg() % BASIS_POINTS_SCALE;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return u32::try_from(value % BASIS_POINTS_SCALE).unwrap_or(0);
            }
        }
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.gen_range(i + 1);
            items.swap(i, j);
        }
    }
}

/// Deterministic 64-bit digest produced by folding run events and state snapshots
/// through SplitMix64 mixing steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReplayDigest(u64);

impl ReplayDigest {
    /// Returns the initial digest seeded with `run_seed`.
    #[must_use]
    pub const fn new(run_seed: u64) -> Self {
        Self(mix64(FNV1A_OFFSET_BASIS_64 ^ run_seed))
    }

    /// Returns the raw 64-bit digest value.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Folds a single `u64` word into the digest.
    pub fn feed_u64(&mut self, word: u64) {
        self.0 = mix64(self.0.wrapping_add(SPLITMIX_INCREMENT) ^ word);
    }

    /// Folds a signed 32-bit integer into the digest.
    pub fn feed_i32(&mut self, value: i32) {
        self.feed_u64(u64::from(value.cast_unsigned()));
    }

    /// Folds an unsigned 32-bit integer into the digest.
    pub fn feed_u32(&mut self, value: u32) {
        self.feed_u64(u64::from(value));
    }

    /// Folds a byte slice with length prefixing to prevent concatenation ambiguity.
    pub fn feed_bytes(&mut self, bytes: &[u8]) {
        self.feed_u64(bytes.len() as u64);
        for chunk in bytes.chunks(8) {
            let mut buf = [0u8; 8];
            buf[..chunk.len()].copy_from_slice(chunk);
            self.feed_u64(u64::from_le_bytes(buf));
        }
    }

    /// Folds a UTF-8 string slice into the digest.
    pub fn feed_str(&mut self, text: &str) {
        self.feed_bytes(text.as_bytes());
    }

    /// Formats the digest as a zero-padded 16-character lowercase hex string.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

impl fmt::Display for ReplayDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}
