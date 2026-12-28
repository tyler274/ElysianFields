//! Deterministic catalog integrity, WUBRG color-identity bitmask, mana-value,
//! and singleton-exemption audit for `ef-mtg-cards` blueprints and staples.
//!
//! Pure-Rust, zero-`unsafe`, `wasm32`-clean, zero `HashMap`, zero floats, zero
//! duplicate hash-helper names.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::ManaCost;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::ast::{CardBlueprint, Supertype};
use crate::conformance_staples::conformance_staples;
use crate::conformance_staples_r2::conformance_staples_round2;
use crate::conformance_staples_r3::conformance_staples_round3;
use crate::conformance_staples_r4::conformance_staples_round4;
use crate::conformance_staples_r5::conformance_staples_round5;
use crate::conformance_staples_r6::conformance_staples_round6;
use crate::conformance_staples_r7::conformance_staples_round7;
use crate::conformance_staples_r8::conformance_staples_round8;
use crate::conformance_staples_r9::conformance_staples_round9;
use crate::conformance_staples_r10::conformance_staples_round10;
use crate::conformance_staples_r11::conformance_staples_round11;
use crate::conformance_staples_r13::conformance_staples_round13;
use crate::staples::{evergreen_staples, expanded_commander_staple_pack};

/// Valid 5-bit WUBRG color-identity mask (`W | U | B | R | G = 0b0001_1111`).
pub const WUBRG_MASK_MAX: u8 = 0x1f;

/// Upper bound on printed mana value for catalog sanity checks.
pub const MAX_BOUNDED_MANA_VALUE: u32 = 30;

/// Lower bound on printed creature power/toughness for catalog sanity checks.
pub const MIN_BOUNDED_STAT: i32 = -20;

/// Upper bound on printed creature power/toughness for catalog sanity checks.
pub const MAX_BOUNDED_STAT: i32 = 100;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const CARDS_AUDIT_KANI_HARNESS_COUNT: usize = 2;

/// Explicit typed singleton-rule exemption classification (CR 903.5b/c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SingletonExemption {
    /// Standard card restricted to 1 copy per Commander deck.
    SingletonOnly,
    /// Basic land supertype exempt from singleton limit (CR 903.5b).
    BasicLand,
    /// Explicitly flagged repeatable nonbasic card (CR 903.5c, e.g. up to N or unlimited).
    RepeatableRuleText {
        /// Optional copy cap (`None` means unlimited copies allowed).
        max_copies: Option<u8>,
    },
}

impl SingletonExemption {
    /// Derives the typed singleton classification from a blueprint's typed flags
    /// and an explicit caller-supplied repeatable override (zero string magic).
    #[must_use]
    pub fn classify(blueprint: &CardBlueprint, repeatable_cap: Option<Option<u8>>) -> Self {
        if blueprint.type_line.is_basic_land() {
            Self::BasicLand
        } else if let Some(max_copies) = repeatable_cap {
            Self::RepeatableRuleText { max_copies }
        } else {
            Self::SingletonOnly
        }
    }

    /// Returns `true` when multiple copies are permitted in a Commander deck.
    #[must_use]
    pub const fn allows_multiple_copies(self) -> bool {
        !matches!(self, Self::SingletonOnly)
    }

    /// Validates whether a requested copy count obeys this exemption.
    #[must_use]
    pub const fn is_copy_count_legal(self, copies: u8) -> bool {
        if copies == 0 {
            return true;
        }
        match self {
            Self::SingletonOnly => copies <= 1,
            Self::BasicLand => true,
            Self::RepeatableRuleText {
                max_copies: Some(cap),
            } => copies <= cap,
            Self::RepeatableRuleText { max_copies: None } => true,
        }
    }
}

/// Errors reported when a card blueprint or catalog fails integrity auditing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CatalogAuditError {
    /// Two blueprints share the same card definition ID.
    #[error("duplicate card id in catalog: {card_id}")]
    DuplicateCardId {
        /// Repeated card identifier string.
        card_id: String,
    },
    /// Card identifier is empty or whitespace-only.
    #[error("card has empty id (name={name})")]
    EmptyCardId {
        /// Card display name associated with the empty ID.
        name: String,
    },
    /// Card display name is empty or whitespace-only.
    #[error("card {card_id} has empty display name")]
    EmptyCardName {
        /// Card identifier with blank name.
        card_id: String,
    },
    /// Raw color-identity mask carries reserved bits outside `0x1f`.
    #[error("card {card_id} has invalid WUBRG mask bits: 0x{mask:02x}")]
    InvalidColorIdentityMask {
        /// Offending card identifier.
        card_id: String,
        /// Invalid raw mask byte.
        mask: u8,
    },
    /// Mana cost color identity is not contained inside declared card color identity.
    #[error(
        "card {card_id} mana cost identity 0x{cost_mask:02x} exceeds declared 0x{declared_mask:02x}"
    )]
    ManaCostIdentityMismatch {
        /// Offending card identifier.
        card_id: String,
        /// Bits derived from mana symbols.
        cost_mask: u8,
        /// Declared card color identity bits.
        declared_mask: u8,
    },
    /// Computed mana value exceeds the configured sanity bound or mismatches expectation.
    #[error("card {card_id} mana value {actual_mv} invalid (expected={expected_mv:?})")]
    InvalidManaValue {
        /// Offending card identifier.
        card_id: String,
        /// Mana value computed from `ManaCost`.
        actual_mv: u32,
        /// Optional expected mana value supplied by caller.
        expected_mv: Option<u32>,
    },
    /// Creature power or toughness is outside bounded sanity limits.
    #[error("card {card_id} stat out of bounds: power={power}, toughness={toughness}")]
    StatOutOfBounds {
        /// Offending card identifier.
        card_id: String,
        /// Printed power.
        power: i32,
        /// Printed toughness.
        toughness: i32,
    },
    /// Singleton exemption inconsistent with basic land supertype.
    #[error("card {card_id} has inconsistent singleton exemption: {exemption:?}")]
    InconsistentSingletonExemption {
        /// Offending card identifier.
        card_id: String,
        /// Conflicting exemption flag.
        exemption: SingletonExemption,
    },
}

/// Optional per-card audit metadata (expected mana value and repeatable override).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CardAuditExpectation {
    /// Expected printed mana value when cross-checking external records.
    pub expected_mana_value: Option<u32>,
    /// Explicit typed singleton exemption override (must match `BasicLand` if basic land).
    pub exemption_override: Option<SingletonExemption>,
}

/// Summary receipt returned by [`audit_card_catalog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogAuditReport {
    /// Number of unique blueprints audited.
    pub card_count: usize,
    /// Number of cards classified as basic lands.
    pub basic_land_count: usize,
    /// Number of cards carrying explicit repeatable exemptions.
    pub repeatable_count: usize,
    /// Order-independent deterministic 64-bit digest (hex-encoded).
    pub order_independent_digest: String,
}

/// Pure 5-bit WUBRG mask validator (`mask <= 0x1f`).
#[must_use]
pub const fn is_valid_wubrg_mask_pure(mask: u8) -> bool {
    (mask & !WUBRG_MASK_MAX) == 0
}

/// Pure stat bounds validator for creature `(power, toughness)`.
#[must_use]
pub const fn are_stats_bounded_pure(power: i32, toughness: i32) -> bool {
    power >= MIN_BOUNDED_STAT
        && power <= MAX_BOUNDED_STAT
        && toughness >= MIN_BOUNDED_STAT
        && toughness <= MAX_BOUNDED_STAT
}

/// Pure mana-value consistency checker combining `ManaCost::mana_value()` with
/// the sanity ceiling and an optional expected printed value.
pub fn check_mana_value_consistency(cost: &ManaCost, expected_mv: Option<u32>) -> Result<u32, u32> {
    let actual = cost.mana_value();
    if actual > MAX_BOUNDED_MANA_VALUE {
        return Err(actual);
    }
    if let Some(expected) = expected_mv
        && actual != expected
    {
        return Err(actual);
    }
    Ok(actual)
}

/// Audits a single [`CardBlueprint`] and returns its verified [`SingletonExemption`].
pub fn audit_single_card(
    blueprint: &CardBlueprint,
    expectation: CardAuditExpectation,
) -> Result<SingletonExemption, CatalogAuditError> {
    let card_id = blueprint.id.0.as_str();
    if card_id.trim().is_empty() {
        return Err(CatalogAuditError::EmptyCardId {
            name: blueprint.name.clone(),
        });
    }
    if blueprint.name.trim().is_empty() {
        return Err(CatalogAuditError::EmptyCardName {
            card_id: card_id.to_owned(),
        });
    }

    let declared_mask = blueprint.color_identity.bits();
    if !is_valid_wubrg_mask_pure(declared_mask) {
        return Err(CatalogAuditError::InvalidColorIdentityMask {
            card_id: card_id.to_owned(),
            mask: declared_mask,
        });
    }

    let cost_mask = blueprint.mana_cost.color_identity().bits();
    if (cost_mask & !declared_mask) != 0 {
        return Err(CatalogAuditError::ManaCostIdentityMismatch {
            card_id: card_id.to_owned(),
            cost_mask,
            declared_mask,
        });
    }

    check_mana_value_consistency(&blueprint.mana_cost, expectation.expected_mana_value).map_err(
        |actual_mv| CatalogAuditError::InvalidManaValue {
            card_id: card_id.to_owned(),
            actual_mv,
            expected_mv: expectation.expected_mana_value,
        },
    )?;

    if let Some((power, toughness)) = blueprint.power_toughness
        && !are_stats_bounded_pure(power, toughness)
    {
        return Err(CatalogAuditError::StatOutOfBounds {
            card_id: card_id.to_owned(),
            power,
            toughness,
        });
    }

    let is_basic_land = blueprint.type_line.is_basic_land();
    let has_basic_only_mismatch =
        blueprint.type_line.supertypes.contains(&Supertype::Basic) && !is_basic_land;
    if has_basic_only_mismatch
        && expectation.exemption_override == Some(SingletonExemption::BasicLand)
    {
        return Err(CatalogAuditError::InconsistentSingletonExemption {
            card_id: card_id.to_owned(),
            exemption: SingletonExemption::BasicLand,
        });
    }

    let exemption = match expectation.exemption_override {
        Some(override_flag) => {
            if is_basic_land && override_flag != SingletonExemption::BasicLand {
                return Err(CatalogAuditError::InconsistentSingletonExemption {
                    card_id: card_id.to_owned(),
                    exemption: override_flag,
                });
            }
            if !is_basic_land && override_flag == SingletonExemption::BasicLand {
                return Err(CatalogAuditError::InconsistentSingletonExemption {
                    card_id: card_id.to_owned(),
                    exemption: override_flag,
                });
            }
            override_flag
        }
        None => SingletonExemption::classify(blueprint, None),
    };

    Ok(exemption)
}

/// Computes an order-independent deterministic 64-bit digest across a slice of
/// blueprints by sorting canonical record hashes via `BTreeMap` key ordering.
#[must_use]
pub fn catalog_order_independent_digest(cards: &[CardBlueprint]) -> String {
    let mut entries: Vec<(String, u64)> = cards
        .iter()
        .map(|card| {
            let mut h = mix_u64(card.color_identity.bits() as u64 ^ 0x9e37_79b9_7f4a_7c15);
            h = mix_bytes(h, card.id.0.as_bytes());
            h = mix_bytes(h, card.name.as_bytes());
            h = mix_u64(h ^ u64::from(card.mana_cost.mana_value()));
            if let Some((p, t)) = card.power_toughness {
                h = mix_u64(h ^ ((p as u64) << 32) ^ (t as u32 as u64));
            }
            (card.id.0.clone(), h)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let mut acc: u64 = 0x243f_6a88_85a3_08d3;
    for (_, card_hash) in entries {
        acc = mix_u64(acc.rotate_left(7) ^ card_hash);
    }
    format!("{acc:016x}")
}

/// Audits a full slice of blueprints enforcing unique IDs, valid WUBRG masks,
/// mana-value consistency, bounded stats, and typed singleton exemption parity.
pub fn audit_card_catalog(
    cards: &[CardBlueprint],
    expectations: &BTreeMap<String, CardAuditExpectation>,
) -> Result<CatalogAuditReport, CatalogAuditError> {
    let mut seen_ids = BTreeSet::new();
    let mut basic_land_count = 0usize;
    let mut repeatable_count = 0usize;

    for card in cards {
        if !seen_ids.insert(card.id.0.as_str()) {
            return Err(CatalogAuditError::DuplicateCardId {
                card_id: card.id.0.clone(),
            });
        }
        let exp = expectations.get(&card.id.0).copied().unwrap_or_default();
        let exemption = audit_single_card(card, exp)?;
        match exemption {
            SingletonExemption::BasicLand => basic_land_count = basic_land_count.saturating_add(1),
            SingletonExemption::RepeatableRuleText { .. } => {
                repeatable_count = repeatable_count.saturating_add(1);
            }
            SingletonExemption::SingletonOnly => {}
        }
    }

    Ok(CatalogAuditReport {
        card_count: cards.len(),
        basic_land_count,
        repeatable_count,
        order_independent_digest: catalog_order_independent_digest(cards),
    })
}

/// Audits the built-in [`evergreen_staples`] registry catalog.
pub fn audit_evergreen_staples_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = evergreen_staples();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the expanded [`expanded_commander_staple_pack`] registry catalog (52 staples).
pub fn audit_expanded_commander_staples_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = expanded_commander_staple_pack();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room [`conformance_staples`] registry catalog (49 staples).
pub fn audit_conformance_staples_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-2 [`conformance_staples_round2`] registry catalog (100 staples).
pub fn audit_conformance_staples_r2_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round2();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-3 [`conformance_staples_round3`] registry catalog (100 staples).
pub fn audit_conformance_staples_r3_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round3();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-4 [`conformance_staples_round4`] registry catalog (100 staples).
pub fn audit_conformance_staples_r4_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round4();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-5 [`conformance_staples_round5`] registry catalog (150 staples).
pub fn audit_conformance_staples_r5_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round5();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-6 [`conformance_staples_round6`] registry catalog (150 staples).
pub fn audit_conformance_staples_r6_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round6();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-7 [`conformance_staples_round7`] registry catalog (200 staples).
pub fn audit_conformance_staples_r7_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round7();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-8 [`conformance_staples_round8`] registry catalog (240 staples).
pub fn audit_conformance_staples_r8_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round8();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-9 [`conformance_staples_round9`] registry catalog (263 staples).
pub fn audit_conformance_staples_r9_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round9();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-10 [`conformance_staples_round10`] registry catalog (370 staples).
pub fn audit_conformance_staples_r10_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round10();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-11 [`conformance_staples_round11`] registry catalog (380 staples).
pub fn audit_conformance_staples_r11_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round11();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

/// Audits the clean-room Round-13 [`conformance_staples_round13`] registry catalog (450 staples).
pub fn audit_conformance_staples_r13_catalog() -> Result<CatalogAuditReport, CatalogAuditError> {
    let registry = conformance_staples_round13();
    let cards: Vec<CardBlueprint> = registry.all().cloned().collect();
    audit_card_catalog(&cards, &BTreeMap::new())
}

const fn mix_u64(mut x: u64) -> u64 {
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 30;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^= x >> 31;
    x
}

fn mix_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc = mix_u64(acc.rotate_left(5) ^ u64::from(b));
    }
    acc
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// WUBRG mask validation accepts if and only if bits outside `0x1f` are zero.
    #[kani::proof]
    fn proof_wubrg_mask_rejects_reserved_bits() {
        let mask: u8 = kani::any();
        let valid = is_valid_wubrg_mask_pure(mask);
        assert!(valid == (mask <= WUBRG_MASK_MAX));
    }

    /// Unconditional proof (zero assumption escapes):
    /// singleton-only cards never allow more than one copy.
    #[kani::proof]
    fn proof_singleton_only_allows_at_most_one_copy() {
        let copies: u8 = kani::any();
        let legal = SingletonExemption::SingletonOnly.is_copy_count_legal(copies);
        assert!(legal == (copies <= 1));
    }
}
