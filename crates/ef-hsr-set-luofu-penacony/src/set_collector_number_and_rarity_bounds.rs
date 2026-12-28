//! Unique sequential collector-number bounds (`1..=set_size`) and exact
//! rarity distribution conservation (`sum(rarities) == total_cards`) for the
//! Xianzhou Luofu (`XLF`) and Penacony (`PNC`) expansion packs.

use std::collections::BTreeSet;

use ef_design_workbench::DesignPack;
use ef_hsr_sets::CardRarity;

/// Canonical blueprint count shipped in each `XLF` and `PNC` expansion pack.
pub const LUOFU_PENACONY_PACK_CARD_COUNT: u16 = 28;

/// Maximum supported collector-number sequence ceiling.
pub const MAX_SET_COLLECTOR_SIZE: u16 = 1024;

/// Number of unconditional Kani proof harnesses in this module.
pub const SET_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Validation errors returned for collector-number or rarity-count checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetBoundsError {
    /// Set size was zero.
    EmptySet,
    /// Collector number fell outside `1..=set_size`.
    CollectorOutOfRange {
        /// Parsed collector number.
        number: u16,
        /// Effective set size.
        set_size: u16,
    },
    /// Collector number string was empty, non-ASCII, non-digit, zero, or overflowed `u16`.
    InvalidCollectorString,
    /// Duplicate collector number detected inside a set.
    DuplicateCollectorNumber {
        /// Duplicated collector number.
        number: u16,
    },
    /// Sorted collector sequence skipped or shifted a number.
    NonSequentialCollector {
        /// Expected sequential value (`1..=set_size`).
        expected: u16,
        /// Actual value encountered.
        found: u16,
    },
    /// Rarity bucket sum did not equal the declared total card count.
    RaritySumMismatch {
        /// Sum across Common, Uncommon, Rare, and Mythic buckets.
        rarity_sum: u32,
        /// Expected total card count.
        total_cards: u32,
    },
    /// Incrementing a rarity bucket would overflow `u16::MAX`.
    CounterOverflow,
}

/// Exact integer rarity counts for a set or design pack.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RarityDistribution {
    /// Number of Common cards.
    pub common: u16,
    /// Number of Uncommon cards.
    pub uncommon: u16,
    /// Number of Rare cards.
    pub rare: u16,
    /// Number of Mythic cards.
    pub mythic: u16,
}

impl RarityDistribution {
    /// Exact `u32` sum across all four rarity tiers (cannot overflow `u32`).
    #[must_use]
    pub const fn total_u32(self) -> u32 {
        (self.common as u32) + (self.uncommon as u32) + (self.rare as u32) + (self.mythic as u32)
    }

    /// Increments the matching rarity bucket, failing closed on `u16::MAX`.
    ///
    /// # Errors
    ///
    /// Returns [`SetBoundsError::CounterOverflow`] if the target bucket is
    /// already at `u16::MAX`.
    pub const fn checked_add_rarity(mut self, rarity: CardRarity) -> Result<Self, SetBoundsError> {
        let slot = match rarity {
            CardRarity::Common => &mut self.common,
            CardRarity::Uncommon => &mut self.uncommon,
            CardRarity::Rare => &mut self.rare,
            CardRarity::Mythic => &mut self.mythic,
        };
        let Some(next) = slot.checked_add(1) else {
            return Err(SetBoundsError::CounterOverflow);
        };
        *slot = next;
        Ok(self)
    }

    /// Confirms exact rarity conservation: `sum(rarities) == total_cards`.
    ///
    /// # Errors
    ///
    /// Returns [`SetBoundsError::RaritySumMismatch`] when the sum differs from
    /// `total_cards`.
    pub const fn validate_conservation_pure(self, total_cards: u32) -> Result<u32, SetBoundsError> {
        let rarity_sum = self.total_u32();
        if rarity_sum == total_cards {
            Ok(rarity_sum)
        } else {
            Err(SetBoundsError::RaritySumMismatch {
                rarity_sum,
                total_cards,
            })
        }
    }
}

/// Clamps a requested set size into `[1, MAX_SET_COLLECTOR_SIZE]`.
#[must_use]
pub const fn clamp_set_size_pure(raw_size: u16) -> u16 {
    if raw_size < 1 {
        1
    } else if raw_size > MAX_SET_COLLECTOR_SIZE {
        MAX_SET_COLLECTOR_SIZE
    } else {
        raw_size
    }
}

/// Validates that a collector number lies strictly inside `1..=set_size`.
///
/// # Errors
///
/// Returns [`SetBoundsError::EmptySet`] if `set_size == 0` or
/// [`SetBoundsError::CollectorOutOfRange`] if `number` is outside
/// `1..=set_size`.
pub const fn validate_collector_number_pure(
    number: u16,
    set_size: u16,
) -> Result<u16, SetBoundsError> {
    if set_size == 0 {
        return Err(SetBoundsError::EmptySet);
    }
    if number < 1 || number > set_size {
        return Err(SetBoundsError::CollectorOutOfRange { number, set_size });
    }
    Ok(number)
}

/// Parses a strictly positive ASCII-digit collector number string (e.g. `"001"`).
///
/// # Errors
///
/// Returns [`SetBoundsError::InvalidCollectorString`] for empty strings,
/// non-ASCII-digit bytes, zero values, or `u16` overflow.
pub fn parse_collector_number_ascii(raw: &str) -> Result<u16, SetBoundsError> {
    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(SetBoundsError::InvalidCollectorString);
    }
    let mut acc: u16 = 0;
    for byte in raw.bytes() {
        let digit = u16::from(byte - b'0');
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or(SetBoundsError::InvalidCollectorString)?;
    }
    if acc == 0 {
        return Err(SetBoundsError::InvalidCollectorString);
    }
    Ok(acc)
}

/// Validates unique sequential collector numbers (`1..=len`) and exact rarity
/// conservation across a [`DesignPack`].
///
/// # Errors
///
/// Returns [`SetBoundsError`] on empty packs, malformed/out-of-range/duplicate
/// or non-sequential collector numbers, bucket overflow, or rarity-sum
/// mismatch.
pub fn validate_pack_collector_and_rarity(
    pack: &DesignPack,
) -> Result<RarityDistribution, SetBoundsError> {
    if pack.cards.is_empty() {
        return Err(SetBoundsError::EmptySet);
    }
    let Ok(set_size) = u16::try_from(pack.cards.len()) else {
        return Err(SetBoundsError::CollectorOutOfRange {
            number: u16::MAX,
            set_size: MAX_SET_COLLECTOR_SIZE,
        });
    };
    if set_size > MAX_SET_COLLECTOR_SIZE {
        return Err(SetBoundsError::CollectorOutOfRange {
            number: set_size,
            set_size: MAX_SET_COLLECTOR_SIZE,
        });
    }
    let mut seen = BTreeSet::new();
    let mut dist = RarityDistribution::default();

    for card in &pack.cards {
        let num = parse_collector_number_ascii(&card.collector_number)?;
        let _ = validate_collector_number_pure(num, set_size)?;
        if !seen.insert(num) {
            return Err(SetBoundsError::DuplicateCollectorNumber { number: num });
        }
        dist = dist.checked_add_rarity(card.rarity)?;
    }

    for (idx, &num) in seen.iter().enumerate() {
        let Ok(expected) = u16::try_from(idx + 1) else {
            return Err(SetBoundsError::CounterOverflow);
        };
        if num != expected {
            return Err(SetBoundsError::NonSequentialCollector {
                expected,
                found: num,
            });
        }
    }

    let _ = dist.validate_conservation_pure(u32::from(set_size))?;
    Ok(dist)
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_collector_number_range_and_set_size_bounds() {
        let raw_size: u16 = kani::any();
        let clamped = clamp_set_size_pure(raw_size);
        assert!(clamped >= 1);
        assert!(clamped <= MAX_SET_COLLECTOR_SIZE);

        let number: u16 = kani::any();
        let set_size: u16 = kani::any();
        match validate_collector_number_pure(number, set_size) {
            Ok(out) => {
                assert!(set_size > 0);
                assert!(out >= 1);
                assert!(out <= set_size);
                assert_eq!(out, number);
            }
            Err(SetBoundsError::EmptySet) => {
                assert_eq!(set_size, 0);
            }
            Err(SetBoundsError::CollectorOutOfRange {
                number: err_num,
                set_size: err_size,
            }) => {
                assert!(set_size > 0);
                assert_eq!(err_num, number);
                assert_eq!(err_size, set_size);
                assert!(number < 1 || number > set_size);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_rarity_distribution_exact_conservation() {
        let common: u16 = kani::any();
        let uncommon: u16 = kani::any();
        let rare: u16 = kani::any();
        let mythic: u16 = kani::any();
        let total_cards: u32 = kani::any();
        let tag: u8 = kani::any();

        let dist = RarityDistribution {
            common,
            uncommon,
            rare,
            mythic,
        };
        let expected_sum = (common as u32) + (uncommon as u32) + (rare as u32) + (mythic as u32);
        assert_eq!(dist.total_u32(), expected_sum);

        match dist.validate_conservation_pure(total_cards) {
            Ok(sum) => {
                assert_eq!(sum, expected_sum);
                assert_eq!(sum, total_cards);
            }
            Err(SetBoundsError::RaritySumMismatch {
                rarity_sum,
                total_cards: expected,
            }) => {
                assert_eq!(rarity_sum, expected_sum);
                assert_eq!(expected, total_cards);
                assert!(expected_sum != total_cards);
            }
            Err(_) => unreachable!(),
        }

        let rarity = match tag % 4 {
            0 => CardRarity::Common,
            1 => CardRarity::Uncommon,
            2 => CardRarity::Rare,
            _ => CardRarity::Mythic,
        };
        match dist.checked_add_rarity(rarity) {
            Ok(next) => assert_eq!(next.total_u32(), expected_sum + 1),
            Err(SetBoundsError::CounterOverflow) => match rarity {
                CardRarity::Common => assert_eq!(common, u16::MAX),
                CardRarity::Uncommon => assert_eq!(uncommon, u16::MAX),
                CardRarity::Rare => assert_eq!(rare, u16::MAX),
                CardRarity::Mythic => assert_eq!(mythic, u16::MAX),
            },
            Err(_) => unreachable!(),
        }
    }
}
