use crate::normalize::normalize_card_name;
use crate::types::{DeckEntry, DeckSection};

/// Result of parsing a single text decklist line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLine {
    pub entry: DeckEntry,
    /// Optional zone override triggered by inline markers (`*CMDR*`, `SB:`, `[Commander{top}]`, etc.).
    pub section_override: Option<DeckSection>,
}

/// Parses a leading quantity like `1 `, `4x `, `12X `.
/// Returns `(quantity, remaining_line)`.
#[must_use]
pub fn parse_quantity_prefix(line: &str) -> Option<(u32, &str)> {
    let trimmed = line.trim_start();
    let bytes = trimmed.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let qty_str = &trimmed[..i];
    let after = &trimmed[i..];
    let rest = if let Some(stripped) = after.strip_prefix('x').or_else(|| after.strip_prefix('X')) {
        if !stripped.starts_with(char::is_whitespace) {
            return None;
        }
        stripped.trim_start()
    } else if after.starts_with(char::is_whitespace) {
        after.trim_start()
    } else {
        return None;
    };

    let qty = qty_str.parse::<u32>().ok()?;
    if qty == 0 || rest.is_empty() {
        return None;
    }
    Some((qty, rest))
}

/// Extracts and removes Archidekt color tags like `^Have,#37d67a^`.
#[must_use]
pub fn strip_caret_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('^') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('^') {
            rest = &after[end + 1..];
        } else {
            out.push('^');
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    out
}

/// Extracts trailing `#tag` / `#!tag` tokens (outside brackets/carets).
/// Returns `(remaining_text, tags)`.
#[must_use]
pub fn extract_hash_tags(input: &str) -> (String, Vec<String>) {
    let mut tags = Vec::new();
    let mut kept = Vec::new();
    for tok in input.split_whitespace() {
        if let Some(tag_raw) = tok.strip_prefix('#') {
            let tag = tag_raw.trim_start_matches('!').trim_end_matches(',');
            if !tag.is_empty() {
                tags.push(tag.to_string());
                continue;
            }
        }
        kept.push(tok);
    }
    (kept.join(" "), tags)
}

/// Extracts inline `[Category{top}]` or `[Cat1,Cat2]` blocks (excluding 2-5 uppercase set codes).
/// Returns `(remaining_text, categories)`.
#[must_use]
pub fn extract_category_brackets(input: &str) -> (String, Vec<String>) {
    let mut out = String::with_capacity(input.len());
    let mut categories = Vec::new();
    let mut rest = input;
    while let Some(open) = rest.find('[') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        if let Some(close) = after.find(']') {
            let inner = after[..close].trim();
            if !inner.is_empty() && !is_set_code_token(inner) {
                for raw_cat in inner.split(',') {
                    let clean = raw_cat.split('{').next().unwrap_or(raw_cat).trim();
                    if !clean.is_empty() {
                        categories.push(clean.to_string());
                    }
                }
            } else {
                out.push('[');
                out.push_str(inner);
                out.push(']');
            }
            rest = &after[close + 1..];
        } else {
            out.push('[');
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    (out, categories)
}

/// Checks if a bracket token looks like an MTG set code (e.g. `C21`, `2XM`, `MH3`, `PLST`).
#[must_use]
pub fn is_set_code_token(token: &str) -> bool {
    (2..=5).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

/// Strips inline foil/etched/commander markers (`*F*`, `*E*`, `*CMDR*`, `*C*`).
/// Returns `(cleaned_line, foil, etched, is_commander)`.
#[must_use]
pub fn strip_star_markers(input: &str) -> (String, bool, bool, bool) {
    let mut foil = false;
    let mut etched = false;
    let mut is_cmdr = false;
    let mut kept = Vec::new();

    for tok in input.split_whitespace() {
        let upper = tok.to_ascii_uppercase();
        match upper.as_str() {
            "*F*" | "*FOIL*" => foil = true,
            "*E*" | "*ETCHED*" => etched = true,
            "*FE*" | "*EF*" => {
                foil = true;
                etched = true;
            }
            "*CMDR*" | "*COMMANDER*" | "*C*" => is_cmdr = true,
            _ => kept.push(tok),
        }
    }

    (kept.join(" "), foil, etched, is_cmdr)
}

/// Extracts trailing `(SET) 123` or `(SET)` or `[SET]` from a card string.
/// Returns `(card_name, set_code, collector_number)`.
#[must_use]
pub fn extract_set_and_collector(input: &str) -> (String, Option<String>, Option<String>) {
    let trimmed = input.trim();

    // Try `(SET) 123` or `(SET)` first.
    if let Some(open) = trimmed.rfind('(') {
        let after = &trimmed[open + 1..];
        if let Some(close) = after.find(')') {
            let set_candidate = after[..close].trim();
            let trailing = after[close + 1..].trim();
            let valid_set = (2..=6).contains(&set_candidate.len())
                && set_candidate
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-');
            let trailing_ok = trailing.is_empty() || looks_like_collector_number(trailing);
            if valid_set && trailing_ok {
                let name = trimmed[..open].trim().to_string();
                let collector = if trailing.is_empty() {
                    None
                } else {
                    Some(trailing.to_string())
                };
                if !name.is_empty() {
                    return (name, Some(set_candidate.to_ascii_uppercase()), collector);
                }
            }
        }
    }

    // Try leading Apprentice/MWS `[SET] Card Name` (e.g. `1 [2XM] Sol Ring`).
    if let Some(after_open) = trimmed.strip_prefix('[')
        && let Some(close) = after_open.find(']')
    {
        let inner = after_open[..close].trim();
        let trailing = after_open[close + 1..].trim();
        if is_set_code_token(inner) && !trailing.is_empty() {
            return (trailing.to_string(), Some(inner.to_ascii_uppercase()), None);
        }
    }

    // Try TappedOut/MWS `[SET]` inside or at end of card name (e.g. `1 Sol Ring [C21]`).
    if let Some(open) = trimmed.rfind('[') {
        let after = &trimmed[open + 1..];
        if let Some(close) = after.find(']') {
            let inner = after[..close].trim();
            let trailing = after[close + 1..].trim();
            if is_set_code_token(inner)
                && (trailing.is_empty() || looks_like_collector_number(trailing))
            {
                let name = trimmed[..open].trim().to_string();
                let collector = if trailing.is_empty() {
                    None
                } else {
                    Some(trailing.to_string())
                };
                if !name.is_empty() {
                    return (name, Some(inner.to_ascii_uppercase()), collector);
                }
            }
        }
    }

    (trimmed.to_string(), None, None)
}

fn looks_like_collector_number(s: &str) -> bool {
    !s.contains(' ')
        && s.len() <= 16
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '★' || c == 's' || c == 'p')
        && s.bytes().any(|b| b.is_ascii_digit())
}

/// Parses a general text card line supporting quantities, `SB:`, `*F*`/`*E*`/`*CMDR*`,
/// `#tags`, `[Categories]`, `^Color,#hex^`, `(SET) 123`, and `[SET]`.
#[must_use]
pub fn parse_rich_card_line(raw_line: &str, line_number: usize) -> Option<ParsedLine> {
    let mut line = raw_line.trim();
    if line.is_empty() || line.starts_with("//") {
        return None;
    }

    let mut section_override = None;
    if let Some(after_sb) = line
        .strip_prefix("SB:")
        .or_else(|| line.strip_prefix("sb:"))
        .or_else(|| line.strip_prefix("Sb:"))
    {
        section_override = Some(DeckSection::Sideboard);
        line = after_sb.trim();
    }

    let (quantity, after_qty) = parse_quantity_prefix(line)?;
    let no_carets = strip_caret_tags(after_qty);
    let (no_hash, hash_tags) = extract_hash_tags(&no_carets);
    let (no_cats, bracket_cats) = extract_category_brackets(&no_hash);
    let (no_stars, foil, etched, is_cmdr) = strip_star_markers(&no_cats);
    let (name_part, set_code, collector_number) = extract_set_and_collector(&no_stars);

    let raw_name = name_part.trim().to_string();
    if raw_name.is_empty() {
        return None;
    }
    let normalized_name = normalize_card_name(&raw_name);

    let mut categories = Vec::new();
    for cat in bracket_cats.into_iter().chain(hash_tags) {
        if let Some(zone) = crate::normalize::zone_from_label(&cat) {
            if section_override.is_none() {
                section_override = Some(zone);
            }
            // Keep non-zone categories; don't duplicate bare zone tags.
            if matches!(
                zone,
                DeckSection::Commander
                    | DeckSection::Companion
                    | DeckSection::Sideboard
                    | DeckSection::Maybeboard
            ) {
                continue;
            }
        }
        if !categories
            .iter()
            .any(|c: &String| c.eq_ignore_ascii_case(&cat))
        {
            categories.push(cat);
        }
    }
    if is_cmdr {
        section_override = Some(DeckSection::Commander);
    }

    Some(ParsedLine {
        entry: DeckEntry {
            quantity,
            raw_name,
            normalized_name,
            set_code,
            collector_number,
            foil,
            etched,
            categories,
            line_number: Some(line_number),
        },
        section_override,
    })
}

/// Checks if a standalone header represents an EDHREC category with card count, e.g. `Creatures (28)`.
#[must_use]
pub fn parse_edhrec_category_header(line: &str) -> Option<String> {
    let trimmed = line.trim();
    let open = trimmed.rfind('(')?;
    let stripped = trimmed.strip_suffix(')')?;
    let count_str = stripped[open + 1..].trim();
    if count_str.is_empty() || !count_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let title = trimmed[..open].trim();
    if title.is_empty() || parse_quantity_prefix(title).is_some() {
        return None;
    }
    if title
        .chars()
        .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '-' || c == '/')
    {
        Some(title.to_string())
    } else {
        None
    }
}

/// Deduplicates and pushes a category onto an entry if absent.
pub fn push_category_unique(entry: &mut DeckEntry, category: &str) {
    let clean = category.trim();
    if !clean.is_empty()
        && !entry
            .categories
            .iter()
            .any(|c| c.eq_ignore_ascii_case(clean))
    {
        entry.categories.push(clean.to_string());
    }
}
