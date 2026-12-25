//! Deterministic pure-Rust pseudorandom generator for roguelike runs.

use serde::{Deserialize, Serialize};

const SPLITMIX_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
const SPLITMIX_MIX_1: u64 = 0xbf58_476d_1ce4_e5b9;
const SPLITMIX_MIX_2: u64 = 0x94d0_49bb_1331_11eb;

/// Deterministic SplitMix64 generator embedded directly inside run state so
/// snapshots reproduce identical future rolls across reloads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunRng {
    state: u64,
}

impl RunRng {
    /// Creates a new generator seeded from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Returns the next uniformly distributed 64-bit output.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_INCREMENT);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MIX_1);
        z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MIX_2);
        z ^ (z >> 31)
    }

    /// Returns a uniformly distributed index in `0..upper_exclusive`.
    ///
    /// # Panics
    ///
    /// Panics if `upper_exclusive` is zero.
    pub fn gen_range(&mut self, upper_exclusive: usize) -> usize {
        assert!(
            upper_exclusive > 0,
            "RunRng::gen_range upper bound must be non-zero"
        );
        let bound = upper_exclusive as u64;
        // Reject values below this threshold so the modulo is bias-free.
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let value = self.next_u64();
            if value >= threshold {
                return usize::try_from(value % bound).expect("modulo result fits in usize");
            }
        }
    }

    /// Randomly shuffles `items` in place using the Fisher-Yates algorithm.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.gen_range(i + 1);
            items.swap(i, j);
        }
    }
}
