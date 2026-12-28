#![forbid(unsafe_code)]
//! Unique sequential collector number bounds (`1..=set_size`) and rarity distribution
//! conservation (`sum(rarities) == total_cards`) for the Amphoreus (`AMP`) and
//! Cosmic Paths (`COS`) expansion packs.
//!
//! Pure integer arithmetic only: zero floats, zero `HashMap`/`HashSet`, zero `std::time`,
//! zero randomness, and zero unsafe code.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::amphoreus::AMPHOREUS_SET_CODE;
use crate::cosmos::COSMIC_PATHS_SET_CODE;

/// Minimum legal expansion set size.
pub const MIN_SET_SIZE: u32 = 1;

/// Hard upper bound for a single expansion set size.
pub const MAX_SET_SIZE: u32 = 1_000;

/// Set codes governed by this expansion crate.
pub const GOVERNED_SET_CODES: [&str; 2] = [AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE];

/// Canonical rarity bucket used for distribution conservation checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SetRarityTier {
    Common = 0,
    Uncommon = 1,
    Rare = 2,
    Mythic = 3,
}

impl SetRarityTier {
    /// Zero-based ordinal rank.
    #[must_use]
    pub const fn rank(self) -> u8 {
        self as u8
    }

    /// Parses an ordinal rank into [`SetRarityTier`].
    #[must_use]
    pub const fn from_rank(rank: u8) -> Option<Self> {
        match rank {
            0 => Some(Self::Common),
            1 => Some(Self::Uncommon),
            2 => Some(Self::Rare),
            3 => Some(Self::Mythic),
            _ => None,
        }
    }

    /// Canonical lowercase label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Uncommon => "uncommon",
            Self::Rare => "rare",
            Self::Mythic => "mythic",
        }
    }
}

/// Counts of cards across all four rarity tiers in a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RarityDistribution {
    pub common: u32,
    pub uncommon: u32,
    pub rare: u32,
    pub mythic: u32,
}

impl RarityDistribution {
    /// Overflow-safe total across all four rarity buckets.
    #[must_use]
    pub const fn checked_total(self) -> Option<u32> {
        let Some(cu) = self.common.checked_add(self.uncommon) else {
            return None;
        };
        let Some(cur) = cu.checked_add(self.rare) else {
            return None;
        };
        cur.checked_add(self.mythic)
    }
}

/// Deterministic error returned when collector numbers or rarity counts violate set bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SetCollectorBoundError {
    /// Set size fell outside `[MIN_SET_SIZE, MAX_SET_SIZE]`.
    InvalidSetSize { set_size: u32 },
    /// Collector number fell outside `1..=set_size`.
    CollectorNumberOutOfRange {
        collector_number: u32,
        set_size: u32,
    },
    /// Duplicate collector number detected inside the set.
    DuplicateCollectorNumber { collector_number: u32 },
    /// Expected sequential collector number was missing from `1..=set_size`.
    MissingCollectorNumber { expected_number: u32 },
    /// Summing rarity buckets overflowed `u32`.
    RarityCountOverflow,
    /// Sum of rarity buckets did not equal the expected total card count.
    RarityCountMismatch {
        expected_total: u32,
        actual_total: u32,
    },
}

/// Validates that a single collector number lies inside `1..=set_size` with a valid set size.
pub const fn validate_collector_number_in_bounds_pure(
    collector_number: u32,
    set_size: u32,
) -> Result<u32, SetCollectorBoundError> {
    if set_size < MIN_SET_SIZE || set_size > MAX_SET_SIZE {
        return Err(SetCollectorBoundError::InvalidSetSize { set_size });
    }
    if collector_number < MIN_SET_SIZE || collector_number > set_size {
        return Err(SetCollectorBoundError::CollectorNumberOutOfRange {
            collector_number,
            set_size,
        });
    }
    Ok(collector_number)
}

/// Validates that `numbers` contains every collector number in `1..=set_size` exactly once.
pub fn validate_sequential_collector_numbers_pure(
    numbers: &[u32],
    set_size: u32,
) -> Result<u32, SetCollectorBoundError> {
    if !(MIN_SET_SIZE..=MAX_SET_SIZE).contains(&set_size) {
        return Err(SetCollectorBoundError::InvalidSetSize { set_size });
    }
    let mut seen = BTreeSet::new();
    for &num in numbers {
        let valid = validate_collector_number_in_bounds_pure(num, set_size)?;
        if !seen.insert(valid) {
            return Err(SetCollectorBoundError::DuplicateCollectorNumber {
                collector_number: valid,
            });
        }
    }
    for expected in MIN_SET_SIZE..=set_size {
        if !seen.contains(&expected) {
            return Err(SetCollectorBoundError::MissingCollectorNumber {
                expected_number: expected,
            });
        }
    }
    Ok(set_size)
}

/// Validates rarity distribution conservation: `common + uncommon + rare + mythic == expected_total`.
pub const fn validate_rarity_distribution_pure(
    dist: RarityDistribution,
    expected_total: u32,
) -> Result<u32, SetCollectorBoundError> {
    let Some(actual_total) = dist.checked_total() else {
        return Err(SetCollectorBoundError::RarityCountOverflow);
    };
    if actual_total != expected_total {
        return Err(SetCollectorBoundError::RarityCountMismatch {
            expected_total,
            actual_total,
        });
    }
    Ok(actual_total)
}

/// Validates both set-size bounds and rarity distribution conservation together.
pub const fn validate_set_rarity_summary_pure(
    dist: RarityDistribution,
    set_size: u32,
) -> Result<u32, SetCollectorBoundError> {
    if set_size < MIN_SET_SIZE || set_size > MAX_SET_SIZE {
        return Err(SetCollectorBoundError::InvalidSetSize { set_size });
    }
    validate_rarity_distribution_pure(dist, set_size)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_collector_number_range_bounds_exact() {
        let collector_number: u32 = kani::any();
        let set_size: u32 = kani::any();

        match validate_collector_number_in_bounds_pure(collector_number, set_size) {
            Ok(num) => {
                assert!(set_size >= MIN_SET_SIZE);
                assert!(set_size <= MAX_SET_SIZE);
                assert!(num == collector_number);
                assert!(num >= MIN_SET_SIZE);
                assert!(num <= set_size);
            }
            Err(SetCollectorBoundError::InvalidSetSize { set_size: bad }) => {
                assert!(bad == set_size);
                assert!(set_size < MIN_SET_SIZE || set_size > MAX_SET_SIZE);
            }
            Err(SetCollectorBoundError::CollectorNumberOutOfRange {
                collector_number: bad_num,
                set_size: ok_size,
            }) => {
                assert!(bad_num == collector_number);
                assert!(ok_size == set_size);
                assert!(set_size >= MIN_SET_SIZE && set_size <= MAX_SET_SIZE);
                assert!(collector_number < MIN_SET_SIZE || collector_number > set_size);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }

    #[kani::proof]
    fn kani_rarity_distribution_conservation_exact() {
        let dist = RarityDistribution {
            common: kani::any(),
            uncommon: kani::any(),
            rare: kani::any(),
            mythic: kani::any(),
        };
        let expected_total: u32 = kani::any();

        match validate_rarity_distribution_pure(dist, expected_total) {
            Ok(total) => {
                let exact_sum = u64::from(dist.common)
                    + u64::from(dist.uncommon)
                    + u64::from(dist.rare)
                    + u64::from(dist.mythic);
                assert!(exact_sum == u64::from(expected_total));
                assert!(total == expected_total);
            }
            Err(SetCollectorBoundError::RarityCountOverflow) => {
                let exact_sum = u64::from(dist.common)
                    + u64::from(dist.uncommon)
                    + u64::from(dist.rare)
                    + u64::from(dist.mythic);
                assert!(exact_sum > u64::from(u32::MAX));
            }
            Err(SetCollectorBoundError::RarityCountMismatch {
                expected_total: exp,
                actual_total: act,
            }) => {
                assert!(exp == expected_total);
                let exact_sum = u64::from(dist.common)
                    + u64::from(dist.uncommon)
                    + u64::from(dist.rare)
                    + u64::from(dist.mythic);
                assert!(exact_sum == u64::from(act));
                assert!(act != expected_total);
            }
            Err(_) => {
                assert!(false);
            }
        }
    }
}
