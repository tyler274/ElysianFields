//! Deterministic SplitMix64 pseudorandom number generator.
//!
//! Pure-Rust, zero-unsafe, identical outputs across native and `wasm32` targets.

use serde::{Deserialize, Serialize};

/// Standard SplitMix64 Weyl sequence increment.
pub const SPLITMIX_INCREMENT: u64 = 0x9e37_79b9_7f4a_7c15;
/// First SplitMix64 Stafford variant-13 mixer multiplier.
pub const SPLITMIX_MIX_1: u64 = 0xbf58_476d_1ce4_e5b9;
/// Second SplitMix64 Stafford variant-13 mixer multiplier.
pub const SPLITMIX_MIX_2: u64 = 0x94d0_49bb_1331_11eb;

/// Single SplitMix64 finalizer step.
#[must_use]
pub const fn mix64(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(SPLITMIX_MIX_1);
    value = (value ^ (value >> 27)).wrapping_mul(SPLITMIX_MIX_2);
    value ^ (value >> 31)
}

/// Deterministic 64-bit SplitMix64 PRNG suitable for replayable simulations and fuzzing.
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

    /// Returns the internal state for snapshots or diagnostics.
    #[must_use]
    pub const fn state(self) -> u64 {
        self.state
    }

    /// Advances the generator and returns the next 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_INCREMENT);
        mix64(self.state)
    }

    /// Advances the generator and returns the upper 32 bits of the next value.
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Returns a finite `f32` uniformly spaced in `[0.0, 1.0)`.
    pub fn next_f32_unit(&mut self) -> f32 {
        // 24 bits of precision exactly representable in IEEE-754 binary32.
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) * (1.0_f32 / 16_777_216.0_f32)
    }

    /// Returns a finite `f64` uniformly spaced in `[0.0, 1.0)`.
    pub fn next_f64_unit(&mut self) -> f64 {
        // 53 bits of precision exactly representable in IEEE-754 binary64.
        let bits = self.next_u64() >> 11;
        (bits as f64) * (1.0_f64 / 9_007_199_254_740_992.0_f64)
    }

    /// Returns a finite `f32` in `[-1.0, 1.0)`.
    pub fn next_f32_signed(&mut self) -> f32 {
        2.0_f32 * self.next_f32_unit() - 1.0_f32
    }

    /// Maps the next 64-bit sample into `0..upper_exclusive` in constant time.
    ///
    /// # Panics
    ///
    /// Panics when `upper_exclusive` is zero.
    pub fn next_range_usize(&mut self, upper_exclusive: usize) -> usize {
        assert!(
            upper_exclusive > 0,
            "SplitMix64::next_range_usize upper bound must be non-zero"
        );
        let sample = u128::from(self.next_u64());
        let bound = upper_exclusive as u128;
        ((sample * bound) >> 64) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_is_deterministic_and_seed_sensitive() {
        let mut a = SplitMix64::new(0x1234_5678_9abc_def0);
        let mut b = SplitMix64::new(0x1234_5678_9abc_def0);
        let mut c = SplitMix64::new(0x1234_5678_9abc_def1);
        assert_eq!(a.next_u64(), b.next_u64());
        assert_eq!(a.next_u32(), b.next_u32());
        assert_ne!(
            SplitMix64::new(0x1234_5678_9abc_def0).next_u64(),
            c.next_u64()
        );
        assert_eq!(a.state(), b.state());
    }

    #[test]
    fn unit_and_signed_outputs_stay_in_bounds_and_finite() {
        let mut rng = SplitMix64::new(42);
        for _ in 0..4096 {
            let u32_f = rng.next_f32_unit();
            assert!(u32_f.is_finite() && (0.0..1.0).contains(&u32_f));
            let u64_f = rng.next_f64_unit();
            assert!(u64_f.is_finite() && (0.0..1.0).contains(&u64_f));
            let s32 = rng.next_f32_signed();
            assert!(s32.is_finite() && (-1.0..1.0).contains(&s32));
        }
    }

    #[test]
    fn next_range_usize_stays_within_upper_bound() {
        let mut rng = SplitMix64::new(99);
        for upper in [1_usize, 2, 3, 7, 16, 100, 1024] {
            for _ in 0..512 {
                assert!(rng.next_range_usize(upper) < upper);
            }
        }
    }

    #[test]
    #[should_panic(expected = "upper bound must be non-zero")]
    fn next_range_usize_rejects_zero() {
        let mut rng = SplitMix64::new(1);
        let _ = rng.next_range_usize(0);
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn verify_unit_and_signed_ranges_finite() {
        let seed: u64 = kani::any();
        let mut rng = SplitMix64::new(seed);
        let f = rng.next_f32_unit();
        assert!(f.is_finite());
        assert!(f >= 0.0 && f < 1.0);
        let d = rng.next_f64_unit();
        assert!(d.is_finite());
        assert!(d >= 0.0 && d < 1.0);
        let s = rng.next_f32_signed();
        assert!(s.is_finite());
        assert!(s >= -1.0 && s < 1.0);
    }

    #[kani::proof]
    fn verify_next_range_usize_in_bounds() {
        let seed: u64 = kani::any();
        let raw_bound: usize = kani::any();
        let bound = (raw_bound % 4096) + 1;
        let mut rng = SplitMix64::new(seed);
        assert!(rng.next_range_usize(bound) < bound);
    }
}
