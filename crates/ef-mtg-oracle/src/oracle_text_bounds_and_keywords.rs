//! Deterministic MTG oracle-text parsing bounds and safe, typed keyword
//! extraction audit.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.
//! Uses char-boundary iteration exclusively so multi-byte UTF-8 can never panic.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum permitted raw oracle-text byte length.
pub const MAX_ORACLE_BYTES: usize = 16 * 1024;

/// Maximum permitted physical line count in oracle text.
pub const MAX_ORACLE_LINES: usize = 128;

/// Maximum permitted distinct extracted keywords per card.
pub const MAX_ORACLE_KEYWORDS: usize = 32;

/// Maximum permitted numeric parameter on parameterized keywords (e.g. Ward, Toxic).
pub const MAX_KEYWORD_PARAM: u32 = 100;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const ORACLE_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Errors raised when oracle text violates safety bounds or formatting rules.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OracleTextBoundsError {
    /// Raw oracle text exceeded [`MAX_ORACLE_BYTES`].
    #[error("oracle text byte length {actual} exceeds max {max_allowed}")]
    TextTooLarge {
        /// Observed byte length.
        actual: usize,
        /// Configured byte ceiling.
        max_allowed: usize,
    },
    /// Oracle text exceeded [`MAX_ORACLE_LINES`].
    #[error("oracle text line count {actual} exceeds max {max_allowed}")]
    TooManyLines {
        /// Observed line count.
        actual: usize,
        /// Configured line ceiling.
        max_allowed: usize,
    },
    /// Extracted keyword count exceeded [`MAX_ORACLE_KEYWORDS`].
    #[error("extracted keyword count {actual} exceeds max {max_allowed}")]
    TooManyKeywords {
        /// Observed distinct keyword count.
        actual: usize,
        /// Configured keyword ceiling.
        max_allowed: usize,
    },
    /// Forbidden control character or bidi override detected.
    #[error("forbidden character U+{codepoint:04X} at byte offset {byte_offset}")]
    ForbiddenControlChar {
        /// Byte offset from `.char_indices()`.
        byte_offset: usize,
        /// Unicode scalar value.
        codepoint: u32,
    },
    /// Unclosed or mismatched delimiter (`{`, `}`, `(`, `)`, `[`, `]`).
    #[error("unbalanced delimiter '{delimiter}' in oracle text")]
    UnbalancedDelimiter {
        /// Offending delimiter character.
        delimiter: char,
    },
    /// Parameterized keyword carried a numeric value exceeding [`MAX_KEYWORD_PARAM`].
    #[error("keyword {keyword} parameter {value} exceeds max {max_allowed}")]
    ParameterOutOfBounds {
        /// Keyword name.
        keyword: &'static str,
        /// Parsed numeric parameter.
        value: u32,
        /// Configured ceiling.
        max_allowed: u32,
    },
}

/// Typed classification for extracted MTG evergreen and parameterized keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtractedKeywordKind {
    Annihilator { count: u32 },
    Crew { power: u32 },
    Deathtouch,
    Defender,
    DoubleStrike,
    FirstStrike,
    Flash,
    Flying,
    Haste,
    Hexproof,
    Indestructible,
    Lifelink,
    Menace,
    Reach,
    Toxic { value: u32 },
    Trample,
    Vigilance,
    Ward { cost: u32 },
}

/// Bounds verification summary for validated oracle text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleBoundsSummary {
    /// Total byte length inspected.
    pub byte_len: usize,
    /// Total physical line count inspected.
    pub line_count: usize,
    /// Number of balanced `{...}` mana/symbol tokens encountered.
    pub symbol_count: usize,
}

/// Deterministic oracle text audit report with extracted typed keywords.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleKeywordAuditReport {
    /// Verified raw bounds metadata.
    pub bounds: OracleBoundsSummary,
    /// Deduplicated extracted keywords in canonical sorted enum order.
    pub keywords: Vec<ExtractedKeywordKind>,
}

/// Pure oracle text limits predicate.
#[must_use]
pub const fn check_oracle_text_limits_pure(
    byte_len: usize,
    line_count: usize,
    keyword_count: usize,
) -> bool {
    byte_len <= MAX_ORACLE_BYTES
        && line_count <= MAX_ORACLE_LINES
        && keyword_count <= MAX_ORACLE_KEYWORDS
}

/// Pure keyword numeric parameter bounds predicate (`0..=MAX_KEYWORD_PARAM`).
#[must_use]
pub const fn is_valid_keyword_param_pure(value: u32) -> bool {
    value <= MAX_KEYWORD_PARAM
}

const fn is_forbidden_char(ch: char) -> bool {
    (ch.is_control() && ch != '\n' && ch != '\r' && ch != '\t')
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
}

/// Validates byte length, line count, control/bidi characters, and balanced
/// delimiters (`{}`, `()`, `[]`) with zero unsafe slicing.
pub fn validate_oracle_text_bounds(
    text: &str,
) -> Result<OracleBoundsSummary, OracleTextBoundsError> {
    if text.len() > MAX_ORACLE_BYTES {
        return Err(OracleTextBoundsError::TextTooLarge {
            actual: text.len(),
            max_allowed: MAX_ORACLE_BYTES,
        });
    }

    let mut line_count: usize = if text.is_empty() { 0 } else { 1 };
    let mut stack: Vec<char> = Vec::new();
    let mut symbol_count: usize = 0;

    for (byte_offset, ch) in text.char_indices() {
        if ch == '\n' {
            line_count = line_count.saturating_add(1);
            if line_count > MAX_ORACLE_LINES {
                return Err(OracleTextBoundsError::TooManyLines {
                    actual: line_count,
                    max_allowed: MAX_ORACLE_LINES,
                });
            }
        }
        if is_forbidden_char(ch) {
            return Err(OracleTextBoundsError::ForbiddenControlChar {
                byte_offset,
                codepoint: u32::from(ch),
            });
        }
        match ch {
            '{' | '(' | '[' => stack.push(ch),
            '}' => {
                if stack.pop() != Some('{') {
                    return Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: '}' });
                }
                symbol_count = symbol_count.saturating_add(1);
            }
            ')' if stack.pop() != Some('(') => {
                return Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: ')' });
            }
            ']' if stack.pop() != Some('[') => {
                return Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: ']' });
            }
            _ => {}
        }
    }

    if let Some(open) = stack.pop() {
        return Err(OracleTextBoundsError::UnbalancedDelimiter { delimiter: open });
    }

    Ok(OracleBoundsSummary {
        byte_len: text.len(),
        line_count,
        symbol_count,
    })
}

fn strip_reminder_parens(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth: usize = 0;
    for ch in line.chars() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn parse_bounded_param(
    keyword: &'static str,
    raw: &str,
) -> Result<Option<u32>, OracleTextBoundsError> {
    let Some(token) = raw.split_whitespace().next() else {
        return Ok(None);
    };
    let clean = token.trim_matches(|c: char| !c.is_ascii_digit());
    if clean.is_empty() || !clean.chars().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    let val = clean
        .parse::<u32>()
        .unwrap_or(MAX_KEYWORD_PARAM.saturating_add(1));
    if !is_valid_keyword_param_pure(val) {
        return Err(OracleTextBoundsError::ParameterOutOfBounds {
            keyword,
            value: val,
            max_allowed: MAX_KEYWORD_PARAM,
        });
    }
    Ok(Some(val))
}

/// Validates oracle text bounds and safely extracts typed evergreen and
/// parameterized keywords in deterministic sorted order.
pub fn extract_keywords_bounded(
    text: &str,
) -> Result<OracleKeywordAuditReport, OracleTextBoundsError> {
    let bounds = validate_oracle_text_bounds(text)?;
    let mut found: BTreeSet<ExtractedKeywordKind> = BTreeSet::new();

    for line in text.lines() {
        let stripped = strip_reminder_parens(line);
        for segment in stripped.split([',', ';']) {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            let kw = match lower.as_str() {
                "deathtouch" => Some(ExtractedKeywordKind::Deathtouch),
                "defender" => Some(ExtractedKeywordKind::Defender),
                "double strike" => Some(ExtractedKeywordKind::DoubleStrike),
                "first strike" => Some(ExtractedKeywordKind::FirstStrike),
                "flash" => Some(ExtractedKeywordKind::Flash),
                "flying" => Some(ExtractedKeywordKind::Flying),
                "haste" => Some(ExtractedKeywordKind::Haste),
                "hexproof" => Some(ExtractedKeywordKind::Hexproof),
                "indestructible" => Some(ExtractedKeywordKind::Indestructible),
                "lifelink" => Some(ExtractedKeywordKind::Lifelink),
                "menace" => Some(ExtractedKeywordKind::Menace),
                "reach" => Some(ExtractedKeywordKind::Reach),
                "trample" => Some(ExtractedKeywordKind::Trample),
                "vigilance" => Some(ExtractedKeywordKind::Vigilance),
                _ => {
                    if let Some(rest) = lower.strip_prefix("ward ") {
                        parse_bounded_param("ward", rest)?
                            .map(|cost| ExtractedKeywordKind::Ward { cost })
                    } else if let Some(rest) = lower.strip_prefix("toxic ") {
                        parse_bounded_param("toxic", rest)?
                            .map(|value| ExtractedKeywordKind::Toxic { value })
                    } else if let Some(rest) = lower.strip_prefix("annihilator ") {
                        parse_bounded_param("annihilator", rest)?
                            .map(|count| ExtractedKeywordKind::Annihilator { count })
                    } else if let Some(rest) = lower.strip_prefix("crew ") {
                        parse_bounded_param("crew", rest)?
                            .map(|power| ExtractedKeywordKind::Crew { power })
                    } else {
                        None
                    }
                }
            };
            if let Some(kind) = kw {
                found.insert(kind);
                if found.len() > MAX_ORACLE_KEYWORDS {
                    return Err(OracleTextBoundsError::TooManyKeywords {
                        actual: found.len(),
                        max_allowed: MAX_ORACLE_KEYWORDS,
                    });
                }
            }
        }
    }

    Ok(OracleKeywordAuditReport {
        bounds,
        keywords: found.into_iter().collect(),
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// oracle text limits match exact configured ceilings.
    #[kani::proof]
    fn proof_oracle_text_limits_exact() {
        let bytes: usize = kani::any();
        let lines: usize = kani::any();
        let keywords: usize = kani::any();
        let ok = check_oracle_text_limits_pure(bytes, lines, keywords);
        assert!(
            ok == (bytes <= MAX_ORACLE_BYTES
                && lines <= MAX_ORACLE_LINES
                && keywords <= MAX_ORACLE_KEYWORDS)
        );
    }

    /// Unconditional proof (zero assumption escapes):
    /// keyword parameter validator rejects any value above `MAX_KEYWORD_PARAM`.
    #[kani::proof]
    fn proof_keyword_param_bound_exact() {
        let value: u32 = kani::any();
        assert!(is_valid_keyword_param_pure(value) == (value <= MAX_KEYWORD_PARAM));
    }
}
