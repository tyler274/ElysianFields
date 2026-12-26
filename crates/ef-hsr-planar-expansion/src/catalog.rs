//! Unified validator, factory compiler bridge, Spoiler Firewall, and showcase runner
//! for the 60-card HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`).

use std::collections::{BTreeMap, BTreeSet};

use ef_hsr_sets::{PathIdentity, all_hsr_card_records, full_catalog};
use ef_mtg_card_factory::{
    CardBlueprintInput, EngineBindingHealth, UniversalCardBatchReport, check_engine_binding_health,
    compile_universal_card_batch,
};
use ef_mtg_cards::parse_mana_cost;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::sets::{
    ExpansionCardRecord, ExpansionSetCode, TOTAL_EXPANSION_CARDS, aec_set, amc_set, blb_set,
    xza_set,
};

/// FNV-1a 64-bit hashes of forbidden v4.x spoiler tokens (lowercased ASCII, length 7).
const FORBIDDEN_SPOILER_TOKEN_HASHES: &[u64] = &[0x7fe0_536e_9163_3bb8];

/// Length of the hashed forbidden spoiler token window.
const FORBIDDEN_WINDOW_LEN: usize = 7;

/// Validation error returned by [`validate_expansion_against_base`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ExpansionError {
    /// Duplicate card identifier detected either inside the expansion or against the base catalog.
    #[error("duplicate card_id '{card_id}' detected in {source_name}")]
    DuplicateCardId {
        /// Colliding card identifier.
        card_id: String,
        /// Collision source (`"internal"` or `"base_catalog"`).
        source_name: String,
    },
    /// Required text field is empty or whitespace-only.
    #[error("card '{card_id}' has empty required field '{field}'")]
    EmptyField {
        /// Card identifier containing the empty field.
        card_id: String,
        /// Name of the empty field.
        field: String,
    },
    /// Card is missing a recognized HSR Path tag.
    #[error("card '{card_id}' has missing or unrecognized path_tag")]
    MissingPathTag {
        /// Card identifier with the invalid or missing Path tag.
        card_id: String,
    },
    /// Card mana cost failed `ef-mtg-cards` parser validation.
    #[error("card '{card_id}' has invalid mana_cost: {reason}")]
    InvalidManaCost {
        /// Card identifier with the invalid mana cost.
        card_id: String,
        /// Parser diagnostic detail.
        reason: String,
    },
    /// Card `spoiler_book_gate` falls outside the allowed `1..=4` range.
    #[error("card '{card_id}' has invalid spoiler_book_gate {gate} (expected 1..=4)")]
    InvalidSpoilerGate {
        /// Card identifier with the out-of-range gate.
        card_id: String,
        /// Invalid gate value.
        gate: u8,
    },
    /// Card text violated the strict Spoiler Firewall.
    #[error("card '{card_id}' breached the Spoiler Firewall in field '{field}'")]
    SpoilerFirewallBreach {
        /// Card identifier containing the forbidden token.
        card_id: String,
        /// Field where the breach was detected.
        field: String,
    },
}

/// Complete verification audit emitted by [`validate_expansion_against_base`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpansionAuditReport {
    /// Number of cards validated in the expansion batch.
    pub expansion_card_count: usize,
    /// Number of unique card records in the base `ef-hsr-sets` catalog (`356`).
    pub base_catalog_card_count: usize,
    /// Combined unique card count across base + expansion (`416` for canonical catalog).
    pub combined_unique_card_count: usize,
    /// Per-set card counts keyed by uppercase set code (`AEC`, `AMC`, `BLB`, `XZA`).
    pub set_counts: BTreeMap<String, usize>,
    /// Total duplicate IDs observed (always `0` when validation succeeds).
    pub duplicate_id_count: usize,
    /// Whether every card passed the Spoiler Firewall scan.
    pub spoiler_firewall_clean: bool,
    /// Maximum unlocked narrative book evaluated for gating metrics.
    pub max_unlocked_book: u8,
    /// Cards whose `spoiler_book_gate <= max_unlocked_book`.
    pub unlocked_card_count: usize,
    /// Cards whose `spoiler_book_gate > max_unlocked_book`.
    pub gated_card_count: usize,
    /// Batch compilation report from `ef-mtg-card-factory`.
    pub factory_batch_report: UniversalCardBatchReport,
    /// Live mechanics/subgame bridge health from `ef-mtg-card-factory`.
    pub engine_health: EngineBindingHealth,
    /// Whether all expansion cards report `oracle_compiled_ok` with zero stub-only outliers.
    pub all_oracle_compiled_ok: bool,
    /// Deterministic FNV-1a 64-bit hash summarizing the validated catalog.
    pub catalog_hash: u64,
}

/// Builds the complete 60-card HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`).
#[must_use]
pub fn build_hsr_planar_expansion() -> Vec<ExpansionCardRecord> {
    let mut cards = Vec::with_capacity(TOTAL_EXPANSION_CARDS);
    cards.extend(blb_set());
    cards.extend(xza_set());
    cards.extend(amc_set());
    cards.extend(aec_set());
    cards
}

/// Returns the 15 cards belonging to the specified [`ExpansionSetCode`].
#[must_use]
pub fn cards_for_set(set_code: ExpansionSetCode) -> Vec<ExpansionCardRecord> {
    match set_code {
        ExpansionSetCode::Blb => blb_set(),
        ExpansionSetCode::Xza => xza_set(),
        ExpansionSetCode::Amc => amc_set(),
        ExpansionSetCode::Aec => aec_set(),
    }
}

/// Filters expansion cards to those unlocked at or before `max_unlocked_book`.
#[must_use]
pub fn filter_cards_for_book(
    cards: &[ExpansionCardRecord],
    max_unlocked_book: u8,
) -> Vec<ExpansionCardRecord> {
    cards
        .iter()
        .filter(|card| card.spoiler_book_gate <= max_unlocked_book)
        .cloned()
        .collect()
}

/// Converts expansion card records into `ef-mtg-card-factory` [`CardBlueprintInput`] records.
#[must_use]
pub fn to_factory_blueprints(cards: &[ExpansionCardRecord]) -> Vec<CardBlueprintInput> {
    cards.iter().map(card_to_blueprint).collect()
}

/// Validates expansion cards against internal invariants, the Spoiler Firewall,
/// the base `ef-hsr-sets` 356-card catalog, and `ef-mtg-card-factory` batch compilation.
///
/// # Errors
///
/// Returns [`ExpansionError`] if any card has empty required fields, a missing or invalid
/// `path_tag`, an invalid mana cost, an out-of-range `spoiler_book_gate`, a Spoiler Firewall
/// breach, or a colliding `card_id` (internal or against the base catalog).
pub fn validate_expansion_against_base(
    cards: &[ExpansionCardRecord],
    max_unlocked_book: u8,
) -> Result<ExpansionAuditReport, ExpansionError> {
    let base_records = all_hsr_card_records();
    let mut base_ids: BTreeSet<String> = base_records
        .iter()
        .map(|record| record.spec.id.0.clone())
        .collect();
    for spec in full_catalog() {
        let _ = base_ids.insert(spec.id.0);
    }

    let valid_paths: BTreeSet<&'static str> = PathIdentity::ALL.iter().map(|p| p.label()).collect();

    let mut seen_internal: BTreeSet<String> = BTreeSet::new();
    let mut set_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut unlocked_card_count = 0usize;
    let mut gated_card_count = 0usize;

    for card in cards {
        validate_required_fields(card)?;
        if !valid_paths.contains(card.path_tag.as_str()) {
            return Err(ExpansionError::MissingPathTag {
                card_id: card.card_id.clone(),
            });
        }
        if !(1..=4).contains(&card.spoiler_book_gate) {
            return Err(ExpansionError::InvalidSpoilerGate {
                card_id: card.card_id.clone(),
                gate: card.spoiler_book_gate,
            });
        }
        parse_mana_cost(&card.name, &card.mana_cost).map_err(|err| {
            ExpansionError::InvalidManaCost {
                card_id: card.card_id.clone(),
                reason: err.to_string(),
            }
        })?;
        check_spoiler_firewall(card)?;

        if !seen_internal.insert(card.card_id.clone()) {
            return Err(ExpansionError::DuplicateCardId {
                card_id: card.card_id.clone(),
                source_name: "internal".to_owned(),
            });
        }
        if base_ids.contains(card.card_id.as_str()) {
            return Err(ExpansionError::DuplicateCardId {
                card_id: card.card_id.clone(),
                source_name: "base_catalog".to_owned(),
            });
        }

        *set_counts
            .entry(card.set_code.as_code().to_owned())
            .or_insert(0) += 1;

        if card.spoiler_book_gate <= max_unlocked_book {
            unlocked_card_count += 1;
        } else {
            gated_card_count += 1;
        }
    }

    let blueprints = to_factory_blueprints(cards);
    let factory_batch_report = compile_universal_card_batch(&blueprints);
    let engine_health = check_engine_binding_health();
    let all_oracle_compiled_ok =
        cards.iter().all(|card| card.oracle_compiled_ok) && factory_batch_report.outlier_count == 0;
    let base_catalog_card_count = base_records.len();
    let combined_unique_card_count = base_catalog_card_count + seen_internal.len();
    let catalog_hash = compute_catalog_hash(
        cards,
        base_catalog_card_count,
        max_unlocked_book,
        factory_batch_report.report_hash,
    );

    Ok(ExpansionAuditReport {
        expansion_card_count: cards.len(),
        base_catalog_card_count,
        combined_unique_card_count,
        set_counts,
        duplicate_id_count: 0,
        spoiler_firewall_clean: true,
        max_unlocked_book,
        unlocked_card_count,
        gated_card_count,
        factory_batch_report,
        engine_health,
        all_oracle_compiled_ok,
        catalog_hash,
    })
}

/// Runs the canonical 60-card HSR planar expansion audit with all four books unlocked.
///
/// # Panics
///
/// Never panics for the canonical static catalog; panics only if an internal invariant
/// regression breaks validation of [`build_hsr_planar_expansion`].
#[must_use]
pub fn run_hsr_planar_expansion_showcase() -> ExpansionAuditReport {
    let cards = build_hsr_planar_expansion();
    validate_expansion_against_base(&cards, 4)
        .expect("canonical 60-card HSR planar expansion must pass validation")
}

fn validate_required_fields(card: &ExpansionCardRecord) -> Result<(), ExpansionError> {
    let id = &card.card_id;
    let checks = [
        ("card_id", card.card_id.as_str()),
        ("name", card.name.as_str()),
        ("mana_cost", card.mana_cost.as_str()),
        ("type_line", card.type_line.as_str()),
        ("rules_text", card.rules_text.as_str()),
    ];
    for (field, value) in checks {
        if value.trim().is_empty() {
            return Err(ExpansionError::EmptyField {
                card_id: id.clone(),
                field: field.to_owned(),
            });
        }
    }
    if card.path_tag.trim().is_empty() {
        return Err(ExpansionError::MissingPathTag {
            card_id: id.clone(),
        });
    }
    Ok(())
}

fn check_spoiler_firewall(card: &ExpansionCardRecord) -> Result<(), ExpansionError> {
    let fields = [
        ("card_id", card.card_id.as_str()),
        ("name", card.name.as_str()),
        ("type_line", card.type_line.as_str()),
        ("path_tag", card.path_tag.as_str()),
        ("rules_text", card.rules_text.as_str()),
    ];
    for (field, text) in fields {
        if contains_forbidden_spoiler(text) {
            return Err(ExpansionError::SpoilerFirewallBreach {
                card_id: card.card_id.clone(),
                field: field.to_owned(),
            });
        }
    }
    Ok(())
}

fn contains_forbidden_spoiler(text: &str) -> bool {
    let lowered: Vec<u8> = text
        .bytes()
        .filter(u8::is_ascii_alphanumeric)
        .map(|byte| byte.to_ascii_lowercase())
        .collect();
    if lowered.len() < FORBIDDEN_WINDOW_LEN {
        return false;
    }
    lowered.windows(FORBIDDEN_WINDOW_LEN).any(|window| {
        let hash = fnv1a_64_bytes(window);
        FORBIDDEN_SPOILER_TOKEN_HASHES.contains(&hash)
    })
}

fn card_to_blueprint(card: &ExpansionCardRecord) -> CardBlueprintInput {
    let type_lower = card.type_line.to_ascii_lowercase();
    let layout = if type_lower.contains("planeswalker") {
        "planeswalker"
    } else if type_lower.contains("saga") {
        "saga"
    } else if type_lower.contains("battle") {
        "battle"
    } else {
        "normal"
    };
    let loyalty = if layout == "planeswalker" {
        Some("3")
    } else {
        None
    };
    let mut keywords = Vec::new();
    let rules_lower = card.rules_text.to_ascii_lowercase();
    if rules_lower.contains("flashback") {
        keywords.push("Flashback");
    }
    if rules_lower.contains("equip ") {
        keywords.push("Equip");
    }
    let payload = serde_json::json!({
        "card_name": card.name,
        "set_code": card.set_code.as_code(),
        "type_line": card.type_line,
        "mana_cost": card.mana_cost,
        "oracle_text": card.rules_text,
        "layout": layout,
        "loyalty": loyalty,
        "defense": serde_json::Value::Null,
        "keywords": keywords,
        "has_back_face": false,
    });
    serde_json::from_value(payload).expect("static blueprint JSON matches CardBlueprintInput")
}

fn compute_catalog_hash(
    cards: &[ExpansionCardRecord],
    base_count: usize,
    max_unlocked_book: u8,
    factory_hash: u64,
) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    hash = fnv1a_update(hash, &base_count.to_le_bytes());
    hash = fnv1a_update(hash, &[max_unlocked_book]);
    hash = fnv1a_update(hash, &factory_hash.to_le_bytes());
    for card in cards {
        hash = fnv1a_update(hash, card.card_id.as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, card.set_code.as_code().as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, card.name.as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, card.mana_cost.as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, card.type_line.as_bytes());
        hash = fnv1a_update(hash, &[0]);
        hash = fnv1a_update(hash, card.path_tag.as_bytes());
        hash = fnv1a_update(
            hash,
            &[0, card.spoiler_book_gate, u8::from(card.oracle_compiled_ok)],
        );
        hash = fnv1a_update(hash, card.rules_text.as_bytes());
        hash = fnv1a_update(hash, &[0xff]);
    }
    hash
}

fn fnv1a_64_bytes(bytes: &[u8]) -> u64 {
    fnv1a_update(0xcbf2_9ce4_8422_2325_u64, bytes)
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3_u64);
    }
    hash
}
