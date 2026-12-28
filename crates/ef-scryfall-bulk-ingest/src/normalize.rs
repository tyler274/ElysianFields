//! Name folding, mana/color parsing, commander trait classification, and Levenshtein distance.

use std::collections::BTreeMap;

use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};
use serde_json::Value;

use ef_mtg_deckbuilder::Rarity;

use crate::types::{CardFaceRecord, CardTraitBits};

/// Converts text to clean, readable ASCII for Bevy UI display while preserving
/// original letter casing (Latin ligatures and diacritics transliterate instead
/// of degrading to `?`, and typographic punctuation normalizes via
/// `ef_format_ruleset_engine::ascii_safe_display_text`).
#[must_use]
pub fn ascii_display_text(raw: &str) -> std::borrow::Cow<'_, str> {
    if raw
        .bytes()
        .all(|b| b.is_ascii() && (matches!(b, b'\n' | b'\t') || !b.is_ascii_control()))
    {
        return std::borrow::Cow::Borrowed(raw);
    }
    let mut transliterated = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if (ch.is_control() && !matches!(ch, '\n' | '\t'))
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        }
        if ch.is_ascii() {
            transliterated.push(ch);
            continue;
        }
        match ch {
            '\u{00C6}' => transliterated.push_str("Ae"),
            '\u{00E6}' => transliterated.push_str("ae"),
            '\u{0152}' => transliterated.push_str("Oe"),
            '\u{0153}' => transliterated.push_str("oe"),
            '\u{00DF}' => transliterated.push_str("ss"),
            '\u{00C0}'..='\u{00C5}' | '\u{0100}' | '\u{0102}' | '\u{0104}' => {
                transliterated.push('A');
            }
            '\u{00E0}'..='\u{00E5}' | '\u{0101}' | '\u{0103}' | '\u{0105}' => {
                transliterated.push('a');
            }
            '\u{00C7}' | '\u{0106}' | '\u{010C}' => transliterated.push('C'),
            '\u{00E7}' | '\u{0107}' | '\u{010D}' => transliterated.push('c'),
            '\u{010E}' | '\u{0110}' => transliterated.push('D'),
            '\u{010F}' | '\u{0111}' => transliterated.push('d'),
            '\u{00C8}'..='\u{00CB}' | '\u{0112}' | '\u{0116}' | '\u{0118}' | '\u{011A}' => {
                transliterated.push('E');
            }
            '\u{00E8}'..='\u{00EB}' | '\u{0113}' | '\u{0117}' | '\u{0119}' | '\u{011B}' => {
                transliterated.push('e');
            }
            '\u{00CC}'..='\u{00CF}' | '\u{012A}' | '\u{012E}' => transliterated.push('I'),
            '\u{00EC}'..='\u{00EF}' | '\u{012B}' | '\u{012F}' => transliterated.push('i'),
            '\u{0141}' => transliterated.push('L'),
            '\u{0142}' => transliterated.push('l'),
            '\u{00D1}' | '\u{0143}' | '\u{0147}' => transliterated.push('N'),
            '\u{00F1}' | '\u{0144}' | '\u{0148}' => transliterated.push('n'),
            '\u{00D2}'..='\u{00D6}' | '\u{00D8}' | '\u{014C}' | '\u{0150}' => {
                transliterated.push('O');
            }
            '\u{00F2}'..='\u{00F6}' | '\u{00F8}' | '\u{014D}' | '\u{0151}' => {
                transliterated.push('o');
            }
            '\u{0154}' | '\u{0158}' => transliterated.push('R'),
            '\u{0155}' | '\u{0159}' => transliterated.push('r'),
            '\u{015A}' | '\u{015E}' | '\u{0160}' => transliterated.push('S'),
            '\u{015B}' | '\u{015F}' | '\u{0161}' => transliterated.push('s'),
            '\u{0164}' | '\u{0162}' => transliterated.push('T'),
            '\u{0165}' | '\u{0163}' => transliterated.push('t'),
            '\u{00D9}'..='\u{00DC}' | '\u{016A}' | '\u{016E}' | '\u{0170}' | '\u{0172}' => {
                transliterated.push('U');
            }
            '\u{00F9}'..='\u{00FC}' | '\u{016B}' | '\u{016F}' | '\u{0171}' | '\u{0173}' => {
                transliterated.push('u');
            }
            '\u{00DD}' | '\u{0178}' => transliterated.push('Y'),
            '\u{00FD}' | '\u{00FF}' => transliterated.push('y'),
            '\u{0179}' | '\u{017B}' | '\u{017D}' => transliterated.push('Z'),
            '\u{017A}' | '\u{017C}' | '\u{017E}' => transliterated.push('z'),
            '\u{2605}' | '\u{2606}' => transliterated.push('*'),
            other => transliterated.push(other),
        }
    }
    std::borrow::Cow::Owned(
        ef_format_ruleset_engine::ascii_safe_display_text(&transliterated).into_owned(),
    )
}

/// Folds a card name into a canonical ASCII lowercase lookup key.
///
/// Normalizes Unicode accents/diacritics, ligatures (`ae`, `oe`, `ss`),
/// smart quotes/apostrophes, dashes, and repeated whitespace.
#[must_use]
pub fn fold_card_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut pending_space = false;

    for ch in raw.trim().chars() {
        if ch.is_control()
            || matches!(
                ch,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{180E}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        {
            continue;
        }
        if ch.is_whitespace() {
            if !out.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if pending_space {
            out.push(' ');
            pending_space = false;
        }
        match ch {
            '\u{00C6}' | '\u{00E6}' => out.push_str("ae"),
            '\u{0152}' | '\u{0153}' => out.push_str("oe"),
            '\u{00DF}' => out.push_str("ss"),
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{02BC}' | '`' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2013}' | '\u{2014}' | '\u{2212}' => out.push('-'),
            c => out.push(fold_char_ascii(c)),
        }
    }

    out
}

fn fold_char_ascii(ch: char) -> char {
    if ch.is_ascii() {
        return ch.to_ascii_lowercase();
    }
    match ch {
        '\u{00C0}'..='\u{00C5}'
        | '\u{00E0}'..='\u{00E5}'
        | '\u{0100}'
        | '\u{0101}'
        | '\u{0102}'
        | '\u{0103}'
        | '\u{0104}'
        | '\u{0105}' => 'a',
        '\u{00C7}' | '\u{00E7}' | '\u{0106}' | '\u{0107}' | '\u{010C}' | '\u{010D}' => 'c',
        '\u{010E}' | '\u{010F}' | '\u{0110}' | '\u{0111}' => 'd',
        '\u{00C8}'..='\u{00CB}'
        | '\u{00E8}'..='\u{00EB}'
        | '\u{0112}'
        | '\u{0113}'
        | '\u{0116}'
        | '\u{0117}'
        | '\u{0118}'
        | '\u{0119}'
        | '\u{011A}'
        | '\u{011B}' => 'e',
        '\u{00CC}'..='\u{00CF}'
        | '\u{00EC}'..='\u{00EF}'
        | '\u{012A}'
        | '\u{012B}'
        | '\u{012E}'
        | '\u{012F}' => 'i',
        '\u{0141}' | '\u{0142}' => 'l',
        '\u{00D1}' | '\u{00F1}' | '\u{0143}' | '\u{0144}' | '\u{0147}' | '\u{0148}' => 'n',
        '\u{00D2}'..='\u{00D6}'
        | '\u{00D8}'
        | '\u{00F2}'..='\u{00F6}'
        | '\u{00F8}'
        | '\u{014C}'
        | '\u{014D}'
        | '\u{0150}'
        | '\u{0151}' => 'o',
        '\u{0154}' | '\u{0155}' | '\u{0158}' | '\u{0159}' => 'r',
        '\u{015A}' | '\u{015B}' | '\u{015E}' | '\u{015F}' | '\u{0160}' | '\u{0161}' => 's',
        '\u{0164}' | '\u{0165}' | '\u{0162}' | '\u{0163}' => 't',
        '\u{00D9}'..='\u{00DC}'
        | '\u{00F9}'..='\u{00FC}'
        | '\u{016A}'
        | '\u{016B}'
        | '\u{016E}'
        | '\u{016F}'
        | '\u{0170}'
        | '\u{0171}'
        | '\u{0172}'
        | '\u{0173}' => 'u',
        '\u{00DD}' | '\u{0178}' | '\u{00FD}' | '\u{00FF}' => 'y',
        '\u{0179}' | '\u{017A}' | '\u{017B}' | '\u{017C}' | '\u{017D}' | '\u{017E}' => 'z',
        other => other,
    }
}

/// Generates a deterministic slug identifier from a canonical card name.
#[must_use]
pub fn slugify_card_id(name: &str) -> String {
    let folded = fold_card_name(name);
    let mut slug = String::with_capacity(folded.len() + 4);
    slug.push_str("card-");
    let mut prev_dash = true;
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') && slug.len() > 5 {
        slug.pop();
    }
    slug
}

/// Parses a single color letter (`W`, `U`, `B`, `R`, `G`).
#[must_use]
pub fn parse_color_letter(raw: &str) -> Option<Color> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "W" => Some(Color::White),
        "U" => Some(Color::Blue),
        "B" => Some(Color::Black),
        "R" => Some(Color::Red),
        "G" => Some(Color::Green),
        _ => None,
    }
}

/// Parses a JSON array of single-letter color strings into a [`ColorIdentity`] bitmask.
#[must_use]
pub fn parse_color_identity_value(value: Option<&Value>) -> ColorIdentity {
    let Some(items) = value.and_then(Value::as_array) else {
        return ColorIdentity::EMPTY;
    };
    let mut mask = ColorIdentity::EMPTY;
    for item in items {
        if let Some(code) = item.as_str().and_then(parse_color_letter) {
            mask = mask.union(ColorIdentity::from_color(code));
        }
    }
    mask
}

/// Converts a JSON numeric `cmc` / `manaValue` into integer half-mana units (`mana_value_x2`).
#[must_use]
pub fn parse_mana_value_x2(value: Option<&Value>) -> u32 {
    let Some(num) = value.and_then(Value::as_f64) else {
        return 0;
    };
    if !num.is_finite() || num <= 0.0 {
        return 0;
    }
    let scaled = (num * 2.0).round();
    if scaled >= u32::MAX as f64 {
        u32::MAX
    } else {
        scaled as u32
    }
}

/// Parses a Scryfall or MTGJSON rarity string, defaulting unknown rarities to [`Rarity::Rare`]
/// so format rarity gates fail closed.
#[must_use]
pub fn parse_rarity(raw: Option<&str>) -> Rarity {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("common") => Rarity::Common,
        Some("uncommon") => Rarity::Uncommon,
        Some("rare") => Rarity::Rare,
        Some("mythic" | "mythic rare" | "special" | "bonus") => Rarity::Mythic,
        _ => Rarity::Rare,
    }
}

/// Counts colored mana pips appearing inside `{...}` symbols of a mana cost string.
#[must_use]
pub fn parse_mana_pips(mana_cost: &str) -> BTreeMap<Color, u32> {
    let mut pips = BTreeMap::new();
    let mut rest = mana_cost;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let symbol = &after[..close];
        for part in symbol.split('/') {
            if let Some(color) = parse_color_letter(part) {
                let entry = pips.entry(color).or_insert(0u32);
                *entry = entry.saturating_add(1);
            }
        }
        rest = &after[close + 1..];
    }
    pips
}

/// Computes `(CommanderLegality, CardTraitBits)` from a card's front/full type line, text, and keywords.
#[must_use]
pub fn derive_commander_and_traits(
    type_line: &str,
    oracle_text: &str,
    keywords: &[String],
    faces: &[CardFaceRecord],
    reserved: bool,
) -> (CommanderLegality, CardTraitBits) {
    let primary_type = faces
        .first()
        .map(|f| f.type_line.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(type_line);
    let primary_lower = primary_type.to_ascii_lowercase();
    let full_type_lower = type_line.to_ascii_lowercase();
    let oracle_lower = oracle_text.to_ascii_lowercase();

    let is_legendary = primary_lower.contains("legendary");
    let is_creature = primary_lower.contains("creature");
    let is_land = full_type_lower.contains("land");
    let is_basic_land =
        primary_lower.contains("basic land") || full_type_lower.contains("basic land");
    let is_background = is_legendary
        && primary_lower.contains("enchantment")
        && primary_lower.contains("background");

    let has_keyword = |needle: &str| {
        keywords
            .iter()
            .any(|kw| kw.trim().eq_ignore_ascii_case(needle))
    };

    let is_companion = has_keyword("companion")
        || oracle_lower.contains("companion \u{2014}")
        || oracle_lower.contains("companion -");

    let has_partner_line = has_keyword("partner")
        || has_keyword("partner with")
        || has_keyword("friends forever")
        || has_keyword("choose a background")
        || has_keyword("doctor's companion")
        || oracle_lower.lines().any(|line| {
            let trimmed = line.trim();
            trimmed == "partner"
                || trimmed.starts_with("partner (")
                || trimmed.starts_with("partner with ")
                || trimmed.starts_with("friends forever")
                || trimmed.starts_with("choose a background")
                || trimmed.starts_with("doctor's companion")
        });

    let explicit_commander_text = oracle_lower.contains("can be your commander");
    let can_be_commander =
        (is_legendary && is_creature) || explicit_commander_text || is_background;

    let commander_legality = if is_background {
        CommanderLegality::MultiSlot
    } else if can_be_commander && has_partner_line {
        CommanderLegality::Partner
    } else if can_be_commander {
        CommanderLegality::Single
    } else {
        CommanderLegality::NotEligible
    };

    let mut traits = CardTraitBits::default();
    traits.set(CardTraitBits::LEGENDARY, is_legendary);
    traits.set(CardTraitBits::LAND, is_land);
    traits.set(CardTraitBits::BASIC_LAND, is_basic_land);
    traits.set(CardTraitBits::CAN_BE_COMMANDER, can_be_commander);
    traits.set(CardTraitBits::PARTNER, has_partner_line);
    traits.set(CardTraitBits::BACKGROUND, is_background);
    traits.set(CardTraitBits::COMPANION, is_companion);
    traits.set(CardTraitBits::RESERVED, reserved);

    (commander_legality, traits)
}

/// Computes the Unicode character-level Levenshtein edit distance between `a` and `b`.
#[must_use]
pub fn levenshtein_distance(a: &str, b: &str) -> usize {
    if a == b {
        return 0;
    }
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    if a_chars.is_empty() {
        return b_chars.len();
    }
    if b_chars.is_empty() {
        return a_chars.len();
    }

    let mut prev: Vec<usize> = (0..=b_chars.len()).collect();
    let mut curr: Vec<usize> = vec![0; b_chars.len() + 1];

    for (i, &ca) in a_chars.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &cb) in b_chars.iter().enumerate() {
            let cost = usize::from(ca != cb);
            let del = prev[j + 1] + 1;
            let ins = curr[j] + 1;
            let sub = prev[j] + cost;
            curr[j + 1] = del.min(ins).min(sub);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    prev[b_chars.len()]
}
