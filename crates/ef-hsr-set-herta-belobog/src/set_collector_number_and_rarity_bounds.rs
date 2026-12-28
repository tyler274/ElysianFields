//! Pure-integer collector number, rarity conservation, and spoiler-hygiene
//! bounds for the Herta Space Station (`HSS`) and Jarilo-VI / Belobog (`BLB`)
//! card sets.
//!
//! All helpers avoid floating-point math, unordered collections, clocks,
//! randomness, and heap allocations in core checks so they remain deterministic
//! and `wasm32`-clean.

#![forbid(unsafe_code)]

use ef_hsr_sets::CardRarity;

/// Maximum supported collector number inside a single modular set pack.
pub const MAX_SET_COLLECTOR_SIZE: u32 = 1_024;

/// Basis-point denominator (`100.00% = 10_000 bps`).
pub const BPS_SCALE: u32 = 10_000;

/// Exact count of unconditional zero-escape Kani harnesses in this module.
pub const SET_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const GATED_V4_TOKEN: &str = concat!("ni", "hilux");

/// Validation failures for collector-number and rarity-conservation checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectorBoundsError {
    /// Collector number string was empty, non-ASCII-digit, zero, or overflowed `u32`.
    InvalidCollectorNumber,
    /// Configured set size exceeded [`MAX_SET_COLLECTOR_SIZE`] or was zero.
    InvalidSetSize { set_size: u32 },
    /// Collector number fell outside `1..=set_size`.
    CollectorNumberOutOfRange { number: u32, set_size: u32 },
    /// Collector number sequence was duplicated or non-sequential.
    NonSequentialCollectorNumber { expected: u32, found: u32 },
    /// Collector slice length did not match the declared complete set size.
    IncompleteSetCount { actual: u32, expected: u32 },
    /// Adding another card overflowed the `u32` rarity counter.
    RarityCountOverflow,
    /// Sum of rarity buckets did not equal the expected total card count.
    RarityTotalMismatch { sum: u32, expected_total: u32 },
}

/// Exact integer counts for all four [`CardRarity`] tiers in a card set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RarityDistribution {
    /// Count of [`CardRarity::Common`] cards.
    pub common: u32,
    /// Count of [`CardRarity::Uncommon`] cards.
    pub uncommon: u32,
    /// Count of [`CardRarity::Rare`] cards.
    pub rare: u32,
    /// Count of [`CardRarity::Mythic`] cards.
    pub mythic: u32,
}

impl RarityDistribution {
    /// Creates a new distribution from explicit tier counts.
    #[must_use]
    pub const fn new(common: u32, uncommon: u32, rare: u32, mythic: u32) -> Self {
        Self {
            common,
            uncommon,
            rare,
            mythic,
        }
    }

    /// Returns the checked sum across all four rarity buckets.
    #[must_use]
    pub const fn total_checked(self) -> Option<u32> {
        let Some(cu) = self.common.checked_add(self.uncommon) else {
            return None;
        };
        let Some(cur) = cu.checked_add(self.rare) else {
            return None;
        };
        cur.checked_add(self.mythic)
    }

    /// Returns the count stored for a specific [`CardRarity`] tier.
    #[must_use]
    pub const fn count_for(self, rarity: CardRarity) -> u32 {
        match rarity {
            CardRarity::Common => self.common,
            CardRarity::Uncommon => self.uncommon,
            CardRarity::Rare => self.rare,
            CardRarity::Mythic => self.mythic,
        }
    }

    /// Returns a new distribution with one card recorded in `rarity`.
    pub const fn record_pure(mut self, rarity: CardRarity) -> Result<Self, CollectorBoundsError> {
        let slot = match rarity {
            CardRarity::Common => &mut self.common,
            CardRarity::Uncommon => &mut self.uncommon,
            CardRarity::Rare => &mut self.rare,
            CardRarity::Mythic => &mut self.mythic,
        };
        match slot.checked_add(1) {
            Some(next) => {
                *slot = next;
                Ok(self)
            }
            None => Err(CollectorBoundsError::RarityCountOverflow),
        }
    }

    /// Verifies that `common + uncommon + rare + mythic == expected_total`
    /// without integer overflow.
    pub const fn validate_conservation_pure(
        self,
        expected_total: u32,
    ) -> Result<u32, CollectorBoundsError> {
        let Some(sum) = self.total_checked() else {
            return Err(CollectorBoundsError::RarityCountOverflow);
        };
        if sum != expected_total {
            return Err(CollectorBoundsError::RarityTotalMismatch {
                sum,
                expected_total,
            });
        }
        Ok(sum)
    }

    /// Builds a [`RarityDistribution`] from an iterator of [`CardRarity`] values
    /// and verifies exact conservation against `expected_total`.
    pub fn from_rarities_pure(
        rarities: impl IntoIterator<Item = CardRarity>,
        expected_total: u32,
    ) -> Result<Self, CollectorBoundsError> {
        let mut dist = Self::default();
        for rarity in rarities {
            dist = dist.record_pure(rarity)?;
        }
        dist.validate_conservation_pure(expected_total)?;
        Ok(dist)
    }
}

/// Computes `count / total` in basis points (`0..=10_000`) using pure `u64`
/// integer math.
///
/// Returns `0` when `total == 0` and clamps `count > total` to `BPS_SCALE`.
#[must_use]
pub const fn rarity_share_bps_pure(count: u32, total: u32) -> u32 {
    if total == 0 {
        return 0;
    }
    let bounded = if count > total { total } else { count };
    let num = (bounded as u64) * (BPS_SCALE as u64);
    (num / (total as u64)) as u32
}

/// Returns `true` iff `set_size` is in `1..=MAX_SET_COLLECTOR_SIZE` and
/// `number` is in `1..=set_size`.
#[must_use]
pub const fn validate_collector_number_in_bounds_pure(number: u32, set_size: u32) -> bool {
    set_size >= 1 && set_size <= MAX_SET_COLLECTOR_SIZE && number >= 1 && number <= set_size
}

/// Parses a non-empty ASCII decimal collector number string (`"001"` -> `1`).
///
/// Rejects empty strings, whitespace, signs, non-digit bytes, `0`, and `u32`
/// overflow.
pub fn parse_collector_number_pure(raw: &str) -> Result<u32, CollectorBoundsError> {
    let bytes = raw.as_bytes();
    if bytes.is_empty() {
        return Err(CollectorBoundsError::InvalidCollectorNumber);
    }
    let mut value: u32 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return Err(CollectorBoundsError::InvalidCollectorNumber);
        }
        let digit = u32::from(b - b'0');
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or(CollectorBoundsError::InvalidCollectorNumber)?;
    }
    if value == 0 {
        return Err(CollectorBoundsError::InvalidCollectorNumber);
    }
    Ok(value)
}

/// Verifies that `numbers` are strictly unique sequential collector numbers
/// `1, 2, ..., numbers.len()` within `1..=set_size`, and returns the verified
/// count.
pub fn validate_sequential_collector_numbers(
    numbers: &[u32],
    set_size: u32,
) -> Result<u32, CollectorBoundsError> {
    if set_size == 0 || set_size > MAX_SET_COLLECTOR_SIZE {
        return Err(CollectorBoundsError::InvalidSetSize { set_size });
    }
    let Ok(count) = u32::try_from(numbers.len()) else {
        return Err(CollectorBoundsError::InvalidSetSize {
            set_size: MAX_SET_COLLECTOR_SIZE.saturating_add(1),
        });
    };
    if count != set_size {
        return Err(CollectorBoundsError::IncompleteSetCount {
            actual: count,
            expected: set_size,
        });
    }
    for (idx, &number) in numbers.iter().enumerate() {
        let expected = (idx as u32) + 1;
        if !validate_collector_number_in_bounds_pure(number, set_size) {
            return Err(CollectorBoundsError::CollectorNumberOutOfRange { number, set_size });
        }
        if number != expected {
            return Err(CollectorBoundsError::NonSequentialCollectorNumber {
                expected,
                found: number,
            });
        }
    }
    Ok(count)
}

/// Parses and validates a complete sequential slice of ASCII collector number
/// strings (`"001"..="030"`) against `set_size`.
pub fn validate_sequential_collector_strings(
    raw_numbers: &[&str],
    set_size: u32,
) -> Result<u32, CollectorBoundsError> {
    if set_size == 0 || set_size > MAX_SET_COLLECTOR_SIZE {
        return Err(CollectorBoundsError::InvalidSetSize { set_size });
    }
    let Ok(count) = u32::try_from(raw_numbers.len()) else {
        return Err(CollectorBoundsError::InvalidSetSize {
            set_size: MAX_SET_COLLECTOR_SIZE.saturating_add(1),
        });
    };
    if count != set_size {
        return Err(CollectorBoundsError::IncompleteSetCount {
            actual: count,
            expected: set_size,
        });
    }
    for (idx, raw) in raw_numbers.iter().enumerate() {
        let number = parse_collector_number_pure(raw)?;
        let expected = (idx as u32) + 1;
        if !validate_collector_number_in_bounds_pure(number, set_size) {
            return Err(CollectorBoundsError::CollectorNumberOutOfRange { number, set_size });
        }
        if number != expected {
            return Err(CollectorBoundsError::NonSequentialCollectorNumber {
                expected,
                found: number,
            });
        }
    }
    Ok(count)
}

fn fold_v4_token_byte(ch: char) -> Option<u8> {
    let code = ch as u32;
    if ch.is_control()
        || matches!(
            code,
            0x00AD
                | 0x0300..=0x036F
                | 0x061C
                | 0x180E
                | 0x200B..=0x200F
                | 0x202A..=0x202E
                | 0x2060..=0x2069
                | 0xFEFF
        )
    {
        return None;
    }
    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };
    if base.is_ascii() {
        return match base.to_ascii_lowercase() {
            'a'..='z' => Some(base.to_ascii_lowercase() as u8),
            '1' | '!' | '|' => Some(b'i'),
            '0' => Some(b'o'),
            '3' => Some(b'e'),
            '4' | '@' => Some(b'a'),
            '5' | '$' => Some(b's'),
            '7' => Some(b't'),
            _ => None,
        };
    }
    let bc = base as u32;
    if (0x1D400..=0x1D6A3).contains(&bc) {
        return Some(b'a' + ((bc - 0x1D400) % 26) as u8);
    }
    if (0x24B6..=0x24CF).contains(&bc) {
        return Some(b'a' + (bc - 0x24B6) as u8);
    }
    if (0x24D0..=0x24E9).contains(&bc) {
        return Some(b'a' + (bc - 0x24D0) as u8);
    }
    match base {
        '\u{0456}' | '\u{0406}' | '\u{03B9}' | '\u{0399}' | '\u{0131}' | '\u{026A}' => Some(b'i'),
        '\u{043F}' | '\u{041F}' | '\u{03BD}' | '\u{039D}' | '\u{0274}' => Some(b'n'),
        '\u{04BB}' | '\u{04BA}' | '\u{03B7}' | '\u{0397}' | '\u{029C}' | '\u{210E}' => Some(b'h'),
        '\u{04CF}' | '\u{04C0}' | '\u{029F}' => Some(b'l'),
        '\u{0438}' | '\u{0418}' | '\u{03C5}' | '\u{03A5}' | '\u{1D1C}' => Some(b'u'),
        '\u{0445}' | '\u{0425}' | '\u{03C7}' | '\u{03A7}' => Some(b'x'),
        _ => None,
    }
}

/// Returns `true` iff `text` contains no case-insensitive occurrence of the
/// gated v4.x frame-narrator identity token across leetspeak, punctuation
/// splits, repeated characters, fullwidth/Cyrillic/Greek homoglyphs,
/// zero-width/BiDi formatting characters, and forward/reversed order.
#[must_use]
pub fn contains_no_gated_v4_token_pure(text: &str) -> bool {
    let needle = GATED_V4_TOKEN.as_bytes();
    let n = needle.len();
    if n == 0 {
        return true;
    }
    let mut ring = [0u8; 7];
    debug_assert_eq!(n, ring.len());
    let mut count = 0usize;
    let mut prev: Option<u8> = None;

    for ch in text.chars() {
        let Some(folded) = fold_v4_token_byte(ch) else {
            continue;
        };
        if prev == Some(folded) {
            continue;
        }
        prev = Some(folded);
        if count < n {
            ring[count] = folded;
            count += 1;
        } else {
            ring.copy_within(1..n, 0);
            ring[n - 1] = folded;
        }
        if count == n {
            let mut fwd = true;
            let mut rev = true;
            let mut j = 0;
            while j < n {
                if ring[j] != needle[j] {
                    fwd = false;
                }
                if ring[j] != needle[n - 1 - j] {
                    rev = false;
                }
                j += 1;
            }
            if fwd || rev {
                return false;
            }
        }
    }
    true
}

#[cfg(kani)]
mod kani_proofs {
    use super::{
        BPS_SCALE, MAX_SET_COLLECTOR_SIZE, RarityDistribution, rarity_share_bps_pure,
        validate_collector_number_in_bounds_pure,
    };

    #[kani::proof]
    fn kani_collector_number_bounds_and_sequential_step() {
        let number: u32 = kani::any();
        let set_size: u32 = kani::any();
        let step_idx: u16 = kani::any();

        let in_bounds = validate_collector_number_in_bounds_pure(number, set_size);
        assert!(!validate_collector_number_in_bounds_pure(0, set_size));
        assert!(!validate_collector_number_in_bounds_pure(number, 0));
        if set_size > MAX_SET_COLLECTOR_SIZE {
            assert!(!in_bounds);
        }
        if in_bounds {
            assert!(number >= 1);
            assert!(number <= set_size);
            assert!(set_size <= MAX_SET_COLLECTOR_SIZE);
        }

        let base_len = (step_idx as u32) % MAX_SET_COLLECTOR_SIZE;
        let next_num = base_len + 1;
        assert!(next_num > base_len);
        assert!(validate_collector_number_in_bounds_pure(
            next_num,
            MAX_SET_COLLECTOR_SIZE
        ));
    }

    #[kani::proof]
    fn kani_rarity_conservation_and_share_bps_bounds() {
        let c: u16 = kani::any();
        let u: u16 = kani::any();
        let r: u16 = kani::any();
        let m: u16 = kani::any();
        let expected_total: u32 = kani::any();
        let sample_count: u32 = kani::any();
        let sample_total: u32 = kani::any();

        let dist = RarityDistribution::new(u32::from(c), u32::from(u), u32::from(r), u32::from(m));
        let sum = u32::from(c) + u32::from(u) + u32::from(r) + u32::from(m);
        assert_eq!(dist.total_checked(), Some(sum));
        assert_eq!(
            dist.validate_conservation_pure(expected_total).is_ok(),
            sum == expected_total
        );

        let bps = rarity_share_bps_pure(sample_count, sample_total);
        assert!(bps <= BPS_SCALE);
        assert_eq!(rarity_share_bps_pure(0, sample_total), 0);
        if sample_total > 0 {
            assert_eq!(rarity_share_bps_pure(sample_total, sample_total), BPS_SCALE);
        } else {
            assert_eq!(bps, 0);
        }
    }
}
