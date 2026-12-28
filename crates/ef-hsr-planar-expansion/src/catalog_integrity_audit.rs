#![forbid(unsafe_code)]
//! Deterministic catalog integrity, bounded stat/color-identity validation,
//! Book 1-4B Spoiler Firewall auditing, and order-independent digesting for
//! the HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`).
//!
//! Pure integer, zero-float, `wasm32`-clean. Reuses `ef_core::digest` and
//! `ef_core::spoiler_norm` directly.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::{fnv1a_64, fnv1a_64_update};
use ef_core::spoiler_norm::{
    contains_gated_spoiler, is_control_or_invisible_char, scrub_gated_spoiler,
};
use ef_mtg_cards::parse_mana_cost;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sets::{ExpansionCardRecord, ExpansionSetCode};

/// White WUBRG color-identity bit.
pub const WUBRG_BIT_W: u8 = 1 << 0;
/// Blue WUBRG color-identity bit.
pub const WUBRG_BIT_U: u8 = 1 << 1;
/// Black WUBRG color-identity bit.
pub const WUBRG_BIT_B: u8 = 1 << 2;
/// Red WUBRG color-identity bit.
pub const WUBRG_BIT_R: u8 = 1 << 3;
/// Green WUBRG color-identity bit.
pub const WUBRG_BIT_G: u8 = 1 << 4;
/// Union mask of all 5 valid WUBRG color-identity bits (`0b1_1111`).
pub const WUBRG_MASK_ALL: u8 = WUBRG_BIT_W | WUBRG_BIT_U | WUBRG_BIT_B | WUBRG_BIT_R | WUBRG_BIT_G;

/// Inclusive minimum valid narrative book gate for expansion cards.
pub const MIN_BOUNDED_BOOK_GATE: u8 = 1;
/// Inclusive maximum valid narrative book gate for expansion cards.
pub const MAX_BOUNDED_BOOK_GATE: u8 = 4;
/// Inclusive maximum allowed mana value for planar expansion cards.
pub const MAX_BOUNDED_MANA_VALUE: u32 = 20;
/// Inclusive maximum absolute stat modifier for planar ornament entries.
pub const MAX_ORNAMENT_STAT_ABS: i16 = 20;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PLANAR_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Returns `true` iff `mask` uses only valid 5-bit WUBRG color-identity bits.
#[must_use]
pub const fn is_valid_wubrg_mask(mask: u8) -> bool {
    (mask & !WUBRG_MASK_ALL) == 0
}

/// Parses a canonical WUBRG color-identity string (`"C"`, `""`, or subset of
/// `"WUBRG"`) into a 5-bit mask, returning `None` on any unrecognized symbol.
#[must_use]
pub fn color_identity_code_to_mask(code: &str) -> Option<u8> {
    if code.is_empty() || code == "C" {
        return Some(0);
    }
    let mut mask = 0u8;
    for b in code.bytes() {
        let bit = match b {
            b'W' => WUBRG_BIT_W,
            b'U' => WUBRG_BIT_U,
            b'B' => WUBRG_BIT_B,
            b'R' => WUBRG_BIT_R,
            b'G' => WUBRG_BIT_G,
            _ => return None,
        };
        mask |= bit;
    }
    Some(mask)
}

/// Returns `true` iff `mana_value`, `spoiler_book_gate`, and `wubrg_mask` all
/// fall within strict planar expansion bounds.
#[must_use]
pub const fn is_bounded_card_stats(mana_value: u32, spoiler_book_gate: u8, wubrg_mask: u8) -> bool {
    mana_value <= MAX_BOUNDED_MANA_VALUE
        && spoiler_book_gate >= MIN_BOUNDED_BOOK_GATE
        && spoiler_book_gate <= MAX_BOUNDED_BOOK_GATE
        && is_valid_wubrg_mask(wubrg_mask)
}

/// Scrubs any gated Book 1-4B spoiler token from `text` via `ef_core::spoiler_norm`.
#[must_use]
pub fn scrub_planar_text(text: &str, book_index: u8) -> (String, bool) {
    scrub_gated_spoiler(text, book_index)
}

/// Planar ornament descriptor audited alongside expansion card records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarOrnamentEntry {
    pub ornament_id: String,
    pub set_code: ExpansionSetCode,
    pub label: String,
    pub rules_text: String,
    pub color_mask: u8,
    pub stat_bonus: i16,
    pub spoiler_book_gate: u8,
}

/// Integrity violation reported by planar catalog or ornament auditing.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum PlanarIntegrityViolation {
    /// Duplicate card identifier observed in the expansion batch.
    #[error("duplicate card_id '{card_id}'")]
    DuplicateCardId { card_id: String },
    /// Duplicate card display name observed in the expansion batch.
    #[error("duplicate card name '{name}'")]
    DuplicateCardName { name: String },
    /// Duplicate ornament identifier observed.
    #[error("duplicate ornament_id '{ornament_id}'")]
    DuplicateOrnamentId { ornament_id: String },
    /// Duplicate set code or id prefix observed in `ExpansionSetCode::ALL`.
    #[error("duplicate set identifier '{value}'")]
    DuplicateSetIdentifier { value: String },
    /// Card identifier does not begin with its declared set prefix.
    #[error("card '{card_id}' prefix does not match expected '{expected_prefix}'")]
    SetPrefixMismatch {
        card_id: String,
        expected_prefix: String,
    },
    /// Required text field is empty or whitespace-only.
    #[error("entry '{entry_id}' has empty field '{field}'")]
    EmptyField { entry_id: String, field: String },
    /// Text field contains non-ASCII bytes.
    #[error("entry '{entry_id}' has non-ASCII content in field '{field}'")]
    NonAsciiField { entry_id: String, field: String },
    /// Text field contains control or invisible/bidi format characters.
    #[error("entry '{entry_id}' has control or invisible character in field '{field}'")]
    ControlOrInvisibleField { entry_id: String, field: String },
    /// Mana cost failed parsing.
    #[error("card '{card_id}' has unparseable mana cost '{mana_cost}'")]
    InvalidManaCost { card_id: String, mana_cost: String },
    /// Color-identity mask contained bits outside WUBRG (`0x1f`) or unknown symbols.
    #[error("entry '{entry_id}' has invalid color-identity mask '{detail}'")]
    InvalidColorIdentity { entry_id: String, detail: String },
    /// Card mana value, ornament stat bonus, or book gate exceeded bounds.
    #[error("entry '{entry_id}' has out-of-bounds stat '{field}={value}'")]
    OutOfBoundsStat {
        entry_id: String,
        field: String,
        value: i64,
    },
    /// Book 1-4B Spoiler Firewall breach detected (confusable-aware).
    #[error("entry '{entry_id}' breached Spoiler Firewall in field '{field}'")]
    SpoilerFirewallBreach { entry_id: String, field: String },
}

/// Complete deterministic audit report for the planar expansion catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarCatalogIntegrityReport {
    pub total_cards: usize,
    pub unique_card_ids: usize,
    pub unique_set_codes: usize,
    pub max_observed_mana_value: u32,
    pub book_index: u8,
    pub is_clean: bool,
    pub violations: Vec<PlanarIntegrityViolation>,
    pub audit_digest: u64,
    pub audit_digest_hex: String,
}

/// Audits `cards` for unique card/set IDs, bounded numeric stats, valid 5-bit
/// WUBRG color-identity masks, ASCII purity, and confusable-aware Book 1-4B
/// Spoiler Firewall hygiene. Produces an order-independent FNV-1a 64-bit digest.
#[must_use]
pub fn audit_planar_expansion_catalog(
    cards: &[ExpansionCardRecord],
    book_index: u8,
) -> PlanarCatalogIntegrityReport {
    let mut violations = Vec::new();
    let mut seen_sets = BTreeSet::new();
    let mut seen_prefixes = BTreeSet::new();
    for set_code in ExpansionSetCode::ALL {
        let code = set_code.as_code();
        if !seen_sets.insert(code) {
            violations.push(PlanarIntegrityViolation::DuplicateSetIdentifier {
                value: code.to_owned(),
            });
        }
        let prefix = set_code.id_prefix();
        if !seen_prefixes.insert(prefix) {
            violations.push(PlanarIntegrityViolation::DuplicateSetIdentifier {
                value: prefix.to_owned(),
            });
        }
    }

    let mut seen_ids: BTreeSet<&str> = BTreeSet::new();
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    let mut canonical = BTreeMap::new();
    let mut max_observed_mana_value: u32 = 0;

    for card in cards {
        let id = card.card_id.as_str();
        if !seen_ids.insert(id) {
            violations.push(PlanarIntegrityViolation::DuplicateCardId {
                card_id: card.card_id.clone(),
            });
        }
        if !seen_names.insert(card.name.as_str()) {
            violations.push(PlanarIntegrityViolation::DuplicateCardName {
                name: card.name.clone(),
            });
        }

        let expected_prefix = format!("{}-", card.set_code.id_prefix());
        if !id.starts_with(&expected_prefix) {
            violations.push(PlanarIntegrityViolation::SetPrefixMismatch {
                card_id: card.card_id.clone(),
                expected_prefix,
            });
        }

        for (field, value) in [
            ("card_id", card.card_id.as_str()),
            ("name", card.name.as_str()),
            ("mana_cost", card.mana_cost.as_str()),
            ("type_line", card.type_line.as_str()),
            ("path_tag", card.path_tag.as_str()),
            ("rules_text", card.rules_text.as_str()),
        ] {
            if value.trim().is_empty() {
                violations.push(PlanarIntegrityViolation::EmptyField {
                    entry_id: card.card_id.clone(),
                    field: field.to_owned(),
                });
            }
            if !value.is_ascii() {
                violations.push(PlanarIntegrityViolation::NonAsciiField {
                    entry_id: card.card_id.clone(),
                    field: field.to_owned(),
                });
            }
            if value.chars().any(|ch| {
                is_control_or_invisible_char(ch) && !(field == "rules_text" && ch == '\n')
            }) {
                violations.push(PlanarIntegrityViolation::ControlOrInvisibleField {
                    entry_id: card.card_id.clone(),
                    field: field.to_owned(),
                });
            }
        }

        for (field, value) in [
            ("card_id", card.card_id.as_str()),
            ("name", card.name.as_str()),
            ("type_line", card.type_line.as_str()),
            ("path_tag", card.path_tag.as_str()),
            ("rules_text", card.rules_text.as_str()),
        ] {
            if contains_gated_spoiler(value, book_index) {
                violations.push(PlanarIntegrityViolation::SpoilerFirewallBreach {
                    entry_id: card.card_id.clone(),
                    field: field.to_owned(),
                });
            }
        }

        let mv = match parse_mana_cost(&card.name, &card.mana_cost) {
            Ok(parsed) => parsed.mana_value(),
            Err(_) => {
                violations.push(PlanarIntegrityViolation::InvalidManaCost {
                    card_id: card.card_id.clone(),
                    mana_cost: card.mana_cost.clone(),
                });
                0
            }
        };
        if mv > max_observed_mana_value {
            max_observed_mana_value = mv;
        }
        if mv > MAX_BOUNDED_MANA_VALUE {
            violations.push(PlanarIntegrityViolation::OutOfBoundsStat {
                entry_id: card.card_id.clone(),
                field: "mana_value".to_owned(),
                value: i64::from(mv),
            });
        }

        if card.spoiler_book_gate < MIN_BOUNDED_BOOK_GATE
            || card.spoiler_book_gate > MAX_BOUNDED_BOOK_GATE
        {
            violations.push(PlanarIntegrityViolation::OutOfBoundsStat {
                entry_id: card.card_id.clone(),
                field: "spoiler_book_gate".to_owned(),
                value: i64::from(card.spoiler_book_gate),
            });
        }

        let color_code = card.color_identity_code();
        let mask = match color_identity_code_to_mask(&color_code) {
            Some(m) if is_valid_wubrg_mask(m) => m,
            _ => {
                violations.push(PlanarIntegrityViolation::InvalidColorIdentity {
                    entry_id: card.card_id.clone(),
                    detail: color_code.clone(),
                });
                0
            }
        };

        let _ = canonical.insert(
            (
                card.card_id.as_str(),
                card.set_code.as_code(),
                card.name.as_str(),
            ),
            (mask, mv, card.spoiler_book_gate, color_code),
        );
    }

    // Order-independent digest over sorted BTreeMap entries using ef_core::digest.
    let mut hash = fnv1a_64(b"ef-hsr-planar-expansion::integrity-audit::v1");
    hash = fnv1a_64_update(hash, &[book_index]);
    hash = fnv1a_64_update(hash, &(cards.len() as u64).to_le_bytes());
    for ((cid, set_code, name), (mask, mv, gate, color_code)) in &canonical {
        for s in [*cid, *set_code, *name, color_code.as_str()] {
            hash = fnv1a_64_update(hash, &(s.len() as u64).to_le_bytes());
            hash = fnv1a_64_update(hash, s.as_bytes());
        }
        hash = fnv1a_64_update(hash, &[*mask, *gate]);
        hash = fnv1a_64_update(hash, &mv.to_le_bytes());
    }

    PlanarCatalogIntegrityReport {
        total_cards: cards.len(),
        unique_card_ids: seen_ids.len(),
        unique_set_codes: seen_sets.len(),
        max_observed_mana_value,
        book_index,
        is_clean: violations.is_empty(),
        violations,
        audit_digest: hash,
        audit_digest_hex: format!("{hash:016x}"),
    }
}

/// Complete deterministic audit report for planar ornaments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanarOrnamentAuditReport {
    pub total_ornaments: usize,
    pub unique_ornament_ids: usize,
    pub is_clean: bool,
    pub violations: Vec<PlanarIntegrityViolation>,
    pub audit_digest: u64,
    pub audit_digest_hex: String,
}

/// Audits planar ornament entries for unique IDs, valid 5-bit WUBRG masks,
/// bounded stat modifiers, ASCII purity, and Book 1-4B Spoiler Firewall hygiene.
#[must_use]
pub fn audit_planar_ornaments(
    ornaments: &[PlanarOrnamentEntry],
    book_index: u8,
) -> PlanarOrnamentAuditReport {
    let mut violations = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut canonical: BTreeMap<&str, (u8, i16, u8, &str, &str)> = BTreeMap::new();

    for orn in ornaments {
        if !seen_ids.insert(orn.ornament_id.as_str()) {
            violations.push(PlanarIntegrityViolation::DuplicateOrnamentId {
                ornament_id: orn.ornament_id.clone(),
            });
        }
        for (field, value) in [
            ("ornament_id", orn.ornament_id.as_str()),
            ("label", orn.label.as_str()),
            ("rules_text", orn.rules_text.as_str()),
        ] {
            if value.trim().is_empty() {
                violations.push(PlanarIntegrityViolation::EmptyField {
                    entry_id: orn.ornament_id.clone(),
                    field: field.to_owned(),
                });
            }
            if !value.is_ascii() {
                violations.push(PlanarIntegrityViolation::NonAsciiField {
                    entry_id: orn.ornament_id.clone(),
                    field: field.to_owned(),
                });
            }
            if value.chars().any(|ch| {
                is_control_or_invisible_char(ch) && !(field == "rules_text" && ch == '\n')
            }) {
                violations.push(PlanarIntegrityViolation::ControlOrInvisibleField {
                    entry_id: orn.ornament_id.clone(),
                    field: field.to_owned(),
                });
            }
        }
        if !is_valid_wubrg_mask(orn.color_mask) {
            violations.push(PlanarIntegrityViolation::InvalidColorIdentity {
                entry_id: orn.ornament_id.clone(),
                detail: format!("0x{:02x}", orn.color_mask),
            });
        }
        if orn.stat_bonus < -MAX_ORNAMENT_STAT_ABS || orn.stat_bonus > MAX_ORNAMENT_STAT_ABS {
            violations.push(PlanarIntegrityViolation::OutOfBoundsStat {
                entry_id: orn.ornament_id.clone(),
                field: "stat_bonus".to_owned(),
                value: i64::from(orn.stat_bonus),
            });
        }
        if orn.spoiler_book_gate < MIN_BOUNDED_BOOK_GATE
            || orn.spoiler_book_gate > MAX_BOUNDED_BOOK_GATE
        {
            violations.push(PlanarIntegrityViolation::OutOfBoundsStat {
                entry_id: orn.ornament_id.clone(),
                field: "spoiler_book_gate".to_owned(),
                value: i64::from(orn.spoiler_book_gate),
            });
        }
        for (field, value) in [
            ("ornament_id", orn.ornament_id.as_str()),
            ("label", orn.label.as_str()),
            ("rules_text", orn.rules_text.as_str()),
        ] {
            if contains_gated_spoiler(value, book_index) {
                violations.push(PlanarIntegrityViolation::SpoilerFirewallBreach {
                    entry_id: orn.ornament_id.clone(),
                    field: field.to_owned(),
                });
            }
        }
        let _ = canonical.insert(
            orn.ornament_id.as_str(),
            (
                orn.color_mask,
                orn.stat_bonus,
                orn.spoiler_book_gate,
                orn.label.as_str(),
                orn.rules_text.as_str(),
            ),
        );
    }

    let mut hash = fnv1a_64(b"ef-hsr-planar-expansion::ornament-audit::v1");
    hash = fnv1a_64_update(hash, &[book_index]);
    hash = fnv1a_64_update(hash, &(ornaments.len() as u64).to_le_bytes());
    for (id, (mask, bonus, gate, label, rules)) in &canonical {
        hash = fnv1a_64_update(hash, &(id.len() as u64).to_le_bytes());
        hash = fnv1a_64_update(hash, id.as_bytes());
        hash = fnv1a_64_update(hash, &[*mask, *gate]);
        hash = fnv1a_64_update(hash, &bonus.to_le_bytes());
        hash = fnv1a_64_update(hash, &(label.len() as u64).to_le_bytes());
        hash = fnv1a_64_update(hash, label.as_bytes());
        hash = fnv1a_64_update(hash, &(rules.len() as u64).to_le_bytes());
        hash = fnv1a_64_update(hash, rules.as_bytes());
    }

    PlanarOrnamentAuditReport {
        total_ornaments: ornaments.len(),
        unique_ornament_ids: seen_ids.len(),
        is_clean: violations.is_empty(),
        violations,
        audit_digest: hash,
        audit_digest_hex: format!("{hash:016x}"),
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn proof_wubrg_mask_validation_rejects_high_bits() {
        let mask: u8 = kani::any();
        if (mask & !WUBRG_MASK_ALL) != 0 {
            assert!(!is_valid_wubrg_mask(mask));
        } else {
            assert!(is_valid_wubrg_mask(mask));
        }
    }

    #[kani::proof]
    fn proof_bounded_stats_never_accept_out_of_range_gate_or_mv() {
        let mv: u32 = kani::any();
        let gate: u8 = kani::any();
        let mask: u8 = kani::any();
        if is_bounded_card_stats(mv, gate, mask) {
            assert!(mv <= MAX_BOUNDED_MANA_VALUE);
            assert!(gate >= MIN_BOUNDED_BOOK_GATE && gate <= MAX_BOUNDED_BOOK_GATE);
            assert!(mask <= WUBRG_MASK_ALL);
        } else {
            assert!(
                mv > MAX_BOUNDED_MANA_VALUE
                    || gate < MIN_BOUNDED_BOOK_GATE
                    || gate > MAX_BOUNDED_BOOK_GATE
                    || (mask & !WUBRG_MASK_ALL) != 0
            );
        }
    }
}
