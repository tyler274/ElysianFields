//! Symmetric `Commander` + `Main` + `Sideboard` deck diff conservation and
//! bounded, control-char/markup-sanitized Arena/Moxfield/Archidekt text export.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII. Reuses `crate::types::DeckSection` and `crate::fnv1a_64`.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::fnv1a_64;
use crate::types::DeckSection;

/// Hard maximum lines emitted by a formatted deck export.
pub const MAX_EXPORT_LINES: usize = 300;

/// Hard maximum ASCII byte length per formatted export line.
pub const MAX_EXPORT_LINE_BYTES: usize = 128;

/// Maximum copies allowed on a single export line, aligned with [`crate::codec::MAX_CARD_QUANTITY`]
/// so codec, diff, and plain-text export round-trips share one fail-closed ceiling (`250`).
pub const MAX_EXPORT_CARD_QTY: u16 = crate::codec::MAX_CARD_QUANTITY;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const DIFF_EXPORT_KANI_HARNESS_COUNT: usize = 2;

/// Pure symmetric diff conservation kernel shared with Kani proofs.
///
/// Returns `(added, removed)` such that `before + added == after + removed`.
#[must_use]
pub const fn diff_qty_conservation_pure(before: u64, after: u64) -> (u64, u64) {
    if after >= before {
        (after - before, 0)
    } else {
        (0, before - after)
    }
}

/// Pure export byte safety predicate shared with Kani proofs.
#[must_use]
pub const fn is_sanitized_export_safe_pure(byte: u8) -> bool {
    byte >= 0x20 && byte <= 0x7e && byte != b'<' && byte != b'>' && byte != b'"' && byte != b'\\'
}

pub(crate) fn sanitize_export_name_with_limit(raw: &str, max_name: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_name));
    let mut last_space = true;
    for ch in raw.chars() {
        if out.len() >= max_name {
            break;
        }
        if ch.is_ascii() && is_sanitized_export_safe_pure(ch as u8) {
            if ch == ' ' {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            } else {
                out.push(ch);
                last_space = false;
            }
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Sanitizes a card name for safe plain-text deck exports: strips control
/// bytes, non-ASCII, and markup delimiters (`<`, `>`, `"`, `\`), collapses
/// spaces, and caps length inside `MAX_EXPORT_LINE_BYTES - 16`.
#[must_use]
pub fn sanitize_export_card_name(raw: &str) -> String {
    sanitize_export_name_with_limit(raw, MAX_EXPORT_LINE_BYTES - 16)
}

/// Export format targets covered by bounded sanitization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckExportTarget {
    Arena,
    Moxfield,
    Archidekt,
}

impl DeckExportTarget {
    fn section_header(self, section: DeckSection) -> &'static str {
        match (self, section) {
            (Self::Arena, DeckSection::Commander) => "Commander",
            (Self::Arena, DeckSection::Main) => "Deck",
            (Self::Arena, DeckSection::Sideboard) => "Sideboard",
            (Self::Arena, DeckSection::Maybeboard) => "Maybeboard",
            (Self::Moxfield, DeckSection::Commander) => "COMMANDER:",
            (Self::Moxfield, DeckSection::Main) => "MAIN:",
            (Self::Moxfield, DeckSection::Sideboard) => "SIDEBOARD:",
            (Self::Moxfield, DeckSection::Maybeboard) => "MAYBEBOARD:",
            (Self::Archidekt, DeckSection::Commander) => "[Commander]",
            (Self::Archidekt, DeckSection::Main) => "[Mainboard]",
            (Self::Archidekt, DeckSection::Sideboard) => "[Sideboard]",
            (Self::Archidekt, DeckSection::Maybeboard) => "[Maybeboard]",
        }
    }
}

/// Minimal deck entry for symmetric diffing and bounded exports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimpleDeckEntry {
    pub section: DeckSection,
    pub card_name: String,
    pub quantity: u16,
}

/// Symmetric diff conservation summary across `Commander`, `Main`, and `Sideboard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymmetricDeckDiff {
    pub before_total: u64,
    pub after_total: u64,
    pub added_total: u64,
    pub removed_total: u64,
    pub commander_delta: i64,
    pub main_delta: i64,
    pub sideboard_delta: i64,
    pub conserved: bool,
    pub digest_hex: String,
}

/// Validation errors returned by symmetric diffing and bounded exports.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum DiffExportError {
    #[error("card quantity {qty} outside 1..={MAX_EXPORT_CARD_QTY}")]
    InvalidQuantity { qty: u16 },
    #[error("card name is empty after control/markup sanitization")]
    EmptyCardName,
    #[error("deck export line count {lines} exceeds ceiling {max}")]
    ExportLineCapExceeded { lines: usize, max: usize },
}

fn section_bucket(section: DeckSection) -> Option<usize> {
    match section {
        DeckSection::Commander => Some(0),
        DeckSection::Main => Some(1),
        DeckSection::Sideboard => Some(2),
        DeckSection::Maybeboard => None,
    }
}

fn coalesce_entries(
    entries: &[SimpleDeckEntry],
) -> Result<BTreeMap<(u8, String), u64>, DiffExportError> {
    let mut map: BTreeMap<(u8, String), u64> = BTreeMap::new();
    for entry in entries {
        let Some(bucket) = section_bucket(entry.section) else {
            continue;
        };
        if entry.quantity == 0 || entry.quantity > MAX_EXPORT_CARD_QTY {
            return Err(DiffExportError::InvalidQuantity {
                qty: entry.quantity,
            });
        }
        let clean = sanitize_export_card_name(&entry.card_name);
        if clean.is_empty() {
            return Err(DiffExportError::EmptyCardName);
        }
        let key = (bucket as u8, clean.to_ascii_lowercase());
        let slot = map.entry(key).or_insert(0);
        *slot = slot.saturating_add(u64::from(entry.quantity));
    }
    Ok(map)
}

/// Computes a symmetric, conserved diff across `Commander`, `Main`, and `Sideboard`.
///
/// # Errors
///
/// Returns [`DiffExportError`] on invalid quantities or empty sanitized card names.
pub fn compute_symmetric_deck_diff(
    before: &[SimpleDeckEntry],
    after: &[SimpleDeckEntry],
) -> Result<SymmetricDeckDiff, DiffExportError> {
    let map_b = coalesce_entries(before)?;
    let map_a = coalesce_entries(after)?;

    let mut all_keys = BTreeMap::new();
    for (k, &v) in &map_b {
        all_keys.insert(k.clone(), (v, 0_u64));
    }
    for (k, &v) in &map_a {
        let entry = all_keys.entry(k.clone()).or_insert((0_u64, 0_u64));
        entry.1 = v;
    }

    let mut before_total = 0_u64;
    let mut after_total = 0_u64;
    let mut added_total = 0_u64;
    let mut removed_total = 0_u64;
    let mut deltas = [0_i64; 3];
    let mut digest_buf = String::from("DECK-DIFF-V1|");

    for ((bucket, name), (qty_b, qty_a)) in all_keys {
        let (add, rem) = diff_qty_conservation_pure(qty_b, qty_a);
        before_total = before_total.saturating_add(qty_b);
        after_total = after_total.saturating_add(qty_a);
        added_total = added_total.saturating_add(add);
        removed_total = removed_total.saturating_add(rem);
        let d = i64::try_from(qty_a)
            .unwrap_or(i64::MAX)
            .saturating_sub(i64::try_from(qty_b).unwrap_or(i64::MAX));
        deltas[usize::from(bucket)] = deltas[usize::from(bucket)].saturating_add(d);
        if add != 0 || rem != 0 {
            let _ = write!(digest_buf, "{bucket}:{name}:+{add}:-{rem}|");
        }
    }

    let total_delta = deltas[0]
        .saturating_add(deltas[1])
        .saturating_add(deltas[2]);
    let expected_delta = i64::try_from(after_total)
        .unwrap_or(i64::MAX)
        .saturating_sub(i64::try_from(before_total).unwrap_or(i64::MAX));
    let conserved = before_total.saturating_add(added_total)
        == after_total.saturating_add(removed_total)
        && total_delta == expected_delta;

    let digest_hex = format!("{:016x}", fnv1a_64(digest_buf.as_bytes()));
    Ok(SymmetricDeckDiff {
        before_total,
        after_total,
        added_total,
        removed_total,
        commander_delta: deltas[0],
        main_delta: deltas[1],
        sideboard_delta: deltas[2],
        conserved,
        digest_hex,
    })
}

/// Formats sanitized, line-capped deck export text for Arena, Moxfield, or Archidekt.
///
/// # Errors
///
/// Returns [`DiffExportError`] on invalid quantities, empty sanitized names, or
/// when emitted lines exceed `max_lines.min(MAX_EXPORT_LINES)`.
pub fn format_bounded_deck_export(
    target: DeckExportTarget,
    entries: &[SimpleDeckEntry],
    max_lines: usize,
) -> Result<String, DiffExportError> {
    let cap = max_lines.min(MAX_EXPORT_LINES);
    let mut grouped: [Vec<(String, u16)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut non_maybe_entries = 0usize;

    for entry in entries {
        let Some(bucket) = section_bucket(entry.section) else {
            continue;
        };
        if non_maybe_entries > cap {
            return Err(DiffExportError::ExportLineCapExceeded {
                lines: non_maybe_entries.saturating_add(1),
                max: cap,
            });
        }
        if entry.quantity == 0 || entry.quantity > MAX_EXPORT_CARD_QTY {
            return Err(DiffExportError::InvalidQuantity {
                qty: entry.quantity,
            });
        }
        let clean = sanitize_export_card_name(&entry.card_name);
        if clean.is_empty() {
            return Err(DiffExportError::EmptyCardName);
        }
        grouped[bucket].push((clean, entry.quantity));
        non_maybe_entries = non_maybe_entries.saturating_add(1);
    }

    let sections = [
        DeckSection::Commander,
        DeckSection::Main,
        DeckSection::Sideboard,
    ];
    let mut lines: Vec<String> = Vec::new();
    for (bucket, section) in sections.into_iter().enumerate() {
        if grouped[bucket].is_empty() {
            continue;
        }
        grouped[bucket].sort_by(|a, b| a.0.cmp(&b.0));
        if lines.len() >= cap {
            return Err(DiffExportError::ExportLineCapExceeded {
                lines: lines.len().saturating_add(1),
                max: cap,
            });
        }
        lines.push(target.section_header(section).to_owned());
        for (name, qty) in &grouped[bucket] {
            if lines.len() >= cap {
                return Err(DiffExportError::ExportLineCapExceeded {
                    lines: lines.len().saturating_add(1),
                    max: cap,
                });
            }
            let line = format!("{qty} {name}");
            lines.push(line);
        }
    }

    Ok(lines.join("\n"))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// deck quantity diff satisfies conservation and strict symmetry.
    #[kani::proof]
    fn proof_symmetric_deck_diff_conservation() {
        let before: u32 = kani::any();
        let after: u32 = kani::any();
        let b = u64::from(before);
        let a = u64::from(after);
        let (add, rem) = diff_qty_conservation_pure(b, a);
        assert!(b + add == a + rem);
        let (swapped_add, swapped_rem) = diff_qty_conservation_pure(a, b);
        assert!(swapped_add == rem && swapped_rem == add);
    }

    /// Unconditional proof (zero assumption escapes):
    /// export sanitizer rejects control bytes, non-ASCII bytes, and markup chars.
    #[kani::proof]
    fn proof_export_sanitizer_blocks_controls_and_markup() {
        let b: u8 = kani::any();
        let ok = is_sanitized_export_safe_pure(b);
        if b < 0x20 || b >= 0x7f || matches!(b, b'<' | b'>' | b'"' | b'\\') {
            assert!(!ok);
        } else {
            assert!(ok);
        }
    }
}
