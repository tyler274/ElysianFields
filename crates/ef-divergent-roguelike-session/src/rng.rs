//! Deterministic SplitMix64 PRNG and FNV-1a hashing helpers.

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};

/// Deterministic SplitMix64 pseudorandom number generator for reproducible runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRng {
    state: u64,
}

impl RunRng {
    /// Creates a new generator from a 64-bit seed.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Current raw internal state.
    #[must_use]
    pub const fn state(&self) -> u64 {
        self.state
    }

    /// Advances the generator and returns a full 64-bit pseudorandom word.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Returns a pseudorandom index in `0..bound`, or `0` if `bound == 0`.
    pub fn next_usize(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let value = (self.next_u64() % (bound as u64)) as usize;
        value
    }

    /// Returns a pseudorandom integer in `min..=max`.
    pub fn next_range_u64(&mut self, min: u64, max: u64) -> u64 {
        if min >= max {
            return min;
        }
        let diff = max - min;
        if diff == u64::MAX {
            return self.next_u64();
        }
        min + (self.next_u64() % (diff + 1))
    }

    /// Deterministically shuffles a slice in place using Fisher-Yates.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        let len = items.len();
        if len < 2 {
            return;
        }
        for i in (1..len).rev() {
            let j = self.next_usize(i + 1);
            items.swap(i, j);
        }
    }
}

/// Computes a deterministic 64-bit FNV-1a digest over a byte slice.
#[must_use]
pub fn digest_bytes(bytes: &[u8]) -> u64 {
    fnv1a_64(bytes)
}

/// Derives a domain-separated sub-seed using FNV-1a mixing.
#[must_use]
pub fn derive_seed(root_seed: u64, domain_tag: u64, index: u64) -> u64 {
    let mut buf = [0_u8; 24];
    buf[..8].copy_from_slice(&root_seed.to_le_bytes());
    buf[8..16].copy_from_slice(&domain_tag.to_le_bytes());
    buf[16..24].copy_from_slice(&index.to_le_bytes());
    fnv1a_64(&buf)
}
