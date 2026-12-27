//! Deterministic decklist import parser bounds, duplicate-entry folding, and
//! 100-card Commander + 5-bit WUBRG color-identity pre-import audit.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats.
//! Reuses `crate::commander_partner_and_gem_tags::CI_ALL` and
//! `crate::normalize::normalize_card_name`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::commander_partner_and_gem_tags::CI_ALL;
use crate::normalize::normalize_card_name;

/// Maximum permitted raw decklist byte length before rejecting input.
pub const MAX_IMPORT_BYTES: usize = 128 * 1024;

/// Maximum permitted line count in a raw decklist import payload.
pub const MAX_IMPORT_LINES: usize = 1_024;

/// Maximum permitted card quantity on a single decklist line.
pub const MAX_LINE_QUANTITY: u32 = 100;

/// Standard Commander deck size including commander(s).
pub const COMMANDER_IMPORT_DECK_SIZE: u32 = 100;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const IMPORT_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Validation failures emitted during raw parser bounds or pre-import checks.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ImportBoundsError {
    /// Input was empty or whitespace-only.
    #[error("decklist import payload is empty")]
    EmptyInput,
    /// Input byte length exceeded [`MAX_IMPORT_BYTES`].
    #[error("decklist input size {actual} exceeds max {max_allowed} bytes")]
    InputTooLarge {
        /// Observed byte length.
        actual: usize,
        /// Configured byte ceiling.
        max_allowed: usize,
    },
    /// Input line count exceeded [`MAX_IMPORT_LINES`].
    #[error("decklist line count {actual} exceeds max {max_allowed}")]
    TooManyLines {
        /// Observed line count.
        actual: usize,
        /// Configured line ceiling.
        max_allowed: usize,
    },
    /// A decklist line had a malformed, zero, or oversized quantity.
    #[error("line {line_number} has invalid quantity: {reason}")]
    InvalidLineQuantity {
        /// One-based line index.
        line_number: usize,
        /// Human-readable rejection reason.
        reason: String,
    },
    /// A decklist entry had an empty or whitespace-only card name.
    #[error("decklist entry contains an empty card name")]
    EmptyCardName,
    /// Raw color-identity mask contained reserved bits outside `0x1f`.
    #[error("card {card_name} has invalid WUBRG mask: 0x{mask:02x}")]
    InvalidColorIdentityMask {
        /// Offending card name.
        card_name: String,
        /// Invalid raw mask byte.
        mask: u8,
    },
}

/// Summary returned when raw decklist text passes parser bounds validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportBoundsSummary {
    /// Total byte length inspected.
    pub byte_len: usize,
    /// Total physical lines inspected.
    pub line_count: usize,
    /// Parsed card entry lines (excluding blanks, comments, and section headers).
    pub card_lines: usize,
    /// Sum of parsed quantities across card lines.
    pub total_quantity: u32,
}

/// Single normalized card entry supplied to the Commander pre-import audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportAuditCard {
    /// Display or raw card name.
    pub name: String,
    /// Requested quantity for this line.
    pub quantity: u32,
    /// 5-bit WUBRG color identity mask (`<= 0x1f`).
    pub color_identity_mask: u8,
    /// Whether this entry is a basic land (exempt from singleton cap).
    pub is_basic_land: bool,
    /// Whether this entry occupies a commander slot.
    pub is_commander: bool,
    /// Whether explicit repeatable rules text exempts this entry from singleton cap.
    pub is_repeatable_allowed: bool,
}

/// Pre-import audit report summarizing folded counts and Commander legality checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderPreAuditReport {
    /// Canonical folded card entries sorted by normalized name.
    pub folded_entries: Vec<ImportAuditCard>,
    /// Total cards across commanders and main deck.
    pub total_cards: u32,
    /// Total cards occupying commander slots.
    pub commander_count: u32,
    /// Combined 5-bit WUBRG color identity mask of the commander(s).
    pub commander_ci_mask: u8,
    /// Non-basic non-repeatable cards with folded quantity `> 1`.
    pub singleton_violations: Vec<(String, u32)>,
    /// Cards whose color identity extends outside `commander_ci_mask`.
    pub off_color_cards: Vec<String>,
    /// `true` only when exact 100-card Commander rules pass with zero violations.
    pub is_legal_commander_100: bool,
}

/// Pure input byte/line bounds predicate.
#[must_use]
pub const fn check_import_input_bounds_pure(input_bytes: usize, line_count: usize) -> bool {
    input_bytes > 0 && input_bytes <= MAX_IMPORT_BYTES && line_count <= MAX_IMPORT_LINES
}

/// Pure per-line quantity bounds predicate (`1..=MAX_LINE_QUANTITY`).
#[must_use]
pub const fn is_valid_line_quantity_pure(quantity: u32) -> bool {
    quantity >= 1 && quantity <= MAX_LINE_QUANTITY
}

/// Pure 5-bit WUBRG mask containment predicate rejecting reserved bits `> 0x1f`.
#[must_use]
pub const fn is_card_ci_within_commander_pure(card_ci: u8, commander_ci: u8) -> bool {
    (card_ci & !CI_ALL) == 0 && (commander_ci & !CI_ALL) == 0 && (card_ci & !commander_ci) == 0
}

/// Validates raw Moxfield/Archidekt/EDHREC/MTGA/MTGO decklist text against byte,
/// line, and quantity bounds without panicking on malformed or truncated lines.
pub fn validate_raw_decklist_bounds(raw: &str) -> Result<ImportBoundsSummary, ImportBoundsError> {
    let trimmed_all = raw.trim();
    if trimmed_all.is_empty() {
        return Err(ImportBoundsError::EmptyInput);
    }
    if raw.len() > MAX_IMPORT_BYTES {
        return Err(ImportBoundsError::InputTooLarge {
            actual: raw.len(),
            max_allowed: MAX_IMPORT_BYTES,
        });
    }

    let mut line_count = 0usize;
    let mut card_lines = 0usize;
    let mut total_quantity = 0u32;

    for (idx, line) in raw.lines().enumerate() {
        line_count = line_count.saturating_add(1);
        if line_count > MAX_IMPORT_LINES {
            return Err(ImportBoundsError::TooManyLines {
                actual: line_count,
                max_allowed: MAX_IMPORT_LINES,
            });
        }

        let clean = line.trim();
        if clean.is_empty()
            || clean.starts_with('#')
            || clean.starts_with("//")
            || is_section_header(clean)
        {
            continue;
        }

        let qty = parse_leading_quantity(clean).map_err(|reason| {
            ImportBoundsError::InvalidLineQuantity {
                line_number: idx + 1,
                reason,
            }
        })?;
        card_lines = card_lines.saturating_add(1);
        total_quantity = total_quantity.saturating_add(qty);
    }

    Ok(ImportBoundsSummary {
        byte_len: raw.len(),
        line_count,
        card_lines,
        total_quantity,
    })
}

fn is_section_header(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "commander"
            | "commander:"
            | "deck"
            | "deck:"
            | "mainboard"
            | "mainboard:"
            | "sideboard"
            | "sideboard:"
            | "maybeboard"
            | "maybeboard:"
            | "companion"
            | "companion:"
    )
}

fn parse_leading_quantity(line: &str) -> Result<u32, String> {
    let without_sb = line.strip_prefix("SB:").map_or(line, str::trim_start);
    let Some(first_token) = without_sb.split_whitespace().next() else {
        return Err("missing card entry".to_owned());
    };
    let digits = first_token
        .strip_suffix('x')
        .or_else(|| first_token.strip_suffix('X'))
        .unwrap_or(first_token);

    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        let rest = without_sb[first_token.len()..].trim();
        if rest.is_empty() {
            return Err("truncated line missing card name".to_owned());
        }
        let qty = digits
            .parse::<u32>()
            .map_err(|err| format!("invalid quantity: {err}"))?;
        if !is_valid_line_quantity_pure(qty) {
            return Err(format!("quantity {qty} outside 1..={MAX_LINE_QUANTITY}"));
        }
        Ok(qty)
    } else if first_token.starts_with('-') {
        Err("negative quantity not allowed".to_owned())
    } else {
        // Lines without a numeric prefix (e.g. plain card name lists) default to 1.
        Ok(1)
    }
}

/// Folds duplicate card entries deterministically by normalized card name.
#[must_use]
pub fn fold_duplicate_entries(entries: &[ImportAuditCard]) -> Vec<ImportAuditCard> {
    let mut folded: BTreeMap<String, ImportAuditCard> = BTreeMap::new();
    for entry in entries {
        let key = normalize_card_name(&entry.name).to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        folded
            .entry(key)
            .and_modify(|existing| {
                existing.quantity = existing.quantity.saturating_add(entry.quantity);
                existing.color_identity_mask |= entry.color_identity_mask;
                existing.is_basic_land |= entry.is_basic_land;
                existing.is_commander |= entry.is_commander;
                existing.is_repeatable_allowed |= entry.is_repeatable_allowed;
            })
            .or_insert_with(|| ImportAuditCard {
                name: entry.name.trim().to_owned(),
                ..entry.clone()
            });
    }
    folded.into_values().collect()
}

/// Audits folded entries for 100-card Commander size, singleton rule, and
/// 5-bit WUBRG color-identity containment.
pub fn preaudit_commander_import(
    entries: &[ImportAuditCard],
) -> Result<CommanderPreAuditReport, ImportBoundsError> {
    for entry in entries {
        if normalize_card_name(&entry.name).is_empty() {
            return Err(ImportBoundsError::EmptyCardName);
        }
        if (entry.color_identity_mask & !CI_ALL) != 0 {
            return Err(ImportBoundsError::InvalidColorIdentityMask {
                card_name: entry.name.clone(),
                mask: entry.color_identity_mask,
            });
        }
        if !is_valid_line_quantity_pure(entry.quantity) {
            return Err(ImportBoundsError::InvalidLineQuantity {
                line_number: 0,
                reason: format!(
                    "quantity {} outside 1..={MAX_LINE_QUANTITY}",
                    entry.quantity
                ),
            });
        }
    }

    let folded_entries = fold_duplicate_entries(entries);
    let mut total_cards = 0u32;
    let mut commander_count = 0u32;
    let mut commander_ci_mask = 0u8;

    for entry in &folded_entries {
        total_cards = total_cards.saturating_add(entry.quantity);
        if entry.is_commander {
            commander_count = commander_count.saturating_add(entry.quantity);
            commander_ci_mask |= entry.color_identity_mask;
        }
    }

    let mut singleton_violations = Vec::new();
    let mut off_color_cards = Vec::new();

    for entry in &folded_entries {
        if !entry.is_basic_land && !entry.is_repeatable_allowed && entry.quantity > 1 {
            singleton_violations.push((entry.name.clone(), entry.quantity));
        }
        if !entry.is_commander
            && !is_card_ci_within_commander_pure(entry.color_identity_mask, commander_ci_mask)
        {
            off_color_cards.push(entry.name.clone());
        }
    }

    let is_legal_commander_100 = (1..=2).contains(&commander_count)
        && total_cards == COMMANDER_IMPORT_DECK_SIZE
        && singleton_violations.is_empty()
        && off_color_cards.is_empty();

    Ok(CommanderPreAuditReport {
        folded_entries,
        total_cards,
        commander_count,
        commander_ci_mask,
        singleton_violations,
        off_color_cards,
        is_legal_commander_100,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// import bounds and per-line quantity validators enforce exact limits.
    #[kani::proof]
    fn proof_import_bounds_and_quantity_limits_exact() {
        let bytes: usize = kani::any();
        let lines: usize = kani::any();
        let qty: u32 = kani::any();

        assert!(
            check_import_input_bounds_pure(bytes, lines)
                == (bytes > 0 && bytes <= MAX_IMPORT_BYTES && lines <= MAX_IMPORT_LINES)
        );
        assert!(is_valid_line_quantity_pure(qty) == (qty >= 1 && qty <= MAX_LINE_QUANTITY));
    }

    /// Unconditional proof (zero assumption escapes):
    /// color-identity containment rejects reserved bits and off-color cards.
    #[kani::proof]
    fn proof_color_identity_mask_check_sound() {
        let card_ci: u8 = kani::any();
        let cmd_ci: u8 = kani::any();
        let ok = is_card_ci_within_commander_pure(card_ci, cmd_ci);
        if card_ci > CI_ALL || cmd_ci > CI_ALL {
            assert!(!ok);
        } else {
            assert!(ok == ((card_ci & !cmd_ci) == 0));
        }
    }
}
