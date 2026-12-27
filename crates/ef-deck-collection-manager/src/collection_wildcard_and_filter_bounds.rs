#![forbid(unsafe_code)]
//! Owned playset caps, duplicate-protection vault progress, wildcard crafting
//! balance conservation, and deterministic collection search filter bounds.
//!
//! Pure integer, zero floating-point math, zero `unsafe`, zero
//! `HashMap`/`HashSet`, zero wall-clock/RNG access, `wasm32`-clean, and
//! strictly pure ASCII.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Standard constructed playset copy ceiling.
pub const CONSTRUCTED_PLAYSET_CAP: u8 = 4;

/// Commander singleton copy ceiling.
pub const COMMANDER_SINGLETON_CAP: u8 = 1;

/// Duplicate vault progress awarded per excess common copy.
pub const VAULT_PROGRESS_COMMON: u32 = 1;
/// Duplicate vault progress awarded per excess uncommon copy.
pub const VAULT_PROGRESS_UNCOMMON: u32 = 3;
/// Duplicate vault progress awarded per excess rare copy.
pub const VAULT_PROGRESS_RARE: u32 = 20;
/// Duplicate vault progress awarded per excess mythic copy.
pub const VAULT_PROGRESS_MYTHIC: u32 = 40;
/// Threshold required to unlock one vault reward bundle.
pub const VAULT_UNLOCK_THRESHOLD: u32 = 1_000;

/// Valid 5-bit WUBRG color-identity mask ceiling (`0b1_1111`).
pub const WUBRG_CI_MASK_MAX: u8 = 0b1_1111;

/// Maximum permitted mana value in validated search filters.
pub const MAX_FILTER_MANA_VALUE: u8 = 20;

/// Maximum permitted set-code length in validated search filters.
pub const MAX_FILTER_SET_CODE_LEN: usize = 8;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const COLLECTION_WILDCARD_KANI_HARNESS_COUNT: usize = 2;

/// Card rarity driving duplicate vault progress and wildcard pool accounting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRarityTier {
    Common,
    Uncommon,
    Rare,
    Mythic,
}

impl CardRarityTier {
    /// Vault progress credited per excess duplicate copy of this rarity.
    #[must_use]
    pub const fn vault_progress_per_dup(self) -> u32 {
        match self {
            Self::Common => VAULT_PROGRESS_COMMON,
            Self::Uncommon => VAULT_PROGRESS_UNCOMMON,
            Self::Rare => VAULT_PROGRESS_RARE,
            Self::Mythic => VAULT_PROGRESS_MYTHIC,
        }
    }
}

/// Format copy cap mode controlling playset/singleton ownership ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckCapMode {
    ConstructedPlayset,
    CommanderSingleton,
}

impl DeckCapMode {
    /// Returns the maximum owned legal copy count (`4` or `1`).
    #[must_use]
    pub const fn copy_cap(self) -> u8 {
        match self {
            Self::ConstructedPlayset => CONSTRUCTED_PLAYSET_CAP,
            Self::CommanderSingleton => COMMANDER_SINGLETON_CAP,
        }
    }
}

/// Pure duplicate-protection kernel: caps owned copies and routes excess to vault.
///
/// Returns `(new_owned, overflow_duplicates, new_vault_progress)`.
#[must_use]
pub const fn apply_copy_with_vault_pure(
    owned: u8,
    added: u8,
    cap: u8,
    vault_progress: u32,
    progress_per_dup: u32,
) -> (u8, u8, u32) {
    let total = (owned as u16) + (added as u16);
    let cap_u16 = cap as u16;
    if total <= cap_u16 {
        (total as u8, 0, vault_progress)
    } else {
        let overflow = (total - cap_u16) as u8;
        let gained = (overflow as u32).saturating_mul(progress_per_dup);
        (cap, overflow, vault_progress.saturating_add(gained))
    }
}

/// Wildcard inventory balances across all four rarity tiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WildcardBalances {
    pub common: u32,
    pub uncommon: u32,
    pub rare: u32,
    pub mythic: u32,
}

impl WildcardBalances {
    /// Reads balance for the given rarity tier.
    #[must_use]
    pub const fn get(self, rarity: CardRarityTier) -> u32 {
        match rarity {
            CardRarityTier::Common => self.common,
            CardRarityTier::Uncommon => self.uncommon,
            CardRarityTier::Rare => self.rare,
            CardRarityTier::Mythic => self.mythic,
        }
    }

    /// Sets balance for the given rarity tier.
    pub fn set(&mut self, rarity: CardRarityTier, value: u32) {
        match rarity {
            CardRarityTier::Common => self.common = value,
            CardRarityTier::Uncommon => self.uncommon = value,
            CardRarityTier::Rare => self.rare = value,
            CardRarityTier::Mythic => self.mythic = value,
        }
    }

    /// Exact sum across all rarity pools as `u128`.
    #[must_use]
    pub const fn total(self) -> u128 {
        (self.common as u128)
            + (self.uncommon as u128)
            + (self.rare as u128)
            + (self.mythic as u128)
    }
}

/// Validation errors returned by wildcard crafting and filter bounds checks.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
pub enum WildcardCraftError {
    #[error("insufficient {rarity:?} wildcards: available {available} < required {required}")]
    InsufficientWildcards {
        rarity: CardRarityTier,
        available: u32,
        required: u32,
    },
    #[error("craft request for card {card_id} exceeds copy cap {cap}: {owned} + {requested}")]
    PlaysetCapExceeded {
        card_id: u64,
        owned: u8,
        requested: u8,
        cap: u8,
    },
    #[error("invalid mana value filter range [{min_mv}, {max_mv}] (max {MAX_FILTER_MANA_VALUE})")]
    InvalidManaValueRange { min_mv: u8, max_mv: u8 },
    #[error("invalid WUBRG color-identity mask 0x{mask:02x} (allowed 0x00..=0x1f)")]
    InvalidColorIdentityMask { mask: u8 },
    #[error("set code length {len} outside 1..={MAX_FILTER_SET_CODE_LEN}")]
    InvalidSetCodeLength { len: usize },
    #[error("set code filter must contain strictly printable ASCII")]
    SetCodeNotAscii,
}

/// Pure scalar wildcard crafting kernel enforcing copy cap and non-negative balance.
#[must_use]
pub const fn craft_scalar_pure(
    available: u32,
    owned: u8,
    craft_qty: u8,
    cap: u8,
) -> Option<(u8, u32)> {
    let next_owned = (owned as u16) + (craft_qty as u16);
    if next_owned > (cap as u16) {
        return None;
    }
    let cost = craft_qty as u32;
    if available < cost {
        return None;
    }
    Some((next_owned as u8, available - cost))
}

/// Crafts `craft_qty` copies using wildcards of `rarity`, failing closed without
/// mutating `balances` on insufficient funds or copy-cap violations.
///
/// # Errors
///
/// Returns [`WildcardCraftError`] if the copy cap or wildcard balance is exceeded.
pub fn craft_with_wildcards(
    balances: &mut WildcardBalances,
    rarity: CardRarityTier,
    card_id: u64,
    owned: u8,
    craft_qty: u8,
    mode: DeckCapMode,
) -> Result<(u8, WildcardBalances), WildcardCraftError> {
    let cap = mode.copy_cap();
    let next_owned_u16 = u16::from(owned) + u16::from(craft_qty);
    if next_owned_u16 > u16::from(cap) {
        return Err(WildcardCraftError::PlaysetCapExceeded {
            card_id,
            owned,
            requested: craft_qty,
            cap,
        });
    }
    let available = balances.get(rarity);
    let required = u32::from(craft_qty);
    if available < required {
        return Err(WildcardCraftError::InsufficientWildcards {
            rarity,
            available,
            required,
        });
    }
    let (new_owned, new_bal) =
        craft_scalar_pure(available, owned, craft_qty, cap).unwrap_or((owned, available));
    balances.set(rarity, new_bal);
    Ok((new_owned, *balances))
}

/// Deterministic bounded collection search filter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionSearchFilter {
    pub min_mv: u8,
    pub max_mv: u8,
    pub allowed_ci_mask: u8,
    pub rarity: Option<CardRarityTier>,
    pub set_code: Option<String>,
}

/// Minimal filterable card record evaluated by [`filter_collection_records`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterableCardRecord {
    pub card_id: u64,
    pub mana_value: u8,
    pub color_identity_mask: u8,
    pub rarity: CardRarityTier,
    pub set_code: String,
}

/// Pure mana-value range and 5-bit WUBRG subset predicate shared with Kani proofs.
#[must_use]
pub const fn card_matches_mv_and_ci_pure(
    card_mv: u8,
    card_ci: u8,
    min_mv: u8,
    max_mv: u8,
    allowed_ci: u8,
) -> bool {
    min_mv <= max_mv
        && max_mv <= MAX_FILTER_MANA_VALUE
        && card_mv >= min_mv
        && card_mv <= max_mv
        && card_ci <= WUBRG_CI_MASK_MAX
        && allowed_ci <= WUBRG_CI_MASK_MAX
        && (card_ci & !allowed_ci) == 0
}

/// Validates bounded mana value range, 5-bit WUBRG mask, and ASCII set code.
///
/// # Errors
///
/// Returns [`WildcardCraftError`] when any filter constraint is invalid.
pub fn validate_search_filter(filter: &CollectionSearchFilter) -> Result<(), WildcardCraftError> {
    if filter.min_mv > filter.max_mv || filter.max_mv > MAX_FILTER_MANA_VALUE {
        return Err(WildcardCraftError::InvalidManaValueRange {
            min_mv: filter.min_mv,
            max_mv: filter.max_mv,
        });
    }
    if filter.allowed_ci_mask > WUBRG_CI_MASK_MAX {
        return Err(WildcardCraftError::InvalidColorIdentityMask {
            mask: filter.allowed_ci_mask,
        });
    }
    if let Some(code) = filter.set_code.as_deref() {
        if code.is_empty() || code.len() > MAX_FILTER_SET_CODE_LEN {
            return Err(WildcardCraftError::InvalidSetCodeLength { len: code.len() });
        }
        if !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(WildcardCraftError::SetCodeNotAscii);
        }
    }
    Ok(())
}

/// Filters collection records deterministically, returning sorted unique card IDs.
///
/// # Errors
///
/// Returns [`WildcardCraftError`] if the filter itself violates bounds.
pub fn filter_collection_records(
    records: &[FilterableCardRecord],
    filter: &CollectionSearchFilter,
) -> Result<Vec<u64>, WildcardCraftError> {
    validate_search_filter(filter)?;
    let mut matched = BTreeSet::new();
    for rec in records {
        if !card_matches_mv_and_ci_pure(
            rec.mana_value,
            rec.color_identity_mask,
            filter.min_mv,
            filter.max_mv,
            filter.allowed_ci_mask,
        ) {
            continue;
        }
        if let Some(rarity) = filter.rarity
            && rec.rarity != rarity
        {
            continue;
        }
        if let Some(ref set_code) = filter.set_code
            && !rec.set_code.eq_ignore_ascii_case(set_code)
        {
            continue;
        }
        matched.insert(rec.card_id);
    }
    Ok(matched.into_iter().collect())
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// wildcard crafting enforces playset/singleton caps and strictly conserves
    /// balances without underflow or overflow.
    #[kani::proof]
    fn proof_wildcard_craft_conserves_balance_and_caps_playset() {
        let available: u32 = kani::any();
        let owned: u8 = kani::any();
        let craft_qty: u8 = kani::any();
        let is_commander: bool = kani::any();
        let cap = if is_commander {
            COMMANDER_SINGLETON_CAP
        } else {
            CONSTRUCTED_PLAYSET_CAP
        };

        match craft_scalar_pure(available, owned, craft_qty, cap) {
            Some((next_owned, next_bal)) => {
                assert!(next_owned <= cap);
                assert!(u16::from(next_owned) == u16::from(owned) + u16::from(craft_qty));
                assert!(u64::from(next_bal) + u64::from(craft_qty) == u64::from(available));
            }
            None => {
                assert!(
                    u16::from(owned) + u16::from(craft_qty) > u16::from(cap)
                        || available < u32::from(craft_qty)
                );
            }
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// search filter mana-value and WUBRG color-identity subset checks accept
    /// only bounded, off-color-free cards.
    #[kani::proof]
    fn proof_filter_mv_and_ci_subset_sound() {
        let card_mv: u8 = kani::any();
        let card_ci: u8 = kani::any();
        let min_mv: u8 = kani::any();
        let max_mv: u8 = kani::any();
        let allowed_ci: u8 = kani::any();

        if card_matches_mv_and_ci_pure(card_mv, card_ci, min_mv, max_mv, allowed_ci) {
            assert!(min_mv <= max_mv && max_mv <= MAX_FILTER_MANA_VALUE);
            assert!(card_mv >= min_mv && card_mv <= max_mv);
            assert!(card_ci <= WUBRG_CI_MASK_MAX && allowed_ci <= WUBRG_CI_MASK_MAX);
            assert!((card_ci & !allowed_ci) == 0);
        }
    }
}
