#![forbid(unsafe_code)]
//! Pure-integer line-wrap width clamping, UTF-8 safe prefix truncation bounds,
//! and bidi run count ceiling clamping for `m1-text-i18n`.
//!
//! Reuses `crate::grapheme::ByteOffset` and `crate::locale::TextDirection`
//! with zero floats, zero unordered maps, zero wall-clock reads, zero PRNG
//! state, `wasm32`-clean, and strictly pure ASCII.

use core::fmt;

use crate::grapheme::ByteOffset;
use crate::locale::TextDirection;

/// Minimum allowed line-wrap width in columns/units.
pub const MIN_WRAP_WIDTH: u32 = 1;

/// Maximum allowed line-wrap width in columns/units.
pub const MAX_WRAP_WIDTH: u32 = 4_096;

/// Default line-wrap width in columns/units.
pub const DEFAULT_WRAP_WIDTH: u32 = 80;

/// Minimum allowed bidirectional run count ceiling.
pub const MIN_BIDI_RUNS: u32 = 1;

/// Maximum allowed bidirectional run count ceiling.
pub const MAX_BIDI_RUNS: u32 = 256;

/// Default bidirectional run count ceiling.
pub const DEFAULT_MAX_BIDI_RUNS: u32 = 64;

/// Exact count of unconditional zero-escape Kani harnesses defined in this module.
pub const TEXT_I18N_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

const _: () = {
    assert!(MIN_WRAP_WIDTH == 1);
    assert!(DEFAULT_WRAP_WIDTH >= MIN_WRAP_WIDTH);
    assert!(DEFAULT_WRAP_WIDTH <= MAX_WRAP_WIDTH);
    assert!(MIN_BIDI_RUNS == 1);
    assert!(DEFAULT_MAX_BIDI_RUNS >= MIN_BIDI_RUNS);
    assert!(DEFAULT_MAX_BIDI_RUNS <= MAX_BIDI_RUNS);
};

/// Fail-closed validation error returned when text layout bounds are exceeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextI18nBoundsError {
    /// Line-wrap width fell outside `MIN_WRAP_WIDTH..=MAX_WRAP_WIDTH`.
    WrapWidthOutOfBounds {
        /// Requested line-wrap width.
        width: u32,
        /// Inclusive minimum allowed width.
        min: u32,
        /// Inclusive maximum allowed width.
        max: u32,
    },
    /// Bidi run cap fell outside `MIN_BIDI_RUNS..=MAX_BIDI_RUNS`.
    BidiRunCapOutOfBounds {
        /// Requested bidi run ceiling.
        runs: u32,
        /// Inclusive minimum allowed ceiling.
        min: u32,
        /// Inclusive maximum allowed ceiling.
        max: u32,
    },
}

impl fmt::Display for TextI18nBoundsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::WrapWidthOutOfBounds { width, min, max } => {
                write!(f, "wrap width {width} out of bounds ({min}..={max})")
            }
            Self::BidiRunCapOutOfBounds { runs, min, max } => {
                write!(f, "bidi run cap {runs} out of bounds ({min}..={max})")
            }
        }
    }
}

impl std::error::Error for TextI18nBoundsError {}

/// Clamps a line-wrap width into `MIN_WRAP_WIDTH..=MAX_WRAP_WIDTH`.
#[must_use]
pub const fn clamp_wrap_width_pure(raw: u32) -> u32 {
    if raw < MIN_WRAP_WIDTH {
        MIN_WRAP_WIDTH
    } else if raw > MAX_WRAP_WIDTH {
        MAX_WRAP_WIDTH
    } else {
        raw
    }
}

/// Returns `true` when `raw` lies inside `MIN_WRAP_WIDTH..=MAX_WRAP_WIDTH`.
#[must_use]
pub const fn validate_wrap_width_pure(raw: u32) -> bool {
    raw >= MIN_WRAP_WIDTH && raw <= MAX_WRAP_WIDTH
}

/// Fail-closed validator for line-wrap width.
pub const fn validate_wrap_width(raw: u32) -> Result<u32, TextI18nBoundsError> {
    if validate_wrap_width_pure(raw) {
        Ok(raw)
    } else {
        Err(TextI18nBoundsError::WrapWidthOutOfBounds {
            width: raw,
            min: MIN_WRAP_WIDTH,
            max: MAX_WRAP_WIDTH,
        })
    }
}

/// Returns `true` when `idx` is a UTF-8 scalar boundary in `bytes`.
///
/// Matches `str::is_char_boundary` for valid UTF-8 sequences: `0` and
/// `bytes.len()` are boundaries, out-of-range indices are not, and any byte
/// not matching continuation bit pattern `10xxxxxx` (`0x80..=0xBF`) is a
/// boundary.
#[must_use]
pub const fn is_utf8_char_boundary_pure(bytes: &[u8], idx: usize) -> bool {
    if idx > bytes.len() {
        false
    } else if idx == 0 || idx == bytes.len() {
        true
    } else {
        (bytes[idx] & 0xC0) != 0x80
    }
}

/// Finds the largest UTF-8 scalar boundary `<= min(max_bytes, bytes.len())`.
///
/// Never stops on a continuation byte (`10xxxxxx`), so prefix slices never
/// split a multi-byte UTF-8 scalar sequence.
#[must_use]
pub const fn utf8_safe_boundary_in_bytes_pure(bytes: &[u8], max_bytes: usize) -> usize {
    let mut pos = if max_bytes < bytes.len() {
        max_bytes
    } else {
        bytes.len()
    };
    while pos > 0 && pos < bytes.len() && (bytes[pos] & 0xC0) == 0x80 {
        pos -= 1;
    }
    pos
}

/// Returns the largest UTF-8 char boundary byte offset `<= max_bytes`.
#[must_use]
pub const fn utf8_safe_prefix_len_pure(text: &str, max_bytes: usize) -> usize {
    utf8_safe_boundary_in_bytes_pure(text.as_bytes(), max_bytes)
}

/// Returns the UTF-8 safe prefix length wrapped as a [`ByteOffset`].
#[must_use]
pub const fn utf8_safe_prefix_offset(text: &str, max_bytes: usize) -> ByteOffset {
    ByteOffset(utf8_safe_prefix_len_pure(text, max_bytes))
}

/// Returns the longest valid UTF-8 prefix slice of `text` with byte length `<= max_bytes`.
#[must_use]
pub fn truncate_utf8_safe(text: &str, max_bytes: usize) -> &str {
    let end = utf8_safe_prefix_len_pure(text, max_bytes);
    &text[..end]
}

/// Clamps a bidirectional run count ceiling into `MIN_BIDI_RUNS..=MAX_BIDI_RUNS`.
#[must_use]
pub const fn clamp_bidi_run_cap_pure(raw: u32) -> u32 {
    if raw < MIN_BIDI_RUNS {
        MIN_BIDI_RUNS
    } else if raw > MAX_BIDI_RUNS {
        MAX_BIDI_RUNS
    } else {
        raw
    }
}

/// Fail-closed validator for a bidirectional run count ceiling.
pub const fn validate_bidi_run_cap(raw: u32) -> Result<u32, TextI18nBoundsError> {
    if raw >= MIN_BIDI_RUNS && raw <= MAX_BIDI_RUNS {
        Ok(raw)
    } else {
        Err(TextI18nBoundsError::BidiRunCapOutOfBounds {
            runs: raw,
            min: MIN_BIDI_RUNS,
            max: MAX_BIDI_RUNS,
        })
    }
}

/// Result of bounded bidi run admission preserving exact run count conservation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BidiRunAdmission {
    /// Runs admitted within `effective_cap`.
    pub accepted: u32,
    /// Runs truncated because `requested_runs > effective_cap`.
    pub truncated: u32,
    /// Effective ceiling after clamping into `MIN_BIDI_RUNS..=MAX_BIDI_RUNS`.
    pub effective_cap: u32,
}

/// Admits requested bidi runs under a clamped ceiling with exact conservation:
/// `accepted <= effective_cap` and `accepted + truncated == requested_runs`.
#[must_use]
pub const fn admit_bidi_runs_bounded_pure(
    requested_runs: u32,
    requested_cap: u32,
) -> BidiRunAdmission {
    let effective_cap = clamp_bidi_run_cap_pure(requested_cap);
    let accepted = if requested_runs <= effective_cap {
        requested_runs
    } else {
        effective_cap
    };
    let truncated = requested_runs - accepted;
    BidiRunAdmission {
        accepted,
        truncated,
        effective_cap,
    }
}

/// Bounded bidi run layout header reusing [`TextDirection`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BidiRunHeader {
    /// Resolved base paragraph direction.
    pub direction: TextDirection,
    /// Clamped wrap width (`MIN_WRAP_WIDTH..=MAX_WRAP_WIDTH`).
    pub wrap_width: u32,
    /// Clamped bidi run ceiling (`MIN_BIDI_RUNS..=MAX_BIDI_RUNS`).
    pub max_runs: u32,
}

impl BidiRunHeader {
    /// Constructs a header by clamping `wrap_width` and `max_runs`.
    #[must_use]
    pub const fn new_clamped(direction: TextDirection, wrap_width: u32, max_runs: u32) -> Self {
        Self {
            direction,
            wrap_width: clamp_wrap_width_pure(wrap_width),
            max_runs: clamp_bidi_run_cap_pure(max_runs),
        }
    }

    /// Returns `true` when both numeric bounds lie inside their canonical ranges.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        validate_wrap_width_pure(self.wrap_width)
            && self.max_runs >= MIN_BIDI_RUNS
            && self.max_runs <= MAX_BIDI_RUNS
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_wrap_width_and_bidi_run_cap_bounds() {
        let raw_width: u32 = kani::any();
        let raw_runs: u32 = kani::any();
        let raw_cap: u32 = kani::any();

        let clamped_w = clamp_wrap_width_pure(raw_width);
        assert!(clamped_w >= MIN_WRAP_WIDTH && clamped_w <= MAX_WRAP_WIDTH);
        assert_eq!(clamp_wrap_width_pure(clamped_w), clamped_w);
        assert_eq!(validate_wrap_width_pure(raw_width), clamped_w == raw_width);
        assert_eq!(
            validate_wrap_width(raw_width).is_ok(),
            validate_wrap_width_pure(raw_width)
        );

        let eff_cap = clamp_bidi_run_cap_pure(raw_cap);
        assert!(eff_cap >= MIN_BIDI_RUNS && eff_cap <= MAX_BIDI_RUNS);
        assert_eq!(clamp_bidi_run_cap_pure(eff_cap), eff_cap);
        assert_eq!(validate_bidi_run_cap(raw_cap).is_ok(), eff_cap == raw_cap);

        let admission = admit_bidi_runs_bounded_pure(raw_runs, raw_cap);
        assert_eq!(admission.effective_cap, eff_cap);
        assert!(admission.accepted <= admission.effective_cap);
        assert_eq!(
            (admission.accepted as u64) + (admission.truncated as u64),
            raw_runs as u64
        );
    }

    #[kani::proof]
    fn kani_utf8_safe_prefix_truncation_never_splits_scalar() {
        let bytes: [u8; 8] = kani::any();
        let max_bytes: usize = kani::any();

        let capped_max = if max_bytes < bytes.len() {
            max_bytes
        } else {
            bytes.len()
        };
        let pos = utf8_safe_boundary_in_bytes_pure(&bytes, max_bytes);
        assert!(pos <= bytes.len());
        assert!(pos <= capped_max);
        assert!(is_utf8_char_boundary_pure(&bytes, pos));
        if pos < capped_max {
            assert!(!is_utf8_char_boundary_pure(&bytes, pos + 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_width_and_bidi_run_cap_behave_correctly() {
        assert_eq!(clamp_wrap_width_pure(0), MIN_WRAP_WIDTH);
        assert_eq!(clamp_wrap_width_pure(80), 80);
        assert_eq!(clamp_wrap_width_pure(99_999), MAX_WRAP_WIDTH);
        assert_eq!(
            validate_wrap_width(0),
            Err(TextI18nBoundsError::WrapWidthOutOfBounds {
                width: 0,
                min: MIN_WRAP_WIDTH,
                max: MAX_WRAP_WIDTH,
            })
        );
        assert_eq!(
            validate_bidi_run_cap(MAX_BIDI_RUNS + 1),
            Err(TextI18nBoundsError::BidiRunCapOutOfBounds {
                runs: MAX_BIDI_RUNS + 1,
                min: MIN_BIDI_RUNS,
                max: MAX_BIDI_RUNS,
            })
        );

        let adm = admit_bidi_runs_bounded_pure(100, DEFAULT_MAX_BIDI_RUNS);
        assert_eq!(adm.accepted, 64);
        assert_eq!(adm.truncated, 36);
        assert_eq!(adm.effective_cap, 64);
    }

    #[test]
    fn utf8_prefix_truncation_never_splits_multibyte_scalars() {
        // 'a' (1B) + U+00E9 (2B) + U+4E2D (3B) + U+1F600 (4B) = 10B
        let sample = "a\u{00E9}\u{4E2D}\u{1F600}";
        assert_eq!(sample.len(), 10);

        let expected = [
            (0, ""),
            (1, "a"),
            (2, "a"),
            (3, "a\u{00E9}"),
            (4, "a\u{00E9}"),
            (5, "a\u{00E9}"),
            (6, "a\u{00E9}\u{4E2D}"),
            (7, "a\u{00E9}\u{4E2D}"),
            (8, "a\u{00E9}\u{4E2D}"),
            (9, "a\u{00E9}\u{4E2D}"),
            (10, sample),
            (99, sample),
        ];
        for (limit, want) in expected {
            assert_eq!(truncate_utf8_safe(sample, limit), want, "limit={limit}");
            let offset = utf8_safe_prefix_offset(sample, limit);
            assert!(sample.is_char_boundary(offset.as_usize()));
            assert_eq!(offset.as_usize(), want.len());
        }
    }
}
