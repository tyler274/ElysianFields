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
/// - Smart quotes/apostrophes (`’`, `‘`, `ʼ`, `“`, `”`) converted to ASCII.
/// - Common accented Latin characters and ligatures (`û` -> `u`, `é` -> `e`, `Æ` -> `AE`, etc.).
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
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => out.push('A'),
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => out.push('a'),
        'Æ' => out.push_str("AE"),
        'æ' => out.push_str("ae"),
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => out.push('C'),
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => out.push('c'),
        'Ð' | 'Ď' | 'Đ' => out.push('D'),
        'ð' | 'ď' | 'đ' => out.push('d'),
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => out.push('E'),
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => out.push('e'),
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Ĭ' | 'Į' | 'İ' => out.push('I'),
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => out.push('i'),
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => out.push('N'),
        'ñ' | 'ń' | 'ņ' | 'ň' => out.push('n'),
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ŏ' | 'Ő' => out.push('O'),
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => out.push('o'),
        'Œ' => out.push_str("OE"),
        'œ' => out.push_str("oe"),
        'Ś' | 'Ŝ' | 'Ş' | 'Š' => out.push('S'),
        'ś' | 'ŝ' | 'ş' | 'š' => out.push('s'),
        'ß' => out.push_str("ss"),
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ŭ' | 'Ů' | 'Ű' | 'Ų' => {
            out.push('U');
        }
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => {
            out.push('u');
        }
        'Ý' | 'Ÿ' | 'Ŷ' => out.push('Y'),
        'ý' | 'ÿ' | 'ŷ' => out.push('y'),
        'Ź' | 'Ż' | 'Ž' => out.push('Z'),
        'ź' | 'ż' | 'ž' => out.push('z'),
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
