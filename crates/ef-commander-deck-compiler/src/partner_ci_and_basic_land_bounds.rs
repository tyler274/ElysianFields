//! Pure-integer Commander 100-card compilation conservation, partner 5-bit
//! WUBRG color-identity union, and basic-land unlimited exception vs non-basic
//! singleton uniqueness guards.
//!
//! Pure-Rust, zero-Bevy, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII,
//! zero new local hash helpers. Reuses `ef_format_ruleset_engine` WUBRG CI
//! helpers and `crate::types::PartnerKind`.

use std::collections::BTreeMap;

use ef_format_ruleset_engine::{
    COMMANDER_EXACT_DECK_SIZE, is_color_identity_subset_pure, normalize_wubrg_mask_pure,
    offending_color_bits_pure,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::types::PartnerKind;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const PARTNER_CI_BASIC_KANI_HARNESS_COUNT: usize = 2;

/// Computes the 5-bit WUBRG color-identity union of one or two commanders.
#[must_use]
pub const fn partner_ci_union_pure(primary_ci: u8, secondary_ci: Option<u8>) -> u8 {
    let p = normalize_wubrg_mask_pure(primary_ci);
    match secondary_ci {
        Some(sec) => p | normalize_wubrg_mask_pure(sec),
        None => p,
    }
}

/// Returns `true` iff `copies` is legal under Commander singleton rules.
///
/// Basic lands allow unlimited copies; non-basic cards allow at most 1 copy.
#[must_use]
pub const fn is_copy_count_legal_pure(copies: u16, is_basic_land: bool) -> bool {
    is_basic_land || copies <= 1
}

/// Returns `true` iff `(commanders, main_basics, main_non_basics)` conserves
/// an exact 100-card Commander deck with 1 or 2 commanders.
#[must_use]
pub const fn conservation_total_valid_pure(
    commander_count: usize,
    main_basics: usize,
    main_non_basics: usize,
) -> bool {
    if commander_count != 1 && commander_count != 2 {
        return false;
    }
    let Some(main_sum) = main_basics.checked_add(main_non_basics) else {
        return false;
    };
    let Some(total) = commander_count.checked_add(main_sum) else {
        return false;
    };
    total == COMMANDER_EXACT_DECK_SIZE
}

/// Returns `true` if two `PartnerKind` markers may legally pair in the command zone.
#[must_use]
pub fn partner_pair_allowed(primary: &PartnerKind, secondary: &PartnerKind) -> bool {
    match (primary, secondary) {
        (PartnerKind::Partner, PartnerKind::Partner)
        | (PartnerKind::ChooseABackground, PartnerKind::Background)
        | (PartnerKind::Background, PartnerKind::ChooseABackground)
        | (PartnerKind::MultiSlot, PartnerKind::MultiSlot) => true,
        (PartnerKind::PartnerWith(a), PartnerKind::PartnerWith(b)) => {
            !a.is_empty() && !b.is_empty()
        }
        _ => false,
    }
}

/// Errors emitted during partner CI or 100-card compilation conservation checks.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum PartnerCiValidationError {
    #[error("compiled Commander deck has {total} cards; expected exactly {expected}")]
    InvalidTotalCards { total: usize, expected: usize },
    #[error("compiled Commander deck must have 1 or 2 commanders, got {count}")]
    InvalidCommanderCount { count: usize },
    #[error("commanders have incompatible partner pairing: {primary:?} + {secondary:?}")]
    PartnerIncompatible {
        primary: PartnerKind,
        secondary: PartnerKind,
    },
    #[error("non-basic card {card_id} violates singleton uniqueness ({copies} copies)")]
    NonBasicSingletonViolation { card_id: u32, copies: u32 },
    #[error(
        "card {card_id} violates partner color identity (offending mask={offending_mask:#04x})"
    )]
    ColorIdentityViolation { card_id: u32, offending_mask: u8 },
}

/// Compact slot record for 100-card compilation conservation verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledSlotEntry {
    pub card_id: u32,
    pub quantity: u16,
    pub color_identity_mask: u8,
    pub is_basic_land: bool,
    pub is_commander: bool,
}

/// Verified exact partition of a compiled 100-card Commander deck.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilationConservationSummary {
    pub commander_count: usize,
    pub basic_land_count: usize,
    pub non_basic_count: usize,
    pub total_cards: usize,
    pub combined_ci_mask: u8,
}

/// Validates 100-card conservation, partner CI union, basic-land unlimited
/// exception, and non-basic singleton uniqueness across compiled slots.
pub fn validate_partner_compilation_conservation(
    entries: &[CompiledSlotEntry],
    partner_pair: Option<(&PartnerKind, &PartnerKind)>,
) -> Result<CompilationConservationSummary, PartnerCiValidationError> {
    let mut commander_count = 0usize;
    let mut basic_land_count = 0usize;
    let mut non_basic_count = 0usize;
    let mut combined_ci_mask = 0u8;
    let mut seen: BTreeMap<u32, (u32, bool)> = BTreeMap::new();

    for entry in entries {
        let qty = usize::from(entry.quantity);
        if qty == 0 {
            continue;
        }
        if entry.is_commander {
            commander_count = commander_count.saturating_add(qty);
            combined_ci_mask =
                partner_ci_union_pure(combined_ci_mask, Some(entry.color_identity_mask));
        } else if entry.is_basic_land {
            basic_land_count = basic_land_count.saturating_add(qty);
        } else {
            non_basic_count = non_basic_count.saturating_add(qty);
        }

        let slot = seen
            .entry(entry.card_id)
            .or_insert((0, entry.is_basic_land));
        slot.0 = slot.0.saturating_add(u32::from(entry.quantity));
        slot.1 = slot.1 && entry.is_basic_land;
    }

    if commander_count != 1 && commander_count != 2 {
        return Err(PartnerCiValidationError::InvalidCommanderCount {
            count: commander_count,
        });
    }
    if commander_count == 2 {
        let Some((p, s)) = partner_pair else {
            return Err(PartnerCiValidationError::PartnerIncompatible {
                primary: PartnerKind::None,
                secondary: PartnerKind::None,
            });
        };
        if !partner_pair_allowed(p, s) {
            return Err(PartnerCiValidationError::PartnerIncompatible {
                primary: p.clone(),
                secondary: s.clone(),
            });
        }
    }

    let total_cards = commander_count
        .saturating_add(basic_land_count)
        .saturating_add(non_basic_count);
    if !conservation_total_valid_pure(commander_count, basic_land_count, non_basic_count) {
        return Err(PartnerCiValidationError::InvalidTotalCards {
            total: total_cards,
            expected: COMMANDER_EXACT_DECK_SIZE,
        });
    }

    for (&card_id, &(copies, is_basic)) in &seen {
        if !is_basic && copies > 1 {
            return Err(PartnerCiValidationError::NonBasicSingletonViolation { card_id, copies });
        }
    }

    for entry in entries {
        if entry.quantity == 0 {
            continue;
        }
        if !is_color_identity_subset_pure(entry.color_identity_mask, combined_ci_mask) {
            return Err(PartnerCiValidationError::ColorIdentityViolation {
                card_id: entry.card_id,
                offending_mask: offending_color_bits_pure(
                    entry.color_identity_mask,
                    combined_ci_mask,
                ),
            });
        }
    }

    Ok(CompilationConservationSummary {
        commander_count,
        basic_land_count,
        non_basic_count,
        total_cards,
        combined_ci_mask,
    })
}

#[cfg(kani)]
mod kani_harnesses {
    use ef_format_ruleset_engine::WUBRG_COLOR_MASK_MAX;

    use super::*;

    /// Proves partner 5-bit WUBRG CI union is bounded, commutative, and
    /// monotonic with respect to card subset checks with zero assumption escapes.
    #[kani::proof]
    fn verify_partner_ci_union_and_subset_monotonic() {
        let primary_ci: u8 = kani::any();
        let secondary_ci: u8 = kani::any();
        let has_partner: bool = kani::any();
        let card_ci: u8 = kani::any();

        let union = partner_ci_union_pure(
            primary_ci,
            if has_partner {
                Some(secondary_ci)
            } else {
                None
            },
        );
        assert!(union <= WUBRG_COLOR_MASK_MAX);
        assert!(is_color_identity_subset_pure(primary_ci, union));
        if has_partner {
            assert!(is_color_identity_subset_pure(secondary_ci, union));
            assert!(
                partner_ci_union_pure(primary_ci, Some(secondary_ci))
                    == partner_ci_union_pure(secondary_ci, Some(primary_ci))
            );
        }
        if is_color_identity_subset_pure(card_ci, primary_ci) {
            assert!(is_color_identity_subset_pure(card_ci, union));
        }
    }

    /// Proves basic-land unlimited copy exception, non-basic singleton rule,
    /// and exact 100-card Commander compilation conservation across all symbolic
    /// inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_copy_cap_and_100_card_conservation() {
        let copies: u16 = kani::any();
        let is_basic: bool = kani::any();
        let legal = is_copy_count_legal_pure(copies, is_basic);
        if is_basic {
            assert!(legal);
        } else {
            assert!(legal == (copies <= 1));
        }

        let commanders: usize = kani::any();
        let basics: usize = kani::any();
        let non_basics: usize = kani::any();
        if conservation_total_valid_pure(commanders, basics, non_basics) {
            assert!(commanders == 1 || commanders == 2);
            assert!(commanders + basics + non_basics == COMMANDER_EXACT_DECK_SIZE);
        }
    }
}
