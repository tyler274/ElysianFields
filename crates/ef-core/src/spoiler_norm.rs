//! Canonical Unicode confusable normalizer and book-index spoiler firewall SSOT.
//!
//! Pure-Rust, deterministic, `wasm32`-clean, `#![forbid(unsafe_code)]`, and written in
//! strictly pure ASCII using explicit `\u{...}` Unicode scalar escapes.

/// First campaign book index where v4.x gated future-arc entity names are permitted.
///
/// Books 1 through 4B correspond to indices `0..=4` and remain strictly gated.
/// Book 5A post-reveal corresponds to `>= 5`.
pub const SPOILER_BOOK_5A_INDEX: u8 = 5;

/// Deterministic pure-ASCII replacement marker emitted by [`scrub_gated_spoiler`].
pub const SPOILER_SCRUB_MARKER: &str = "[REDACTED_SPOILER]";

/// Returns `true` when `book_index` falls strictly before Book 5A (`< SPOILER_BOOK_5A_INDEX`).
#[must_use]
pub const fn is_book_spoiler_gated(book_index: u8) -> bool {
    book_index < SPOILER_BOOK_5A_INDEX
}

/// Returns `true` when `ch` is an invisible formatting, soft-hyphen, zero-width, or
/// Unicode bidirectional control character (`U+00AD`, `U+061C`, `U+180E`,
/// `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
#[must_use]
pub const fn is_invisible_format_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x00AD
            | 0x061C
            | 0x180E
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x2069
            | 0xFEFF
    )
}

/// Returns `true` when `ch` is a Unicode C0/DEL/C1 control character or invisible/bidi format char.
#[must_use]
pub const fn is_control_or_invisible_char(ch: char) -> bool {
    matches!(ch as u32, 0x00..=0x1F | 0x7F..=0x9F) || is_invisible_format_char(ch)
}

/// Strips all Unicode control and invisible/bidi formatting characters from `input`.
#[must_use]
pub fn strip_control_and_invisible(input: &str) -> String {
    input
        .chars()
        .filter(|&ch| !is_control_or_invisible_char(ch))
        .collect()
}

/// Returns `true` when `ch` is disallowed in XML 1.0 text (C0 other than `\t`/`\n`/`\r`,
/// DEL, or C1 controls) or is an invisible/bidi formatting character.
#[must_use]
pub const fn is_xml_disallowed_or_invisible_char(ch: char) -> bool {
    let cp = ch as u32;
    (cp < 0x20 && cp != b'\t' as u32 && cp != b'\n' as u32 && cp != b'\r' as u32)
        || matches!(cp, 0x7F..=0x9F)
        || is_invisible_format_char(ch)
}

/// Escapes all five XML special characters (`&`, `<`, `>`, `"`, `'`) while stripping
/// XML-invalid control chars (`\t`, `\n`, `\r` preserved) and invisible/bidi format chars.
#[must_use]
pub fn escape_xml_safe(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if is_xml_disallowed_or_invisible_char(ch) {
            continue;
        }
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Returns `true` when `input` contains a forbidden percent-encoded traversal, separator,
/// NUL, double-encoding, scheme colon, or userinfo sequence (case-insensitive ASCII).
#[must_use]
pub fn has_forbidden_percent_encoding(input: &str) -> bool {
    let lower = input.to_ascii_lowercase();
    ["%2e", "%2f", "%5c", "%00", "%25", "%3a", "%40"]
        .iter()
        .any(|needle| lower.contains(needle))
}

/// Folds a Unicode character to its canonical lowercase ASCII scan symbol, or returns `None`
/// when the character should be dropped (zero-width formatters, combining diacritics,
/// whitespace, punctuation, and separators).
#[must_use]
pub fn fold_confusable_ascii(ch: char) -> Option<char> {
    let code = ch as u32;

    // Drop zero-width formatters, bidi controls, and combining diacritical marks.
    if is_invisible_format_char(ch) || matches!(code, 0x0300..=0x036F) {
        return None;
    }

    // Fold fullwidth printable ASCII (U+FF01..=U+FF5E) back to standard ASCII.
    let base = if (0xFF01..=0xFF5E).contains(&code) {
        char::from_u32(code - 0xFEE0).unwrap_or(ch)
    } else {
        ch
    };

    if base.is_ascii() {
        let lower = base.to_ascii_lowercase();
        return match lower {
            'a'..='z' => Some(lower),
            '!' | '|' => Some('i'),
            '$' => Some('s'),
            '@' => Some('a'),
            '1' => Some('i'),
            '0' => Some('o'),
            '3' => Some('e'),
            '4' => Some('a'),
            '5' => Some('s'),
            '7' => Some('t'),
            '2' | '6' | '8' | '9' => Some(lower),
            _ => None,
        };
    }

    let base_code = base as u32;
    // Fold Mathematical Alphanumeric Symbols (U+1D400..=U+1D6A3: 26 contiguous A-Z/a-z blocks).
    if (0x1D400..=0x1D6A3).contains(&base_code) {
        let offset = ((base_code - 0x1D400) % 26) as u8;
        return Some((b'a' + offset) as char);
    }
    // Fold Mathematical Alphanumeric Digits (U+1D7CE..=U+1D7FF: 5 contiguous 0-9 blocks).
    if (0x1D7CE..=0x1D7FF).contains(&base_code) {
        let digit = ((base_code - 0x1D7CE) % 10) as u8;
        return match b'0' + digit {
            b'1' => Some('i'),
            b'0' => Some('o'),
            b'3' => Some('e'),
            b'4' => Some('a'),
            b'5' => Some('s'),
            b'7' => Some('t'),
            other => Some(other as char),
        };
    }
    // Fold Enclosed Alphanumeric Latin letters (circled A-Z and a-z).
    if (0x24B6..=0x24CF).contains(&base_code) {
        let offset = (base_code - 0x24B6) as u8;
        return Some((b'a' + offset) as char);
    }
    if (0x24D0..=0x24E9).contains(&base_code) {
        let offset = (base_code - 0x24D0) as u8;
        return Some((b'a' + offset) as char);
    }

    match base {
        // Cyrillic homoglyphs (lowercase and uppercase).
        '\u{0430}' | '\u{0410}' => Some('a'),
        '\u{0435}' | '\u{0415}' => Some('e'),
        '\u{0456}' | '\u{0406}' => Some('i'),
        '\u{043E}' | '\u{041E}' => Some('o'),
        '\u{0440}' | '\u{0420}' => Some('p'),
        '\u{0441}' | '\u{0421}' => Some('c'),
        '\u{0443}' | '\u{0423}' => Some('y'),
        '\u{0445}' | '\u{0425}' => Some('x'),
        '\u{04BB}' | '\u{04BA}' => Some('h'),
        '\u{04CF}' | '\u{04C0}' => Some('l'),
        '\u{043F}' | '\u{041F}' => Some('n'),
        '\u{0438}' | '\u{0418}' => Some('u'),

        // Greek homoglyphs (lowercase and uppercase).
        '\u{03B1}' | '\u{0391}' => Some('a'),
        '\u{03B5}' | '\u{0395}' => Some('e'),
        '\u{03B9}' | '\u{0399}' => Some('i'),
        '\u{03BD}' | '\u{039D}' => Some('n'),
        '\u{03BF}' | '\u{039F}' => Some('o'),
        '\u{03C1}' | '\u{03A1}' => Some('p'),
        '\u{03C5}' | '\u{03A5}' => Some('u'),
        '\u{03C7}' | '\u{03A7}' => Some('x'),
        '\u{03B7}' | '\u{0397}' => Some('h'),
        '\u{03BA}' | '\u{039A}' => Some('k'),
        '\u{03C4}' | '\u{03A4}' => Some('t'),

        // Latin extended, diacritics, small caps, Roman numerals, and Planck h.
        '\u{0131}' | '\u{026A}' | '\u{2160}' | '\u{2170}' => Some('i'),
        '\u{0144}' | '\u{0143}' | '\u{00F1}' | '\u{00D1}' | '\u{0274}' => Some('n'),
        '\u{00ED}' | '\u{00EC}' | '\u{00EE}' | '\u{00EF}' | '\u{00CD}' | '\u{00CC}'
        | '\u{00CE}' | '\u{00CF}' => Some('i'),
        '\u{00FA}' | '\u{00F9}' | '\u{00FB}' | '\u{00FC}' | '\u{00DA}' | '\u{00D9}'
        | '\u{00DB}' | '\u{00DC}' | '\u{1D1C}' => Some('u'),
        '\u{013A}' | '\u{0139}' | '\u{0142}' | '\u{0141}' | '\u{029F}' | '\u{216C}'
        | '\u{217C}' => Some('l'),
        '\u{029C}' | '\u{210E}' => Some('h'),
        '\u{028F}' => Some('y'),
        '\u{2169}' | '\u{2179}' => Some('x'),

        _ => None,
    }
}

/// Normalizes arbitrary text into a lowercase ASCII scan key with confusables folded,
/// zero-width formatters removed, combining marks stripped, and separators dropped.
#[must_use]
pub fn normalize_spoiler_scan_key(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if let Some(folded) = fold_confusable_ascii(ch) {
            out.push(folded);
        }
    }
    out
}

fn collapse_consecutive_repeats(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev: Option<char> = None;
    for ch in input.chars() {
        if prev != Some(ch) {
            out.push(ch);
            prev = Some(ch);
        }
    }
    out
}

fn has_bidi_override(input: &str) -> bool {
    input
        .chars()
        .any(|ch| matches!(ch as u32, 0x202B | 0x202E | 0x2067))
}

/// Returns `true` if `input` contains the gated v4.x entity token while `book_index < 5`.
///
/// Scans the normalized confusable key and repeat-collapsed view, and also checks reversed
/// views whenever right-to-left bidi embedding/override/isolate controls (`U+202B`/`U+202E`/
/// `U+2067`) appear.
#[must_use]
pub fn contains_gated_spoiler(input: &str, book_index: u8) -> bool {
    if !is_book_spoiler_gated(book_index) {
        return false;
    }
    let needle = concat!("ni", "hilux");
    let key = normalize_spoiler_scan_key(input);
    if key.contains(needle) {
        return true;
    }
    let collapsed = collapse_consecutive_repeats(&key);
    if collapsed.contains(needle) {
        return true;
    }
    if has_bidi_override(input) {
        let rev_key: String = key.chars().rev().collect();
        if rev_key.contains(needle) {
            return true;
        }
        let rev_collapsed = collapse_consecutive_repeats(&rev_key);
        if rev_collapsed.contains(needle) {
            return true;
        }
    }
    false
}

/// Scrubs `input` with [`SPOILER_SCRUB_MARKER`] when [`contains_gated_spoiler`] triggers.
///
/// Returns `(output, was_scrubbed)`.
#[must_use]
pub fn scrub_gated_spoiler(input: &str, book_index: u8) -> (String, bool) {
    if contains_gated_spoiler(input, book_index) {
        (SPOILER_SCRUB_MARKER.to_owned(), true)
    } else {
        (input.to_owned(), false)
    }
}

/// Pure boolean gate model shared with formal Kani verification.
#[cfg(kani)]
#[must_use]
const fn model_contains_gated_spoiler(normalized_has_token: bool, book_index: u8) -> bool {
    is_book_spoiler_gated(book_index) && normalized_has_token
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves that every fullwidth ASCII letter (uppercase and lowercase) folds
    /// strictly to its matching lowercase ASCII letter.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn proof_fullwidth_ascii_folds_to_lowercase() {
        let raw_idx: u8 = kani::any();
        let offset = raw_idx % 26;
        let expected = (b'a' + offset) as char;
        if let Some(fw_upper) = char::from_u32(0xFF21 + u32::from(offset)) {
            assert!(fold_confusable_ascii(fw_upper) == Some(expected));
        }
        if let Some(fw_lower) = char::from_u32(0xFF41 + u32::from(offset)) {
            assert!(fold_confusable_ascii(fw_lower) == Some(expected));
        }
    }

    /// Proves that the book-index spoiler gate strictly blocks Books 1..4B (`0..=4`)
    /// and strictly unlocks at Book 5A+ (`>= 5`).
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn proof_book_gate_strict_before_book5a() {
        let book_index: u8 = kani::any();
        let has_token: bool = kani::any();

        let gated = is_book_spoiler_gated(book_index);
        assert!(gated == (book_index < SPOILER_BOOK_5A_INDEX));
        let blocked = model_contains_gated_spoiler(has_token, book_index);
        if book_index >= SPOILER_BOOK_5A_INDEX {
            assert!(!blocked);
        } else {
            assert!(blocked == has_token);
        }
    }
}
