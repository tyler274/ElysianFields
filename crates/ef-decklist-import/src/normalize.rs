use crate::types::{DeckSection, ImportedDecklist};

/// Strips a leading UTF-8 BOM if present.
#[must_use]
pub fn strip_bom(input: &str) -> &str {
    input.strip_prefix('\u{feff}').unwrap_or(input)
}

/// Normalizes an MTG card name for deterministic matching across decklist formats.
///
/// Handles:
/// - Leading/trailing whitespace and UTF-8 BOM removal.
/// - Collapsing repeated ASCII/Unicode whitespace (including NBSP).
/// - Smart quotes/apostrophes (`\u{2019}`, `\u{2018}`, `\u{02bc}`, `\u{201c}`, `\u{201d}`) converted to ASCII.
/// - Common accented Latin characters and ligatures (`u-circumflex` -> `u`, `e-acute` -> `e`, `AE` -> `AE`, etc.).
/// - Split/DFC/adventure/modal slashes (`Front // Back`, `Front//Back`, `Front / Back`) normalized to `Front // Back`.
#[must_use]
pub fn normalize_card_name(raw: &str) -> String {
    let cleaned = strip_bom(raw).trim();
    if cleaned.is_empty() {
        return String::new();
    }

    // First fold Unicode punctuation/accents and collapse whitespace.
    let mut folded = String::with_capacity(cleaned.len());
    let mut prev_space = false;
    for ch in cleaned.chars() {
        if ch.is_whitespace() || ch == '\u{00a0}' || ch == '\u{200b}' {
            if !prev_space && !folded.is_empty() {
                folded.push(' ');
                prev_space = true;
            }
            continue;
        }
        prev_space = false;
        push_folded_char(&mut folded, ch);
    }
    let folded = folded.trim().to_string();

    // Normalize split/DFC separators: `//` (with any spacing) or ` / ` (with spaces).
    let normalized = if folded.contains("//") {
        folded
            .split("//")
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" // ")
    } else if folded.contains(" / ") {
        folded
            .split(" / ")
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" // ")
    } else {
        folded
    };

    normalized.trim().to_string()
}

/// Folds a single character into canonical ASCII where applicable.
fn push_folded_char(out: &mut String, ch: char) {
    match ch {
        '\u{2018}' | '\u{2019}' | '\u{201a}' | '\u{201b}' | '\u{02bc}' | '\u{00b4}' | '`' => {
            out.push('\'');
        }
        '\u{201c}' | '\u{201d}' | '\u{201e}' | '\u{201f}' => out.push('"'),
        '\u{2013}' | '\u{2014}' | '\u{2212}' => out.push('-'),
        '\u{00c0}' | '\u{00c1}' | '\u{00c2}' | '\u{00c3}' | '\u{00c4}' | '\u{00c5}'
        | '\u{0100}' | '\u{0102}' | '\u{0104}' => out.push('A'),
        '\u{00e0}' | '\u{00e1}' | '\u{00e2}' | '\u{00e3}' | '\u{00e4}' | '\u{00e5}'
        | '\u{0101}' | '\u{0103}' | '\u{0105}' => out.push('a'),
        '\u{00c6}' => out.push_str("AE"),
        '\u{00e6}' => out.push_str("ae"),
        '\u{00c7}' | '\u{0106}' | '\u{0108}' | '\u{010a}' | '\u{010c}' => out.push('C'),
        '\u{00e7}' | '\u{0107}' | '\u{0109}' | '\u{010b}' | '\u{010d}' => out.push('c'),
        '\u{00d0}' | '\u{010e}' | '\u{0110}' => out.push('D'),
        '\u{00f0}' | '\u{010f}' | '\u{0111}' => out.push('d'),
        '\u{00c8}' | '\u{00c9}' | '\u{00ca}' | '\u{00cb}' | '\u{0112}' | '\u{0114}'
        | '\u{0116}' | '\u{0118}' | '\u{011a}' => out.push('E'),
        '\u{00e8}' | '\u{00e9}' | '\u{00ea}' | '\u{00eb}' | '\u{0113}' | '\u{0115}'
        | '\u{0117}' | '\u{0119}' | '\u{011b}' => out.push('e'),
        '\u{00cc}' | '\u{00cd}' | '\u{00ce}' | '\u{00cf}' | '\u{0128}' | '\u{012a}'
        | '\u{012c}' | '\u{012e}' | '\u{0130}' => out.push('I'),
        '\u{00ec}' | '\u{00ed}' | '\u{00ee}' | '\u{00ef}' | '\u{0129}' | '\u{012b}'
        | '\u{012d}' | '\u{012f}' => out.push('i'),
        '\u{00d1}' | '\u{0143}' | '\u{0145}' | '\u{0147}' => out.push('N'),
        '\u{00f1}' | '\u{0144}' | '\u{0146}' | '\u{0148}' => out.push('n'),
        '\u{00d2}' | '\u{00d3}' | '\u{00d4}' | '\u{00d5}' | '\u{00d6}' | '\u{00d8}'
        | '\u{014c}' | '\u{014e}' | '\u{0150}' => out.push('O'),
        '\u{00f2}' | '\u{00f3}' | '\u{00f4}' | '\u{00f5}' | '\u{00f6}' | '\u{00f8}'
        | '\u{014d}' | '\u{014f}' | '\u{0151}' => out.push('o'),
        '\u{0152}' => out.push_str("OE"),
        '\u{0153}' => out.push_str("oe"),
        '\u{015a}' | '\u{015c}' | '\u{015e}' | '\u{0160}' => out.push('S'),
        '\u{015b}' | '\u{015d}' | '\u{015f}' | '\u{0161}' => out.push('s'),
        '\u{00df}' => out.push_str("ss"),
        '\u{00d9}' | '\u{00da}' | '\u{00db}' | '\u{00dc}' | '\u{0168}' | '\u{016a}'
        | '\u{016c}' | '\u{016e}' | '\u{0170}' | '\u{0172}' => {
            out.push('U');
        }
        '\u{00f9}' | '\u{00fa}' | '\u{00fb}' | '\u{00fc}' | '\u{0169}' | '\u{016b}'
        | '\u{016d}' | '\u{016f}' | '\u{0171}' | '\u{0173}' => {
            out.push('u');
        }
        '\u{00dd}' | '\u{0178}' | '\u{0176}' => out.push('Y'),
        '\u{00fd}' | '\u{00ff}' | '\u{0177}' => out.push('y'),
        '\u{0179}' | '\u{017b}' | '\u{017d}' => out.push('Z'),
        '\u{017a}' | '\u{017c}' | '\u{017e}' => out.push('z'),
        _ => out.push(ch),
    }
}

/// Canonical deterministic 64-bit FNV-1a digest over a decklist's normalized contents.
#[must_use]
pub fn fnv1a_deck_digest(deck: &ImportedDecklist) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let update = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    let update_str = |h: &mut u64, s: &str| {
        update(h, &(s.len() as u64).to_le_bytes());
        update(h, s.as_bytes());
    };

    if let Some(name) = &deck.deck_name {
        update(hash_ref(&mut hash), b"N");
        update_str(&mut hash, name);
    }

    for (tag, section) in [
        (b"CMD" as &[u8], DeckSection::Commander),
        (b"CMP", DeckSection::Companion),
        (b"MAN", DeckSection::Mainboard),
        (b"SDB", DeckSection::Sideboard),
        (b"MYB", DeckSection::Maybeboard),
    ] {
        update(&mut hash, tag);
        let entries = deck.section_entries(section);
        update(&mut hash, &(entries.len() as u64).to_le_bytes());
        for entry in entries {
            update(&mut hash, &entry.quantity.to_le_bytes());
            update_str(&mut hash, &entry.normalized_name);
            update_str(&mut hash, entry.set_code.as_deref().unwrap_or(""));
            update_str(&mut hash, entry.collector_number.as_deref().unwrap_or(""));
            update(&mut hash, &[u8::from(entry.foil), u8::from(entry.etched)]);
            update(&mut hash, &(entry.categories.len() as u64).to_le_bytes());
            for cat in &entry.categories {
                update_str(&mut hash, cat);
            }
        }
    }

    hash
}

#[inline]
const fn hash_ref(h: &mut u64) -> &mut u64 {
    h
}

/// Maps a category or zone label to a logical `DeckSection` if it names a deck zone.
#[must_use]
pub fn zone_from_label(label: &str) -> Option<DeckSection> {
    let lower = label.trim().to_ascii_lowercase();
    let base = lower.split('{').next().unwrap_or(&lower).trim();
    match base {
        "commander" | "commanders" | "cmdr" | "general" => Some(DeckSection::Commander),
        "companion" | "companions" => Some(DeckSection::Companion),
        "sideboard" | "side" | "sb" => Some(DeckSection::Sideboard),
        "maybeboard" | "maybe" | "considering" | "outside" => Some(DeckSection::Maybeboard),
        "main" | "mainboard" | "deck" => Some(DeckSection::Mainboard),
        _ => None,
    }
}
