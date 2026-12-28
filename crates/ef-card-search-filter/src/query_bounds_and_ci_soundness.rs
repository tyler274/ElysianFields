//! Deterministic Scryfall/Commander query parser bounds, 5-bit WUBRG color-identity
//! filter soundness (`id<=mask`), and order-independent sorted card-ID result digests.
//!
//! Pure integer math, zero `unsafe`, zero `HashMap`/`std::time`/`rand`/floats,
//! `wasm32`-clean, pure ASCII, reuses `ef_core::digest`.

use std::collections::BTreeSet;

use ef_core::digest::{FNV1A_OFFSET_BASIS_64, fnv1a_64_update};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum permitted query byte length.
pub const MAX_QUERY_BYTES: usize = 512;

/// Maximum permitted token count inside a single search query.
pub const MAX_QUERY_TOKENS: usize = 64;

/// Maximum permitted parenthesis nesting depth inside a single search query.
pub const MAX_QUERY_NESTING_DEPTH: usize = 8;

/// Valid 5-bit WUBRG color-identity bitmask (`0b11111`).
pub const WUBRG_MASK_ALL: u8 = 0b11111;

/// Pure scalar bounds predicate (shared with formal Kani verification).
#[must_use]
pub const fn check_query_limits_pure(
    byte_len: usize,
    token_count: usize,
    max_depth: usize,
) -> bool {
    byte_len <= MAX_QUERY_BYTES
        && token_count <= MAX_QUERY_TOKENS
        && max_depth <= MAX_QUERY_NESTING_DEPTH
}

/// Errors emitted when a search query violates safety or syntax bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueryBoundsError {
    #[error("query exceeds maximum length ({len} > {max} bytes)")]
    QueryTooLong { len: usize, max: usize },
    #[error("query exceeds maximum token count ({count} > {max})")]
    TooManyTokens { count: usize, max: usize },
    #[error("query exceeds maximum parenthesis nesting depth ({depth} > {max})")]
    NestingTooDeep { depth: usize, max: usize },
    #[error("unbalanced closing parenthesis in query")]
    UnbalancedParenClose,
    #[error("unbalanced opening parenthesis in query ({unclosed} unclosed)")]
    UnbalancedParenOpen { unclosed: usize },
    #[error("unterminated quoted string in query")]
    UnterminatedQuote,
}

/// Validated structural metrics for a Scryfall/Commander search query.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueryBoundsReport {
    pub byte_len: usize,
    pub token_count: usize,
    pub max_depth: usize,
}

/// Validates query length, token count, parenthesis nesting/balance, and quote closure
/// in a single zero-panic pass.
pub fn validate_query_bounds(query: &str) -> Result<QueryBoundsReport, QueryBoundsError> {
    let byte_len = query.len();
    if byte_len > MAX_QUERY_BYTES {
        return Err(QueryBoundsError::QueryTooLong {
            len: byte_len,
            max: MAX_QUERY_BYTES,
        });
    }

    let mut depth: usize = 0;
    let mut max_depth: usize = 0;
    let mut token_count: usize = 0;
    let mut in_token = false;
    let mut in_quote = false;
    let mut escaped = false;

    for ch in query.chars() {
        if in_quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_quote = false;
            }
            continue;
        }

        match ch {
            '"' => {
                in_quote = true;
                if !in_token {
                    token_count = token_count.saturating_add(1);
                    in_token = true;
                }
            }
            '(' => {
                depth = depth.saturating_add(1);
                if depth > MAX_QUERY_NESTING_DEPTH {
                    return Err(QueryBoundsError::NestingTooDeep {
                        depth,
                        max: MAX_QUERY_NESTING_DEPTH,
                    });
                }
                if depth > max_depth {
                    max_depth = depth;
                }
                token_count = token_count.saturating_add(1);
                in_token = false;
            }
            ')' => {
                if depth == 0 {
                    return Err(QueryBoundsError::UnbalancedParenClose);
                }
                depth -= 1;
                token_count = token_count.saturating_add(1);
                in_token = false;
            }
            c if c.is_whitespace() => {
                in_token = false;
            }
            _ => {
                if !in_token {
                    token_count = token_count.saturating_add(1);
                    in_token = true;
                }
            }
        }

        if token_count > MAX_QUERY_TOKENS {
            return Err(QueryBoundsError::TooManyTokens {
                count: token_count,
                max: MAX_QUERY_TOKENS,
            });
        }
    }

    if in_quote {
        return Err(QueryBoundsError::UnterminatedQuote);
    }
    if depth != 0 {
        return Err(QueryBoundsError::UnbalancedParenOpen { unclosed: depth });
    }

    Ok(QueryBoundsReport {
        byte_len,
        token_count,
        max_depth,
    })
}

/// Returns `true` when `bits` contains only valid 5-bit WUBRG flags (`0..=0x1F`).
#[must_use]
pub const fn is_valid_ci_mask(bits: u8) -> bool {
    (bits & !WUBRG_MASK_ALL) == 0
}

/// Checks whether `card_mask` fits inside `commander_mask`, rejecting any reserved bits (`> 0x1F`).
pub const fn card_matches_commander_ci_checked(
    commander_mask: u8,
    card_mask: u8,
) -> Result<bool, u8> {
    if !is_valid_ci_mask(commander_mask) {
        return Err(commander_mask);
    }
    if !is_valid_ci_mask(card_mask) {
        return Err(card_mask);
    }
    Ok((card_mask & !commander_mask) == 0)
}

/// Parses a compact WUBRG color-identity string (`"c"`, `"wu"`, `"rg"`, etc.) into a 5-bit mask.
#[must_use]
pub fn parse_wubrg_ci_mask(raw: &str) -> Option<u8> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "c" || trimmed == "colorless" {
        return Some(0);
    }
    let mut mask = 0u8;
    for b in trimmed.bytes() {
        match b {
            b'w' => mask |= 0b00001,
            b'u' => mask |= 0b00010,
            b'b' => mask |= 0b00100,
            b'r' => mask |= 0b01000,
            b'g' => mask |= 0b10000,
            _ => return None,
        }
    }
    Some(mask)
}

/// Computes an order-independent, duplicate-independent 16-hex FNV-1a digest over
/// result card IDs using `ef_core::digest`.
#[must_use]
pub fn compute_sorted_result_digest_hex(card_ids: &[&str]) -> String {
    let unique_sorted: BTreeSet<&str> = card_ids.iter().copied().collect();
    let mut h = FNV1A_OFFSET_BASIS_64;
    h = fnv1a_64_update(h, &(unique_sorted.len() as u64).to_le_bytes());
    for id in unique_sorted {
        h = fnv1a_64_update(h, &(id.len() as u64).to_le_bytes());
        h = fnv1a_64_update(h, id.as_bytes());
    }
    format!("{h:016x}")
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that `check_query_limits_pure` enforces exact bounds
    /// across query length, token count, and parenthesis nesting depth.
    #[kani::proof]
    fn verify_query_limits_pure_exact() {
        let len: usize = kani::any();
        let tokens: usize = kani::any();
        let depth: usize = kani::any();
        let ok = check_query_limits_pure(len, tokens, depth);
        if len > MAX_QUERY_BYTES || tokens > MAX_QUERY_TOKENS || depth > MAX_QUERY_NESTING_DEPTH {
            assert!(!ok);
        } else {
            assert!(ok);
        }
    }

    /// Proves unconditionally that `card_matches_commander_ci_checked` rejects reserved
    /// bits above `0x1F` and is exact for Commander `id<=mask` subset checks.
    #[kani::proof]
    fn verify_wubrg_ci_filter_sound_and_rejects_reserved() {
        let cmd: u8 = kani::any();
        let card: u8 = kani::any();
        let res = card_matches_commander_ci_checked(cmd, card);
        if cmd > WUBRG_MASK_ALL || card > WUBRG_MASK_ALL {
            assert!(res.is_err());
        } else {
            assert!(res == Ok((card & !cmd) == 0));
        }
    }
}
