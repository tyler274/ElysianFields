//! Fail-closed byte/line caps, control-character and markup sanitization,
//! bounded Commander/Partner extraction (`0..=2`), and deterministic
//! normalized card-key generation for universal decklist imports.
//!
//! Zero-Bevy, `#[forbid(unsafe_code)]`, pure integer, zero floats, zero
//! `HashMap`/`HashSet`/`std::time`/`rand`, `wasm32`-clean, and pure ASCII.
//! Reuses `ef_core::digest::fnv1a_64`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Strict maximum accepted byte length for a raw decklist import payload (`256 KiB`).
pub const MAX_IMPORT_BYTES: usize = 262_144;

/// Strict maximum accepted line count for a raw decklist import payload.
pub const MAX_IMPORT_LINES: usize = 2_048;

/// Maximum permitted commanders in a decklist (0 = non-Commander, 1 = solo, 2 = Partner).
pub const MAX_COMMANDERS: usize = 2;

/// Validation failures returned by the universal decklist importer sanitizer.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum DecklistImportBoundsError {
    #[error("import payload {byte_len} bytes exceeds cap {MAX_IMPORT_BYTES}")]
    PayloadTooLarge { byte_len: usize },
    #[error("import line count {line_count} exceeds cap {MAX_IMPORT_LINES}")]
    TooManyLines { line_count: usize },
    #[error("commander count {count} exceeds cap {MAX_COMMANDERS}")]
    TooManyCommanders { count: usize },
    #[error("duplicate commander key '{key}'")]
    DuplicateCommander { key: String },
}

/// Pure envelope bounds check shared with Kani proofs.
///
/// # Errors
///
/// Fails closed if `byte_len > MAX_IMPORT_BYTES` or `line_count > MAX_IMPORT_LINES`.
pub const fn validate_import_envelope_pure(
    byte_len: usize,
    line_count: usize,
) -> Result<(), DecklistImportBoundsError> {
    if byte_len > MAX_IMPORT_BYTES {
        return Err(DecklistImportBoundsError::PayloadTooLarge { byte_len });
    }
    if line_count > MAX_IMPORT_LINES {
        return Err(DecklistImportBoundsError::TooManyLines { line_count });
    }
    Ok(())
}

/// Pure commander-count cap check shared with Kani proofs.
///
/// # Errors
///
/// Fails closed if `count > MAX_COMMANDERS`.
pub const fn validate_commander_count_pure(count: usize) -> Result<(), DecklistImportBoundsError> {
    if count > MAX_COMMANDERS {
        return Err(DecklistImportBoundsError::TooManyCommanders { count });
    }
    Ok(())
}

/// Returns `true` when `byte` is an allowed whitespace control byte (`\t`, `\n`, `\r`)
/// or a non-control byte (`0x20..=0x7E`). Rejects all other C0 controls and `DEL` (`0x7F`).
#[must_use]
pub const fn is_allowed_import_byte(byte: u8) -> bool {
    matches!(byte, b'\t' | b'\n' | b'\r' | 0x20..=0x7E)
}

/// Strips forbidden control characters (`0x00..=0x1F` except `\t`, `\n`, `\r`, plus `0x7F`),
/// drops `<script>...</script>` and `<style>...</style>` block contents (ASCII
/// case-insensitive, fail-closed when unclosed), and neutralizes remaining HTML/script
/// markup angle brackets (`<...>` tags and stray `<`/`>`).
/// Collapses repeated horizontal whitespace and trims leading/trailing whitespace.
#[must_use]
pub fn sanitize_import_line(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    let mut last_was_space = true;
    let mut i = 0usize;

    while i < bytes.len() {
        if !in_tag
            && bytes[i] == b'<'
            && let Some((tag, open_end, self_closing)) = parse_blocked_open_tag(bytes, i)
        {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
            i = if self_closing {
                open_end
            } else {
                find_blocked_close_tag_end(bytes, open_end, tag).unwrap_or(bytes.len())
            };
            continue;
        }

        let ch = raw[i..].chars().next().unwrap_or('\0');
        i += ch.len_utf8();

        if ch == '<' {
            in_tag = true;
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
            continue;
        }
        if ch == '>' {
            in_tag = false;
            continue;
        }
        if in_tag {
            continue;
        }
        if !ch.is_ascii() {
            continue;
        }
        let b = ch as u8;
        if b == b' ' || b == b'\t' || b == b'\n' || b == b'\r' {
            if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
            continue;
        }
        if !is_allowed_import_byte(b) {
            continue;
        }
        out.push(ch);
        last_was_space = false;
    }

    if out.ends_with(' ') {
        let _ = out.pop();
    }
    out
}

fn parse_blocked_open_tag(bytes: &[u8], start: usize) -> Option<(&'static [u8], usize, bool)> {
    const BLOCKED: [&[u8]; 2] = [b"script", b"style"];
    let name_start = start.checked_add(1)?;
    for tag in BLOCKED {
        let name_end = name_start.checked_add(tag.len())?;
        if name_end > bytes.len() || !bytes[name_start..name_end].eq_ignore_ascii_case(tag) {
            continue;
        }
        if name_end < bytes.len() {
            let next = bytes[name_end];
            if !matches!(next, b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n') {
                continue;
            }
        }
        let mut idx = name_end;
        while idx < bytes.len() && bytes[idx] != b'>' {
            idx += 1;
        }
        if idx >= bytes.len() {
            // Unclosed opening `<script` or `<style`: drop through end of line.
            return Some((tag, bytes.len(), false));
        }
        let mut prev = idx;
        while prev > name_end && bytes[prev - 1].is_ascii_whitespace() {
            prev -= 1;
        }
        let self_closing = prev > name_end && bytes[prev - 1] == b'/';
        return Some((tag, idx + 1, self_closing));
    }
    None
}

fn find_blocked_close_tag_end(bytes: &[u8], from: usize, tag: &[u8]) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 1 < bytes.len()
            && bytes[i + 1] == b'/'
            && i + 2 + tag.len() <= bytes.len()
            && bytes[i + 2..i + 2 + tag.len()].eq_ignore_ascii_case(tag)
        {
            let mut j = i + 2 + tag.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'>' {
                return Some(j + 1);
            }
        }
        i += 1;
    }
    None
}

/// Generates a deterministic normalized ASCII card key:
/// - Strips control characters and `<...>` markup via [`sanitize_import_line`].
/// - ASCII case-folds to lowercase.
/// - Drops apostrophes/backticks (`"Urza's Saga"` -> `"urzas saga"`).
/// - Maps `-`, `_`, `/` separators to single spaces and drops other punctuation.
/// - Collapses repeated whitespace and trims ends.
#[must_use]
pub fn normalize_card_key(raw: &str) -> String {
    let sanitized = sanitize_import_line(raw);
    let mut out = String::with_capacity(sanitized.len());
    let mut last_was_space = true;

    for ch in sanitized.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_was_space = false;
        } else if matches!(ch, '\'' | '`') {
            continue;
        } else if (ch == ' ' || ch == '-' || ch == '_' || ch == '/') && !last_was_space {
            out.push(' ');
            last_was_space = true;
        }
    }

    if out.ends_with(' ') {
        let _ = out.pop();
    }
    out
}

/// Validates strict byte and line caps BEFORE allocating or parsing lines.
///
/// # Errors
///
/// Returns [`DecklistImportBoundsError`] if byte or line limits are exceeded.
pub fn validate_raw_import_bounds(raw: &str) -> Result<usize, DecklistImportBoundsError> {
    let byte_len = raw.len();
    if byte_len > MAX_IMPORT_BYTES {
        return Err(DecklistImportBoundsError::PayloadTooLarge { byte_len });
    }
    let mut line_count: usize = 0;
    for b in raw.bytes() {
        if b == b'\n' {
            line_count = line_count.saturating_add(1);
            if line_count > MAX_IMPORT_LINES {
                return Err(DecklistImportBoundsError::TooManyLines { line_count });
            }
        }
    }
    let total_lines = if raw.is_empty() {
        0
    } else if raw.ends_with('\n') {
        line_count
    } else {
        line_count.saturating_add(1)
    };
    validate_import_envelope_pure(byte_len, total_lines)?;
    Ok(total_lines)
}

/// Extracts and validates 0, 1, or 2 (Partner) commander keys from raw candidate lines.
/// Empty or markup-only entries are ignored cleanly.
///
/// # Errors
///
/// Fails closed if more than 2 commanders are supplied or normalized keys collide.
pub fn extract_commanders(candidates: &[&str]) -> Result<Vec<String>, DecklistImportBoundsError> {
    let mut seen = BTreeSet::new();
    let mut commanders = Vec::new();

    for &raw in candidates {
        let key = normalize_card_key(raw);
        if key.is_empty() {
            continue;
        }
        if !seen.insert(key.clone()) {
            return Err(DecklistImportBoundsError::DuplicateCommander { key });
        }
        commanders.push(key);
        validate_commander_count_pure(commanders.len())?;
    }

    Ok(commanders)
}

/// Fully validated, sanitized universal decklist import envelope ready for downstream parsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizedDecklistEnvelope {
    pub raw_byte_len: usize,
    pub raw_line_count: usize,
    pub sanitized_lines: Vec<String>,
    pub commander_keys: Vec<String>,
    pub normalized_card_keys: Vec<String>,
    pub digest_u64: u64,
}

/// Enforces byte/line caps fail-closed, sanitizes every line against control/markup
/// injection, validates 0..=2 Commander/Partner entries, builds normalized card keys,
/// and computes a deterministic digest via `ef_core::digest::fnv1a_64`.
///
/// # Errors
///
/// Returns [`DecklistImportBoundsError`] on cap violations or duplicate commanders.
pub fn prepare_universal_decklist_import(
    raw: &str,
    commander_lines: &[&str],
) -> Result<SanitizedDecklistEnvelope, DecklistImportBoundsError> {
    let raw_line_count = validate_raw_import_bounds(raw)?;
    let commander_keys = extract_commanders(commander_lines)?;

    let mut sanitized_lines = Vec::new();
    let mut normalized_card_keys = Vec::new();
    let mut digest_buf = String::new();

    for line in raw.lines() {
        let clean = sanitize_import_line(line);
        if clean.is_empty() {
            continue;
        }
        let key = normalize_card_key(&clean);
        digest_buf.push_str(&clean);
        digest_buf.push('\n');
        sanitized_lines.push(clean);
        if !key.is_empty() {
            normalized_card_keys.push(key);
        }
    }
    for cmd in &commander_keys {
        digest_buf.push_str("CMD:");
        digest_buf.push_str(cmd);
        digest_buf.push('\n');
    }

    Ok(SanitizedDecklistEnvelope {
        raw_byte_len: raw.len(),
        raw_line_count,
        sanitized_lines,
        commander_keys,
        normalized_card_keys,
        digest_u64: fnv1a_64(digest_buf.as_bytes()),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn kani_import_envelope_bounds_fail_closed() {
        let byte_len: usize = kani::any();
        let line_count: usize = kani::any();
        let res = validate_import_envelope_pure(byte_len, line_count);
        if byte_len > MAX_IMPORT_BYTES {
            assert!(matches!(
                res,
                Err(DecklistImportBoundsError::PayloadTooLarge { .. })
            ));
        } else if line_count > MAX_IMPORT_LINES {
            assert!(matches!(
                res,
                Err(DecklistImportBoundsError::TooManyLines { .. })
            ));
        } else {
            assert!(res.is_ok());
        }
    }

    #[kani::proof]
    fn kani_commander_count_and_sanitized_byte_guard() {
        let count: usize = kani::any();
        let res = validate_commander_count_pure(count);
        assert_eq!(res.is_ok(), count <= MAX_COMMANDERS);

        let b: u8 = kani::any();
        let allowed = is_allowed_import_byte(b);
        if b < 0x20 {
            assert_eq!(allowed, b == b'\t' || b == b'\n' || b == b'\r');
        } else if b == 0x7F || b >= 0x80 {
            assert!(!allowed);
        } else {
            assert!(allowed);
        }
    }
}
