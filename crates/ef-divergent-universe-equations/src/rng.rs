//! Deterministic SplitMix64 pseudorandom generator and replay digest folding.

use std::fmt;

use serde::{Deserialize, Serialize};

const SPLITMIX_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX_MIX_1: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX_MIX_2: u64 = 0x94d0_49bb_1331_11eb;
const DIGEST_INIT: u64 = 0xcbf2_9ce4_8422_2325;
const BASIS_POINTS_SCALE: u64 = 10_000;

/// Single SplitMix64 finalizer step shared by RNG output and digest folding.
#[must_use]
pub const fn mix64(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(SPLITMIX_MIX_1);
    value = (value ^ (value >> 27)).wrapping_mul(SPLITMIX_MIX_2);
    value ^ (value >> 31)
}

/// Deterministic SplitMix64 generator embedded inside run state so snapshots
/// and replays reproduce identical rolls across native and `wasm32` targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a new generator initialized from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the internal generator state for diagnostics or snapshots.
    #[must_use]
    pub const fn state(self) -> u64 {
        self.state
    }

    /// Advances the generator and returns the next 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_INCREMENT);
        mix64(self.state)
    }

    /// Returns a bias-free index in `0..upper_exclusive`.
    ///
    /// # Panics
    ///
    /// Panics when `upper_exclusive` is zero.
    pub fn gen_range(&mut self, upper_exclusive: usize) -> usize {
        assert!(
            upper_exclusive > 0,
            "SplitMix64::gen_range upper bound must be non-zero"
        );
        let bound = upper_exclusive as u64;
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return usize::try_from(value % bound).expect("modulo result fits in usize");
            }
        }
    }

    /// Rolls a deterministic basis-point value in `0..10_000`.
    pub fn roll_bps(&mut self) -> u32 {
        let threshold = BASIS_POINTS_SCALE.wrapping_neg() % BASIS_POINTS_SCALE;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return u32::try_from(value % BASIS_POINTS_SCALE)
                    .expect("basis point roll fits in u32");
            }
        }
    }

    /// Shuffles `items` in place with the Fisher-Yates algorithm.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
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
        Self(mix64(DIGEST_INIT ^ run_seed))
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
