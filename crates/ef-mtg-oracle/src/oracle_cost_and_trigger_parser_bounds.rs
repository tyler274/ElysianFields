//! Pure-integer mana-cost string parser bounds (byte/token/pip caps for
//! generic, colored, hybrid, Phyrexian, and `X` pips) and deterministic Oracle
//! trigger keyword classifier (`ETB`, `Dies`, `Attack`, `Upkeep`, `EndStep`,
//! `Cast`).
//!
//! Pure-Rust, zero-Bevy, pure integer, `wasm32`-clean, zero floats, zero
//! unordered maps/time/PRNG, pure ASCII, zero new local hash helpers.
//! Reuses `crate::oracle_text_bounds_and_keywords::MAX_ORACLE_BYTES`.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::oracle_text_bounds_and_keywords::MAX_ORACLE_BYTES;

/// Maximum raw byte length allowed for one mana cost string.
pub const MAX_MANA_COST_BYTES: usize = 64;
/// Maximum parsed mana pip tokens allowed in one mana cost string.
pub const MAX_MANA_COST_TOKENS: usize = 16;
/// Maximum numeric value allowed for a single generic mana pip (`{0}`..`{99}`).
pub const MAX_GENERIC_PIP_VALUE: u16 = 99;
/// Maximum `{X}` variable pips allowed in one mana cost.
pub const MAX_X_PIPS: u8 = 4;
/// Maximum hybrid pips allowed in one mana cost.
pub const MAX_HYBRID_PIPS: u8 = 8;
/// Maximum Phyrexian pips allowed in one mana cost.
pub const MAX_PHYREXIAN_PIPS: u8 = 8;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ORACLE_COST_TRIGGER_KANI_HARNESS_COUNT: usize = 2;

/// Parsed mana pip token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ManaPipToken {
    Generic(u16),
    Colored(char),
    Hybrid { first: u8, second: u8 },
    Phyrexian(char),
    VariableX,
}

/// Errors emitted by bounded mana-cost parsing or trigger classification.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ManaCostBoundsError {
    #[error("mana cost length {bytes} exceeds cap {max}")]
    CostTooLong { bytes: usize, max: usize },
    #[error("mana cost token count {tokens} exceeds cap {max}")]
    TooManyTokens { tokens: usize, max: usize },
    #[error("unbalanced or nested braces in mana cost string")]
    UnbalancedBraces,
    #[error("invalid mana pip token '{token}'")]
    InvalidPipToken { token: String },
    #[error("generic mana pip value {value} exceeds max {MAX_GENERIC_PIP_VALUE}")]
    GenericOutOfRange { value: u16 },
    #[error("X pip count {count} exceeds cap {max}")]
    XPipCapExceeded { count: u8, max: u8 },
    #[error("hybrid pip count {count} exceeds cap {max}")]
    HybridPipCapExceeded { count: u8, max: u8 },
    #[error("phyrexian pip count {count} exceeds cap {max}")]
    PhyrexianPipCapExceeded { count: u8, max: u8 },
    #[error("oracle text length {bytes} exceeds cap {max}")]
    OracleTextTooLong { bytes: usize, max: usize },
}

/// Validated summary emitted by [`parse_mana_cost_bounded`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedManaCostSummary {
    pub tokens: Vec<ManaPipToken>,
    pub mana_value: u16,
    pub x_pips: u8,
    pub hybrid_pips: u8,
    pub phyrexian_pips: u8,
}

/// Pure-integer envelope guard verifying all mana-cost caps hold simultaneously.
#[must_use]
pub const fn cost_envelope_valid_pure(
    bytes: usize,
    tokens: usize,
    x_pips: u8,
    hybrid_pips: u8,
    phyrexian_pips: u8,
) -> bool {
    bytes <= MAX_MANA_COST_BYTES
        && tokens <= MAX_MANA_COST_TOKENS
        && x_pips <= MAX_X_PIPS
        && hybrid_pips <= MAX_HYBRID_PIPS
        && phyrexian_pips <= MAX_PHYREXIAN_PIPS
}

/// Pure-integer mana-value contribution for one normalized pip class code.
#[must_use]
pub const fn mana_pip_value_pure(kind_code: u8, generic_val: u16) -> u16 {
    match kind_code {
        0 => {
            if generic_val > MAX_GENERIC_PIP_VALUE {
                MAX_GENERIC_PIP_VALUE
            } else {
                generic_val
            }
        }
        1 | 2 | 4 => 1,
        3 => 2,
        _ => 0,
    }
}

const fn is_color_or_misc_sym(b: u8) -> bool {
    matches!(b, b'W' | b'U' | b'B' | b'R' | b'G' | b'C' | b'S')
}

const fn is_wubrg_sym(b: u8) -> bool {
    matches!(b, b'W' | b'U' | b'B' | b'R' | b'G')
}

/// Strictly parses a braced MTG mana cost string (e.g. `{2}{W/U}{B/P}{X}`)
/// enforcing byte, token, generic-value, X, hybrid, and Phyrexian pip caps.
pub fn parse_mana_cost_bounded(
    cost_str: &str,
) -> Result<ParsedManaCostSummary, ManaCostBoundsError> {
    if cost_str.len() > MAX_MANA_COST_BYTES {
        return Err(ManaCostBoundsError::CostTooLong {
            bytes: cost_str.len(),
            max: MAX_MANA_COST_BYTES,
        });
    }

    let bytes = cost_str.as_bytes();
    let mut i = 0usize;
    let mut tokens = Vec::new();
    let mut mana_value = 0u16;
    let mut x_pips = 0u8;
    let mut hybrid_pips = 0u8;
    let mut phyrexian_pips = 0u8;

    while i < bytes.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if bytes[i] != b'{' {
            return Err(ManaCostBoundsError::UnbalancedBraces);
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() && bytes[end] != b'}' {
            if bytes[end] == b'{' {
                return Err(ManaCostBoundsError::UnbalancedBraces);
            }
            end += 1;
        }
        if end >= bytes.len() {
            return Err(ManaCostBoundsError::UnbalancedBraces);
        }
        if tokens.len() >= MAX_MANA_COST_TOKENS {
            return Err(ManaCostBoundsError::TooManyTokens {
                tokens: tokens.len() + 1,
                max: MAX_MANA_COST_TOKENS,
            });
        }

        let raw_tok = &cost_str[start..end];
        let upper = raw_tok.to_ascii_uppercase();
        let ub = upper.as_bytes();

        if ub.is_empty() {
            return Err(ManaCostBoundsError::InvalidPipToken {
                token: String::new(),
            });
        } else if upper == "X" {
            x_pips = x_pips.saturating_add(1);
            if x_pips > MAX_X_PIPS {
                return Err(ManaCostBoundsError::XPipCapExceeded {
                    count: x_pips,
                    max: MAX_X_PIPS,
                });
            }
            tokens.push(ManaPipToken::VariableX);
        } else if ub.len() == 1 && is_color_or_misc_sym(ub[0]) {
            mana_value = mana_value.saturating_add(mana_pip_value_pure(1, 0));
            tokens.push(ManaPipToken::Colored(ub[0] as char));
        } else if ub.iter().all(u8::is_ascii_digit) {
            let Ok(val) = upper.parse::<u16>() else {
                return Err(ManaCostBoundsError::InvalidPipToken {
                    token: raw_tok.to_owned(),
                });
            };
            if val > MAX_GENERIC_PIP_VALUE {
                return Err(ManaCostBoundsError::GenericOutOfRange { value: val });
            }
            mana_value = mana_value.saturating_add(mana_pip_value_pure(0, val));
            tokens.push(ManaPipToken::Generic(val));
        } else if ub.len() == 3 && ub[1] == b'/' {
            let left = ub[0];
            let right = ub[2];
            if is_wubrg_sym(left) && right == b'P' {
                phyrexian_pips = phyrexian_pips.saturating_add(1);
                if phyrexian_pips > MAX_PHYREXIAN_PIPS {
                    return Err(ManaCostBoundsError::PhyrexianPipCapExceeded {
                        count: phyrexian_pips,
                        max: MAX_PHYREXIAN_PIPS,
                    });
                }
                mana_value = mana_value.saturating_add(mana_pip_value_pure(4, 0));
                tokens.push(ManaPipToken::Phyrexian(left as char));
            } else if left == b'2' && is_wubrg_sym(right) {
                hybrid_pips = hybrid_pips.saturating_add(1);
                if hybrid_pips > MAX_HYBRID_PIPS {
                    return Err(ManaCostBoundsError::HybridPipCapExceeded {
                        count: hybrid_pips,
                        max: MAX_HYBRID_PIPS,
                    });
                }
                mana_value = mana_value.saturating_add(mana_pip_value_pure(3, 0));
                tokens.push(ManaPipToken::Hybrid {
                    first: left,
                    second: right,
                });
            } else if is_wubrg_sym(left) && is_wubrg_sym(right) && left != right {
                hybrid_pips = hybrid_pips.saturating_add(1);
                if hybrid_pips > MAX_HYBRID_PIPS {
                    return Err(ManaCostBoundsError::HybridPipCapExceeded {
                        count: hybrid_pips,
                        max: MAX_HYBRID_PIPS,
                    });
                }
                mana_value = mana_value.saturating_add(mana_pip_value_pure(2, 0));
                tokens.push(ManaPipToken::Hybrid {
                    first: left,
                    second: right,
                });
            } else {
                return Err(ManaCostBoundsError::InvalidPipToken {
                    token: raw_tok.to_owned(),
                });
            }
        } else {
            return Err(ManaCostBoundsError::InvalidPipToken {
                token: raw_tok.to_owned(),
            });
        }

        i = end + 1;
    }

    Ok(ParsedManaCostSummary {
        tokens,
        mana_value,
        x_pips,
        hybrid_pips,
        phyrexian_pips,
    })
}

/// Canonical triggered-ability keyword classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleTriggerKind {
    Etb,
    Dies,
    Attack,
    Upkeep,
    EndStep,
    Cast,
}

/// Maps trigger class ordinals `0..6` onto distinct single-bit mask flags.
#[must_use]
pub const fn trigger_mask_from_kind_pure(kind_code: u8) -> u8 {
    if kind_code < 6 { 1u8 << kind_code } else { 0 }
}

/// Sorted, deduplicated trigger classification for one Oracle text block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleTriggerClassification {
    pub kinds: Vec<OracleTriggerKind>,
    pub bitmask: u8,
}

/// Deterministically classifies MTG triggered-ability phrases inside `oracle_text`.
pub fn classify_oracle_triggers_bounded(
    oracle_text: &str,
) -> Result<OracleTriggerClassification, ManaCostBoundsError> {
    if oracle_text.len() > MAX_ORACLE_BYTES {
        return Err(ManaCostBoundsError::OracleTextTooLong {
            bytes: oracle_text.len(),
            max: MAX_ORACLE_BYTES,
        });
    }

    let lower = oracle_text.to_ascii_lowercase();
    let mut found = BTreeSet::new();

    if lower.contains("enters the battlefield")
        || lower.contains("enters,")
        || lower.contains("when this creature enters")
        || lower.contains("when ~ enters")
    {
        let _ = found.insert(OracleTriggerKind::Etb);
    }
    if lower.contains("dies") || lower.contains("put into a graveyard from the battlefield") {
        let _ = found.insert(OracleTriggerKind::Dies);
    }
    if lower.contains("attacks") {
        let _ = found.insert(OracleTriggerKind::Attack);
    }
    if lower.contains("beginning of your upkeep")
        || lower.contains("beginning of each upkeep")
        || lower.contains("beginning of their upkeep")
    {
        let _ = found.insert(OracleTriggerKind::Upkeep);
    }
    if lower.contains("beginning of your end step")
        || lower.contains("beginning of each end step")
        || lower.contains("beginning of the end step")
    {
        let _ = found.insert(OracleTriggerKind::EndStep);
    }
    if lower.contains("whenever you cast") || lower.contains("when you cast") {
        let _ = found.insert(OracleTriggerKind::Cast);
    }

    let mut bitmask = 0u8;
    let kinds: Vec<OracleTriggerKind> = found.into_iter().collect();
    for kind in &kinds {
        bitmask |= trigger_mask_from_kind_pure(*kind as u8);
    }

    Ok(OracleTriggerClassification { kinds, bitmask })
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves mana-cost envelope guard bounds and pip mana-value bounds across
    /// all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_mana_cost_envelope_and_pip_values() {
        let bytes: usize = kani::any();
        let tokens: usize = kani::any();
        let x_pips: u8 = kani::any();
        let hybrid_pips: u8 = kani::any();
        let phyrexian_pips: u8 = kani::any();

        if cost_envelope_valid_pure(bytes, tokens, x_pips, hybrid_pips, phyrexian_pips) {
            assert!(bytes <= MAX_MANA_COST_BYTES);
            assert!(tokens <= MAX_MANA_COST_TOKENS);
            assert!(x_pips <= MAX_X_PIPS);
            assert!(hybrid_pips <= MAX_HYBRID_PIPS);
            assert!(phyrexian_pips <= MAX_PHYREXIAN_PIPS);
        }

        let kind_code: u8 = kani::any();
        let generic_val: u16 = kani::any();
        let mv = mana_pip_value_pure(kind_code, generic_val);
        assert!(mv <= MAX_GENERIC_PIP_VALUE);
        if kind_code == 5 {
            assert!(mv == 0);
        }
    }

    /// Proves trigger-class bitmask encoding is bounded and injective over
    /// `0..6` with zero assumption escapes.
    #[kani::proof]
    fn verify_trigger_mask_injective_and_bounded() {
        let k1: u8 = kani::any();
        let k2: u8 = kani::any();
        let m1 = trigger_mask_from_kind_pure(k1);
        let m2 = trigger_mask_from_kind_pure(k2);

        assert!(m1 <= 0b0011_1111);
        if k1 < 6 {
            assert!(m1.count_ones() == 1);
            if k2 < 6 {
                assert!((m1 == m2) == (k1 == k2));
            }
        } else {
            assert!(m1 == 0);
        }
    }
}
