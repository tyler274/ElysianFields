//! Pure-integer Comprehensive Rules section-number validation (`100..=999`),
//! subrule ordinal bounds (`1..=999`), and deterministic bijective canonical
//! sort-key encoding for `ef-mtg-cr`.

use crate::types::RuleNumber;

/// Minimum valid Comprehensive Rules major section number.
pub const MIN_CR_SECTION_NUMBER: u16 = 100;

/// Maximum valid Comprehensive Rules major section number.
pub const MAX_CR_SECTION_NUMBER: u16 = 999;

/// Minimum valid Comprehensive Rules numeric subrule ordinal.
pub const MIN_CR_SUBRULE_ORDINAL: u16 = 1;

/// Maximum valid Comprehensive Rules numeric subrule ordinal.
///
/// Accommodates high-numbered keyword sections such as CR `702.196` with headroom.
pub const MAX_CR_SUBRULE_ORDINAL: u16 = 999;

/// Number of unconditional Kani proof harnesses in this module.
pub const CR_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const SUBRULE_STRIDE: u32 = 27;
const SECTION_STRIDE: u32 = 30_000;

/// Validation errors returned by bounded Comprehensive Rules checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrBoundsError {
    /// Major section number fell outside `100..=999`.
    SectionOutOfRange {
        /// Invalid section number.
        major: u16,
    },
    /// Subrule ordinal fell outside `1..=999`.
    SubruleOutOfRange {
        /// Invalid subrule ordinal.
        sub: u16,
    },
    /// Subrule letter was invalid or present without a subrule ordinal.
    InvalidSubruleLetter {
        /// Raw byte value of the offending letter (or `0` if subrule missing).
        letter: u8,
    },
}

/// Clamps any major number into `[MIN_CR_SECTION_NUMBER, MAX_CR_SECTION_NUMBER]`.
#[must_use]
pub const fn clamp_cr_section_pure(raw_major: u16) -> u16 {
    if raw_major < MIN_CR_SECTION_NUMBER {
        MIN_CR_SECTION_NUMBER
    } else if raw_major > MAX_CR_SECTION_NUMBER {
        MAX_CR_SECTION_NUMBER
    } else {
        raw_major
    }
}

/// Validates that a major section number lies strictly inside `100..=999`.
///
/// # Errors
///
/// Returns [`CrBoundsError::SectionOutOfRange`] if `major` is outside `100..=999`.
pub const fn validate_cr_section_pure(major: u16) -> Result<u16, CrBoundsError> {
    if major < MIN_CR_SECTION_NUMBER || major > MAX_CR_SECTION_NUMBER {
        return Err(CrBoundsError::SectionOutOfRange { major });
    }
    Ok(major)
}

/// Clamps any subrule ordinal into `[MIN_CR_SUBRULE_ORDINAL, MAX_CR_SUBRULE_ORDINAL]`.
#[must_use]
pub const fn clamp_cr_subrule_pure(raw_sub: u16) -> u16 {
    if raw_sub < MIN_CR_SUBRULE_ORDINAL {
        MIN_CR_SUBRULE_ORDINAL
    } else if raw_sub > MAX_CR_SUBRULE_ORDINAL {
        MAX_CR_SUBRULE_ORDINAL
    } else {
        raw_sub
    }
}

/// Validates that a subrule ordinal lies strictly inside `1..=999`.
///
/// # Errors
///
/// Returns [`CrBoundsError::SubruleOutOfRange`] if `sub` is outside `1..=999`.
pub const fn validate_cr_subrule_pure(sub: u16) -> Result<u16, CrBoundsError> {
    if sub < MIN_CR_SUBRULE_ORDINAL || sub > MAX_CR_SUBRULE_ORDINAL {
        return Err(CrBoundsError::SubruleOutOfRange { sub });
    }
    Ok(sub)
}

const fn letter_error_byte(ch: char) -> u8 {
    if ch.is_ascii() { ch as u8 } else { u8::MAX }
}

/// Validates a typed [`RuleNumber`] against section, subrule, and lowercase
/// ASCII letter bounds.
///
/// # Errors
///
/// Returns [`CrBoundsError`] when `major`, `sub`, or `letter` violates bounds.
pub const fn validate_rule_number_bounds_pure(
    rule: RuleNumber,
) -> Result<RuleNumber, CrBoundsError> {
    if validate_cr_section_pure(rule.major).is_err() {
        return Err(CrBoundsError::SectionOutOfRange { major: rule.major });
    }
    match (rule.sub, rule.letter) {
        (None, None) => Ok(rule),
        (None, Some(ch)) => Err(CrBoundsError::InvalidSubruleLetter {
            letter: letter_error_byte(ch),
        }),
        (Some(sub), letter) => {
            if validate_cr_subrule_pure(sub).is_err() {
                return Err(CrBoundsError::SubruleOutOfRange { sub });
            }
            if let Some(ch) = letter
                && !ch.is_ascii_lowercase()
            {
                return Err(CrBoundsError::InvalidSubruleLetter {
                    letter: letter_error_byte(ch),
                });
            }
            Ok(rule)
        }
    }
}

/// Clamps a raw letter rank into `0..=26` (`0` = no letter, `1..=26` = `'a'..='z'`).
const fn clamp_letter_rank_pure(letter_rank: u8) -> u8 {
    if letter_rank > 26 { 26 } else { letter_rank }
}

/// Clamps a raw subrule slot into `0..=999` (`0` = major-only rule).
const fn clamp_subrule_slot_pure(sub: u16) -> u16 {
    if sub > MAX_CR_SUBRULE_ORDINAL {
        MAX_CR_SUBRULE_ORDINAL
    } else {
        sub
    }
}

/// Computes a deterministic, strictly order-preserving `u32` sort key for
/// clamped `(major: 100..=999, sub: 0..=999, letter_rank: 0..=26)`.
#[must_use]
pub const fn canonical_rule_sort_key_pure(major: u16, sub: u16, letter_rank: u8) -> u32 {
    let eff_major = clamp_cr_section_pure(major) as u32;
    let eff_sub = clamp_subrule_slot_pure(sub) as u32;
    let eff_letter = clamp_letter_rank_pure(letter_rank) as u32;
    eff_major * SECTION_STRIDE + eff_sub * SUBRULE_STRIDE + eff_letter
}

/// Validates a [`RuleNumber`] and returns its canonical strictly monotonic
/// `u32` sort key.
///
/// # Errors
///
/// Returns [`CrBoundsError`] if the rule number fails validation.
pub const fn canonical_sort_key_for_rule(rule: RuleNumber) -> Result<u32, CrBoundsError> {
    if let Err(err) = validate_rule_number_bounds_pure(rule) {
        return Err(err);
    }
    let sub = match rule.sub {
        Some(s) => s,
        None => 0,
    };
    let letter_rank = match rule.letter {
        Some(ch) => (ch as u8) - b'a' + 1,
        None => 0,
    };
    Ok(canonical_rule_sort_key_pure(rule.major, sub, letter_rank))
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    #[kani::proof]
    fn kani_cr_section_and_subrule_bounds_exact() {
        let major: u16 = kani::any();
        let clamped_major = clamp_cr_section_pure(major);
        assert!(clamped_major >= MIN_CR_SECTION_NUMBER);
        assert!(clamped_major <= MAX_CR_SECTION_NUMBER);
        assert_eq!(clamp_cr_section_pure(clamped_major), clamped_major);

        match validate_cr_section_pure(major) {
            Ok(out) => {
                assert!(out >= MIN_CR_SECTION_NUMBER);
                assert!(out <= MAX_CR_SECTION_NUMBER);
                assert_eq!(out, major);
            }
            Err(CrBoundsError::SectionOutOfRange { major: err_m }) => {
                assert_eq!(err_m, major);
                assert!(major < MIN_CR_SECTION_NUMBER || major > MAX_CR_SECTION_NUMBER);
            }
            Err(_) => unreachable!(),
        }

        let sub: u16 = kani::any();
        let clamped_sub = clamp_cr_subrule_pure(sub);
        assert!(clamped_sub >= MIN_CR_SUBRULE_ORDINAL);
        assert!(clamped_sub <= MAX_CR_SUBRULE_ORDINAL);
        assert_eq!(clamp_cr_subrule_pure(clamped_sub), clamped_sub);

        match validate_cr_subrule_pure(sub) {
            Ok(out) => {
                assert!(out >= MIN_CR_SUBRULE_ORDINAL);
                assert!(out <= MAX_CR_SUBRULE_ORDINAL);
                assert_eq!(out, sub);
            }
            Err(CrBoundsError::SubruleOutOfRange { sub: err_s }) => {
                assert_eq!(err_s, sub);
                assert!(sub < MIN_CR_SUBRULE_ORDINAL || sub > MAX_CR_SUBRULE_ORDINAL);
            }
            Err(_) => unreachable!(),
        }
    }

    #[kani::proof]
    fn kani_canonical_rule_sort_key_strictly_order_preserving() {
        let a_maj: u16 = kani::any();
        let a_sub: u16 = kani::any();
        let a_let: u8 = kani::any();
        let b_maj: u16 = kani::any();
        let b_sub: u16 = kani::any();
        let b_let: u8 = kani::any();

        let key_a = canonical_rule_sort_key_pure(a_maj, a_sub, a_let);
        let key_b = canonical_rule_sort_key_pure(b_maj, b_sub, b_let);

        let tuple_a = (
            clamp_cr_section_pure(a_maj),
            clamp_subrule_slot_pure(a_sub),
            clamp_letter_rank_pure(a_let),
        );
        let tuple_b = (
            clamp_cr_section_pure(b_maj),
            clamp_subrule_slot_pure(b_sub),
            clamp_letter_rank_pure(b_let),
        );

        assert_eq!(key_a < key_b, tuple_a < tuple_b);
        assert_eq!(key_a == key_b, tuple_a == tuple_b);
    }
}
