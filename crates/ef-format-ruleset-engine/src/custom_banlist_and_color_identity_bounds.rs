//! Pure-integer Commander 100-card singleton enforcement, 5-bit WUBRG
//! color-identity subset checks, and lobby-admin Rule-0 custom banlist
//! allow/deny override precedence with fail-closed conflict resolution.
//!
//! Pure-Rust, zero-Bevy, pure integer, `#![forbid(unsafe_code)]`,
//! `wasm32`-clean, zero floats, zero unordered maps/time/PRNG, pure ASCII,
//! zero new local hash helpers, zero duplicate visibility enums.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Exact required Commander deck size including commander(s).
pub const COMMANDER_EXACT_DECK_SIZE: usize = 100;
/// Five-bit WUBRG color-identity mask ceiling (`0b1_1111 = 31`).
pub const WUBRG_COLOR_MASK_MAX: u8 = 0x1F;
/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const CUSTOM_BANLIST_CI_KANI_HARNESS_COUNT: usize = 2;

/// Masks an arbitrary byte down to the canonical 5-bit WUBRG color identity.
#[must_use]
pub const fn normalize_wubrg_mask_pure(raw_mask: u8) -> u8 {
    raw_mask & WUBRG_COLOR_MASK_MAX
}

/// Returns the offending WUBRG color bits present on a card but absent from its commander(s).
#[must_use]
pub const fn offending_color_bits_pure(card_ci_mask: u8, commander_ci_mask: u8) -> u8 {
    normalize_wubrg_mask_pure(card_ci_mask) & !normalize_wubrg_mask_pure(commander_ci_mask)
}

/// Returns `true` iff `card_ci_mask` is a subset of `commander_ci_mask` over WUBRG bits.
#[must_use]
pub const fn is_color_identity_subset_pure(card_ci_mask: u8, commander_ci_mask: u8) -> bool {
    offending_color_bits_pure(card_ci_mask, commander_ci_mask) == 0
}

/// Errors returned by Commander deck validation or Rule-0 banlist override checks.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum CommanderValidationError {
    #[error("Commander deck has {total} cards; expected exactly {expected}")]
    InvalidDeckSize { total: usize, expected: usize },
    #[error("Commander deck must designate 1 or 2 commanders, got {count}")]
    InvalidCommanderCount { count: usize },
    #[error("non-basic card {card_id} violates singleton rule with {copies} copies")]
    SingletonViolation { card_id: u32, copies: u16 },
    #[error(
        "card {card_id} violates commander color identity (offending mask={offending_mask:#04x})"
    )]
    ColorIdentityViolation { card_id: u32, offending_mask: u8 },
}

/// One card entry evaluated during Commander 100-card singleton + CI validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderDeckCardEntry {
    pub card_id: u32,
    pub quantity: u8,
    pub color_identity_mask: u8,
    pub is_basic_land: bool,
    pub is_commander: bool,
}

/// Validates exact 100-card Commander deck size, 1 or 2 commanders, non-basic
/// singleton uniqueness, and 5-bit WUBRG color-identity subset membership.
pub fn validate_commander_100_singleton_and_ci(
    entries: &[CommanderDeckCardEntry],
) -> Result<u8, CommanderValidationError> {
    let mut total_cards = 0usize;
    let mut commander_count = 0usize;
    let mut commander_ci_mask = 0u8;
    let mut counts: BTreeMap<u32, (u16, bool)> = BTreeMap::new();

    for entry in entries {
        let qty = usize::from(entry.quantity);
        if qty == 0 {
            continue;
        }
        total_cards = total_cards.saturating_add(qty);
        if entry.is_commander {
            commander_count = commander_count.saturating_add(qty);
            commander_ci_mask |= normalize_wubrg_mask_pure(entry.color_identity_mask);
        }
        let slot = counts
            .entry(entry.card_id)
            .or_insert((0, entry.is_basic_land));
        slot.0 = slot.0.saturating_add(u16::from(entry.quantity));
        slot.1 = slot.1 && entry.is_basic_land;
    }

    if commander_count != 1 && commander_count != 2 {
        return Err(CommanderValidationError::InvalidCommanderCount {
            count: commander_count,
        });
    }
    if total_cards != COMMANDER_EXACT_DECK_SIZE {
        return Err(CommanderValidationError::InvalidDeckSize {
            total: total_cards,
            expected: COMMANDER_EXACT_DECK_SIZE,
        });
    }

    for (&card_id, &(copies, is_basic)) in &counts {
        if !is_basic && copies > 1 {
            return Err(CommanderValidationError::SingletonViolation { card_id, copies });
        }
    }

    for entry in entries {
        if entry.quantity == 0 {
            continue;
        }
        let offending = offending_color_bits_pure(entry.color_identity_mask, commander_ci_mask);
        if offending != 0 {
            return Err(CommanderValidationError::ColorIdentityViolation {
                card_id: entry.card_id,
                offending_mask: offending,
            });
        }
    }

    Ok(commander_ci_mask)
}

/// Flags describing one card's standard and lobby-admin Rule-0 banlist state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BanlistOverrideFlags {
    pub standard_banned: bool,
    pub admin_allowlisted: bool,
    pub admin_denylisted: bool,
}

/// Effective legality resolution under Rule-0 allowlist/denylist precedence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanlistOverrideDecision {
    Legal,
    BannedStandard,
    AllowedAdminOverride,
    BannedAdminOverride,
    ConflictFailClosed,
}

/// Resolves Rule-0 banlist override precedence deterministically.
///
/// Precedence:
/// 1. Simultaneous allowlist + denylist -> `ConflictFailClosed` (not playable).
/// 2. Admin denylist -> `BannedAdminOverride`.
/// 3. Admin allowlist -> `AllowedAdminOverride`.
/// 4. Standard banlist -> `BannedStandard`.
/// 5. Otherwise -> `Legal`.
#[must_use]
pub const fn resolve_rule0_banlist_override_pure(
    flags: BanlistOverrideFlags,
) -> BanlistOverrideDecision {
    if flags.admin_allowlisted && flags.admin_denylisted {
        BanlistOverrideDecision::ConflictFailClosed
    } else if flags.admin_denylisted {
        BanlistOverrideDecision::BannedAdminOverride
    } else if flags.admin_allowlisted {
        BanlistOverrideDecision::AllowedAdminOverride
    } else if flags.standard_banned {
        BanlistOverrideDecision::BannedStandard
    } else {
        BanlistOverrideDecision::Legal
    }
}

/// Returns `true` iff `decision` permits playing the card.
#[must_use]
pub const fn is_card_playable_under_override(decision: BanlistOverrideDecision) -> bool {
    matches!(
        decision,
        BanlistOverrideDecision::Legal | BanlistOverrideDecision::AllowedAdminOverride
    )
}

/// Evaluates `card_id` against standard bans and lobby-admin allow/deny sets.
#[must_use]
pub fn evaluate_card_banlist_override(
    card_id: u32,
    standard_bans: &BTreeSet<u32>,
    admin_allow: &BTreeSet<u32>,
    admin_deny: &BTreeSet<u32>,
) -> BanlistOverrideDecision {
    resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
        standard_banned: standard_bans.contains(&card_id),
        admin_allowlisted: admin_allow.contains(&card_id),
        admin_denylisted: admin_deny.contains(&card_id),
    })
}

#[cfg(kani)]
mod kani_harnesses {
    use super::*;

    /// Proves 5-bit WUBRG color-identity subset soundness, reflexivity, and
    /// colorless inclusion across all symbolic inputs with zero assumption escapes.
    #[kani::proof]
    fn verify_wubrg_color_identity_subset_and_offending_bits() {
        let card_ci: u8 = kani::any();
        let cmdr_ci: u8 = kani::any();
        let offending = offending_color_bits_pure(card_ci, cmdr_ci);
        assert!(offending <= WUBRG_COLOR_MASK_MAX);
        assert!(is_color_identity_subset_pure(card_ci, cmdr_ci) == (offending == 0));
        assert!(is_color_identity_subset_pure(0, cmdr_ci));
        assert!(is_color_identity_subset_pure(cmdr_ci, cmdr_ci));
    }

    /// Proves deterministic Rule-0 banlist allow/deny override precedence and
    /// fail-closed conflict resolution across all symbolic flags with zero
    /// assumption escapes.
    #[kani::proof]
    fn verify_rule0_banlist_override_precedence_and_fail_closed() {
        let standard_banned: bool = kani::any();
        let admin_allowlisted: bool = kani::any();
        let admin_denylisted: bool = kani::any();
        let decision = resolve_rule0_banlist_override_pure(BanlistOverrideFlags {
            standard_banned,
            admin_allowlisted,
            admin_denylisted,
        });
        let playable = is_card_playable_under_override(decision);

        if admin_allowlisted && admin_denylisted {
            assert!(decision == BanlistOverrideDecision::ConflictFailClosed);
            assert!(!playable);
        } else if admin_denylisted {
            assert!(decision == BanlistOverrideDecision::BannedAdminOverride);
            assert!(!playable);
        } else if admin_allowlisted {
            assert!(decision == BanlistOverrideDecision::AllowedAdminOverride);
            assert!(playable);
        } else if standard_banned {
            assert!(decision == BanlistOverrideDecision::BannedStandard);
            assert!(!playable);
        } else {
            assert!(decision == BanlistOverrideDecision::Legal);
            assert!(playable);
        }
    }
}
