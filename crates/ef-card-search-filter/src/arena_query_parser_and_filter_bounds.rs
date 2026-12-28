//! Bounded MTG Arena / Scryfall-style query parser and Commander color-identity
//! subset filter guards.
//!
//! Supports `c:`, `id<=`, `mv<=`, `t:`, `o:`, `r:`, and `f:commander` clauses with
//! strict byte-length, clause-count, value-length, and mana-value caps.
//! Pure integer math, zero `unsafe`, zero unordered maps, zero wall-clock APIs,
//! zero PRNG, zero floats, `wasm32`-clean, and 100% pure ASCII.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::query_bounds_and_ci_soundness::{
    MAX_QUERY_BYTES, QueryBoundsError, WUBRG_MASK_ALL, card_matches_commander_ci_checked,
    compute_sorted_result_digest_hex, is_valid_ci_mask, parse_wubrg_ci_mask, validate_query_bounds,
};
use crate::types::{Rarity, SearchCard};

/// Maximum number of clauses permitted in a single Arena/Scryfall query.
pub const MAX_ARENA_QUERY_CLAUSES: usize = 16;

/// Maximum byte length permitted for any single clause value.
pub const MAX_ARENA_CLAUSE_VALUE_BYTES: usize = 64;

/// Maximum mana value accepted by an `mv<=N` clause.
pub const MAX_MANA_VALUE_FILTER: u32 = 99;

/// Pure scalar check enforcing exact Arena query byte, clause, and value-length bounds.
#[must_use]
pub const fn check_arena_query_caps_pure(
    byte_len: usize,
    clause_count: usize,
    max_value_len: usize,
) -> bool {
    byte_len <= MAX_QUERY_BYTES
        && clause_count <= MAX_ARENA_QUERY_CLAUSES
        && max_value_len <= MAX_ARENA_CLAUSE_VALUE_BYTES
}

/// Pure scalar filter predicate combining checked 5-bit WUBRG color-identity subset
/// matching with an optional mana-value ceiling (`mv<=N`).
///
/// Returns `Err(bad_mask)` when either mask contains reserved bits outside `0..=0x1F`.
pub const fn check_ci_and_mv_pure(
    allowed_ci_mask: u8,
    card_ci_mask: u8,
    max_mv: Option<u32>,
    card_mv: u32,
) -> Result<bool, u8> {
    match card_matches_commander_ci_checked(allowed_ci_mask, card_ci_mask) {
        Err(bad) => Err(bad),
        Ok(false) => Ok(false),
        Ok(true) => match max_mv {
            Some(cap) => Ok(card_mv <= cap),
            None => Ok(true),
        },
    }
}

/// Color filter parsed from a `c:` clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ArenaColorFilter {
    /// Card must contain every color bit in `mask` (or be colorless when `mask == 0`).
    Mask(u8),
    /// Card must have two or more colors (`c:m` / `c:multicolor`).
    Multicolor,
}

/// Supported Arena/Scryfall query clause variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "clause", content = "value", rename_all = "snake_case")]
pub enum ArenaQueryClause {
    Color(ArenaColorFilter),
    ColorIdentityMax(u8),
    ManaValueMax(u32),
    TypeContains(String),
    OracleContains(String),
    Rarity(Rarity),
    FormatCommander,
}

/// Parsed and bounds-checked Arena/Scryfall query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaQuery {
    pub clauses: Vec<ArenaQueryClause>,
    pub byte_len: usize,
    pub max_value_len: usize,
    pub commander_format: bool,
    pub color_identity_cap: Option<u8>,
    pub mana_value_cap: Option<u32>,
}

/// Deterministic summary produced by [`evaluate_arena_query`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaFilterResult {
    pub clause_count: usize,
    pub matched_card_ids: Vec<String>,
    pub result_digest_hex: String,
}

/// Typed errors emitted by the bounded Arena/Scryfall query parser and filter.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArenaQueryError {
    #[error("query violated structural bounds: {0}")]
    Bounds(#[from] QueryBoundsError),
    #[error("query contains too many clauses ({count} > {max})")]
    TooManyClauses { count: usize, max: usize },
    #[error("clause value exceeds maximum length ({len} > {max} bytes)")]
    ClauseValueTooLong { len: usize, max: usize },
    #[error("clause `{clause}` is missing an operator (`:` or `<=`)")]
    MissingOperator { clause: String },
    #[error("clause value is empty for operator `{operator}`")]
    EmptyClauseValue { operator: String },
    #[error("unsupported query operator `{operator}`")]
    UnsupportedOperator { operator: String },
    #[error("invalid color specification `{value}`")]
    InvalidColorValue { value: String },
    #[error("invalid color-identity specification `{value}`")]
    InvalidColorIdentityValue { value: String },
    #[error("invalid mana value `{value}`")]
    InvalidManaValue { value: String },
    #[error("mana value {value} exceeds maximum cap {max}")]
    ManaValueTooLarge { value: u32, max: u32 },
    #[error("invalid rarity value `{value}`")]
    InvalidRarityValue { value: String },
    #[error("unsupported format `{value}` (only `commander` is supported)")]
    UnsupportedFormat { value: String },
    #[error("invalid 5-bit WUBRG color-identity mask `0x{mask:02x}`")]
    InvalidColorIdentityMask { mask: u8 },
    #[error("non-ASCII character rejected in query clause")]
    NonAsciiInput,
    #[error("control character rejected in query clause")]
    ControlCharInput,
    #[error("unterminated quoted value in query")]
    UnterminatedQuote,
}

/// Splits a raw query into whitespace-separated clauses while preserving quoted segments.
fn split_clauses(input: &str) -> Result<Vec<&str>, ArenaQueryError> {
    let bytes = input.as_bytes();
    let mut clauses = Vec::new();
    let mut i = 0usize;
    let len = bytes.len();

    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }

        let start = i;
        let mut in_quote = false;
        while i < len {
            let b = bytes[i];
            if in_quote {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_quote = false;
                }
                i += 1;
            } else if b == b'"' {
                in_quote = true;
                i += 1;
            } else if b.is_ascii_whitespace() {
                break;
            } else {
                i += 1;
            }
        }

        if in_quote {
            return Err(ArenaQueryError::UnterminatedQuote);
        }

        clauses.push(&input[start..i]);
        if clauses.len() > MAX_ARENA_QUERY_CLAUSES {
            return Err(ArenaQueryError::TooManyClauses {
                count: clauses.len(),
                max: MAX_ARENA_QUERY_CLAUSES,
            });
        }
    }

    Ok(clauses)
}

/// Strips a single outer pair of ASCII double quotes when present and unescapes `\"` / `\\`.
fn unquote_value(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Splits a raw clause token into `(operator, is_le, raw_value)` for the earliest
/// `<=` or `:` operator occurring outside quotes.
fn split_clause_op(token: &str) -> Result<(&str, bool, &str), ArenaQueryError> {
    let bytes = token.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' {
            break;
        }
        if b == b':' {
            return Ok((&token[..i], false, &token[i + 1..]));
        }
        if b == b'<' && bytes.get(i + 1) == Some(&b'=') {
            return Ok((&token[..i], true, &token[i + 2..]));
        }
    }
    Err(ArenaQueryError::MissingOperator {
        clause: token.to_owned(),
    })
}

/// Parses an MTG Arena / Scryfall-style query string into a bounds-checked [`ArenaQuery`].
///
/// Supported clauses:
/// - `c:<wubrg|c|m|multicolor>`
/// - `id<=<wubrg|c>`
/// - `mv<=<0..=99>`
/// - `t:<substring>` (supports `"quoted phrases"`)
/// - `o:<substring>` (supports `"quoted phrases"`)
/// - `r:<c|common|u|uncommon|r|rare|m|mythic>`
/// - `f:commander`
pub fn parse_arena_query(raw_query: &str) -> Result<ArenaQuery, ArenaQueryError> {
    let bounds = validate_query_bounds(raw_query)?;
    if !raw_query.is_ascii() {
        return Err(ArenaQueryError::NonAsciiInput);
    }
    if raw_query
        .bytes()
        .any(|b| (b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r')) || b == 0x7f)
    {
        return Err(ArenaQueryError::ControlCharInput);
    }

    let raw_clauses = split_clauses(raw_query)?;
    let mut clauses = Vec::with_capacity(raw_clauses.len());
    let mut max_value_len = 0usize;
    let mut commander_format = false;
    let mut color_identity_cap: Option<u8> = None;
    let mut mana_value_cap: Option<u32> = None;

    for raw in raw_clauses {
        let (raw_op, has_le, raw_val) = split_clause_op(raw)?;
        let op_lower = raw_op.to_ascii_lowercase();
        let op_tag = if has_le {
            format!("{op_lower}<=")
        } else {
            op_lower.clone()
        };

        let val = unquote_value(raw_val);
        let val_trimmed = val.trim();
        if val_trimmed.is_empty() {
            return Err(ArenaQueryError::EmptyClauseValue { operator: op_tag });
        }
        if val_trimmed.len() > MAX_ARENA_CLAUSE_VALUE_BYTES {
            return Err(ArenaQueryError::ClauseValueTooLong {
                len: val_trimmed.len(),
                max: MAX_ARENA_CLAUSE_VALUE_BYTES,
            });
        }
        if val_trimmed.len() > max_value_len {
            max_value_len = val_trimmed.len();
        }

        let clause = match (op_lower.as_str(), has_le) {
            ("c", false) => {
                let lower = val_trimmed.to_ascii_lowercase();
                if lower == "m" || lower == "multicolor" {
                    ArenaQueryClause::Color(ArenaColorFilter::Multicolor)
                } else {
                    let mask = parse_wubrg_ci_mask(&lower).ok_or_else(|| {
                        ArenaQueryError::InvalidColorValue {
                            value: val_trimmed.to_owned(),
                        }
                    })?;
                    ArenaQueryClause::Color(ArenaColorFilter::Mask(mask))
                }
            }
            ("id", true) => {
                let mask = parse_wubrg_ci_mask(val_trimmed).ok_or_else(|| {
                    ArenaQueryError::InvalidColorIdentityValue {
                        value: val_trimmed.to_owned(),
                    }
                })?;
                if !is_valid_ci_mask(mask) {
                    return Err(ArenaQueryError::InvalidColorIdentityMask { mask });
                }
                color_identity_cap = Some(match color_identity_cap {
                    Some(prev) => prev & mask,
                    None => mask,
                });
                ArenaQueryClause::ColorIdentityMax(mask)
            }
            ("mv", true) => {
                let parsed = val_trimmed.parse::<u32>().map_err(|_parse_err| {
                    ArenaQueryError::InvalidManaValue {
                        value: val_trimmed.to_owned(),
                    }
                })?;
                if parsed > MAX_MANA_VALUE_FILTER {
                    return Err(ArenaQueryError::ManaValueTooLarge {
                        value: parsed,
                        max: MAX_MANA_VALUE_FILTER,
                    });
                }
                mana_value_cap = Some(match mana_value_cap {
                    Some(prev) => prev.min(parsed),
                    None => parsed,
                });
                ArenaQueryClause::ManaValueMax(parsed)
            }
            ("t", false) => ArenaQueryClause::TypeContains(val_trimmed.to_ascii_lowercase()),
            ("o", false) => ArenaQueryClause::OracleContains(val_trimmed.to_ascii_lowercase()),
            ("r", false) => {
                let rarity = Rarity::parse_token(val_trimmed).ok_or_else(|| {
                    ArenaQueryError::InvalidRarityValue {
                        value: val_trimmed.to_owned(),
                    }
                })?;
                ArenaQueryClause::Rarity(rarity)
            }
            ("f", false) => {
                if !val_trimmed.eq_ignore_ascii_case("commander") {
                    return Err(ArenaQueryError::UnsupportedFormat {
                        value: val_trimmed.to_owned(),
                    });
                }
                commander_format = true;
                ArenaQueryClause::FormatCommander
            }
            _ => {
                return Err(ArenaQueryError::UnsupportedOperator { operator: op_tag });
            }
        };

        clauses.push(clause);
    }

    Ok(ArenaQuery {
        clauses,
        byte_len: bounds.byte_len,
        max_value_len,
        commander_format,
        color_identity_cap,
        mana_value_cap,
    })
}

/// Evaluates whether a single `SearchCard` satisfies every clause in `query`.
///
/// Rejects reserved color-identity bits outside `0..=0x1F` via
/// [`card_matches_commander_ci_checked`].
pub fn card_matches_arena_query(
    card: &SearchCard,
    query: &ArenaQuery,
) -> Result<bool, ArenaQueryError> {
    let card_ci = card.color_identity.bits();
    if !is_valid_ci_mask(card_ci) {
        return Err(ArenaQueryError::InvalidColorIdentityMask { mask: card_ci });
    }

    let type_lower = card.type_line.to_ascii_lowercase();
    let oracle_lower = card.oracle_text.to_ascii_lowercase();

    for clause in &query.clauses {
        match clause {
            ArenaQueryClause::Color(ArenaColorFilter::Mask(mask)) => {
                let bits = card.colors.bits();
                if *mask == 0 {
                    if bits != 0 {
                        return Ok(false);
                    }
                } else if (bits & *mask) != *mask {
                    return Ok(false);
                }
            }
            ArenaQueryClause::Color(ArenaColorFilter::Multicolor) => {
                if !card.colors.is_multicolor() {
                    return Ok(false);
                }
            }
            ArenaQueryClause::ColorIdentityMax(allowed_mask) => {
                let ok = card_matches_commander_ci_checked(*allowed_mask, card_ci)
                    .map_err(|mask| ArenaQueryError::InvalidColorIdentityMask { mask })?;
                if !ok {
                    return Ok(false);
                }
            }
            ArenaQueryClause::ManaValueMax(cap) => {
                if card.mana_value > *cap {
                    return Ok(false);
                }
            }
            ArenaQueryClause::TypeContains(needle) => {
                if !type_lower.contains(needle.as_str()) {
                    return Ok(false);
                }
            }
            ArenaQueryClause::OracleContains(needle) => {
                if !oracle_lower.contains(needle.as_str()) {
                    return Ok(false);
                }
            }
            ArenaQueryClause::Rarity(rarity) => {
                if card.rarity != *rarity {
                    return Ok(false);
                }
            }
            ArenaQueryClause::FormatCommander => {
                // Commander format scope validates 5-bit WUBRG color-identity soundness.
                if let Some(cap_mask) = query.color_identity_cap {
                    let ok = card_matches_commander_ci_checked(cap_mask, card_ci)
                        .map_err(|mask| ArenaQueryError::InvalidColorIdentityMask { mask })?;
                    if !ok {
                        return Ok(false);
                    }
                }
            }
        }
    }

    Ok(true)
}

/// Filters `cards` against a pre-parsed [`ArenaQuery`], returning references in sorted
/// card-ID order for deterministic downstream rendering.
pub fn filter_cards_by_arena_query<'a>(
    cards: &'a [SearchCard],
    query: &ArenaQuery,
) -> Result<Vec<&'a SearchCard>, ArenaQueryError> {
    let mut matched = Vec::new();
    for card in cards {
        if card_matches_arena_query(card, query)? {
            matched.push(card);
        }
    }
    matched.sort_by(|a, b| a.card_id.cmp(&b.card_id));
    Ok(matched)
}

/// Parses `raw_query`, filters `cards`, and returns deterministic sorted IDs plus an
/// FNV-1a result digest (reusing [`compute_sorted_result_digest_hex`]).
pub fn evaluate_arena_query(
    cards: &[SearchCard],
    raw_query: &str,
) -> Result<ArenaFilterResult, ArenaQueryError> {
    let query = parse_arena_query(raw_query)?;
    let matched = filter_cards_by_arena_query(cards, &query)?;
    let id_refs: Vec<&str> = matched.iter().map(|c| c.card_id.as_str()).collect();
    let result_digest_hex = compute_sorted_result_digest_hex(&id_refs);
    let matched_card_ids = id_refs.into_iter().map(str::to_owned).collect();

    Ok(ArenaFilterResult {
        clause_count: query.clauses.len(),
        matched_card_ids,
        result_digest_hex,
    })
}

/// Convenience helper checking whether `card_ci` is a valid subset of `commander_ci`.
#[must_use]
pub const fn is_valid_commander_subset_mask(commander_ci: u8, card_ci: u8) -> bool {
    if commander_ci > WUBRG_MASK_ALL || card_ci > WUBRG_MASK_ALL {
        return false;
    }
    (card_ci & !commander_ci) == 0
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `check_arena_query_caps_pure` enforces exact bounds
    /// across query bytes, clause count, and maximum clause value length.
    #[kani::proof]
    fn proof_arena_clause_limits_exact() {
        let byte_len: usize = kani::any();
        let clause_count: usize = kani::any();
        let max_value_len: usize = kani::any();
        let ok = check_arena_query_caps_pure(byte_len, clause_count, max_value_len);
        let expected = byte_len <= MAX_QUERY_BYTES
            && clause_count <= MAX_ARENA_QUERY_CLAUSES
            && max_value_len <= MAX_ARENA_CLAUSE_VALUE_BYTES;
        assert!(ok == expected);
    }

    /// Proves unconditionally that `check_ci_and_mv_pure` rejects reserved WUBRG bits
    /// above `0x1F` and enforces exact color-identity subset and mana-value ceiling semantics.
    #[kani::proof]
    fn proof_arena_ci_subset_and_mv_cap_exact() {
        let allowed_ci: u8 = kani::any();
        let card_ci: u8 = kani::any();
        let has_cap: bool = kani::any();
        let cap: u32 = kani::any();
        let card_mv: u32 = kani::any();
        let max_mv = if has_cap { Some(cap) } else { None };

        let res = check_ci_and_mv_pure(allowed_ci, card_ci, max_mv, card_mv);
        if allowed_ci > WUBRG_MASK_ALL || card_ci > WUBRG_MASK_ALL {
            assert!(res.is_err());
        } else {
            let ci_ok = (card_ci & !allowed_ci) == 0;
            let mv_ok = !has_cap || card_mv <= cap;
            assert!(res == Ok(ci_ok && mv_ok));
        }
    }
}
