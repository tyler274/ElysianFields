//! Wildcard crafting ledger with atomic deck crafting and rollback guarantees.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::decklist::{DeckList, DeckSection};

/// Card print rarity tier reused directly from `ef-hsr-sets`.
pub type Rarity = ef_hsr_sets::CardRarity;

/// Wildcard inventory counts across the four crafting rarity tiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WildcardBalances {
    /// Common wildcards.
    pub common: u32,
    /// Uncommon wildcards.
    pub uncommon: u32,
    /// Rare wildcards.
    pub rare: u32,
    /// Mythic rare wildcards.
    pub mythic: u32,
}

impl WildcardBalances {
    /// Constructs a balance sheet from per-rarity counts.
    #[must_use]
    pub const fn new(common: u32, uncommon: u32, rare: u32, mythic: u32) -> Self {
        Self {
            common,
            uncommon,
            rare,
            mythic,
        }
    }

    /// Returns the balance for `rarity`.
    #[must_use]
    pub const fn get(self, rarity: Rarity) -> u32 {
        match rarity {
            Rarity::Common => self.common,
            Rarity::Uncommon => self.uncommon,
            Rarity::Rare => self.rare,
            Rarity::Mythic => self.mythic,
        }
    }

    /// Sets the balance for `rarity`.
    pub fn set(&mut self, rarity: Rarity, value: u32) {
        match rarity {
            Rarity::Common => self.common = value,
            Rarity::Uncommon => self.uncommon = value,
            Rarity::Rare => self.rare = value,
            Rarity::Mythic => self.mythic = value,
        }
    }

    /// Saturatingly adds `amount` wildcards of `rarity`.
    pub fn add(&mut self, rarity: Rarity, amount: u32) {
        let updated = self.get(rarity).saturating_add(amount);
        self.set(rarity, updated);
    }

    /// Total wildcards across all rarities.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.common
            .saturating_add(self.uncommon)
            .saturating_add(self.rare)
            .saturating_add(self.mythic)
    }
}

/// Summary of missing cards and wildcards required to complete a deck.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MissingDeckCost {
    /// Wildcards needed per rarity tier.
    pub required: WildcardBalances,
    /// Card keys paired with how many copies must be crafted.
    pub missing_cards: BTreeMap<String, u32>,
    /// Total missing card copies across the deck.
    pub total_missing_copies: u32,
}

/// Errors emitted by wildcard crafting operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WildcardError {
    /// Player does not hold enough wildcards of a required rarity.
    #[error("insufficient {rarity:?} wildcards: need {needed}, available {available}")]
    InsufficientWildcards {
        /// Rarity tier that fell short.
        rarity: Rarity,
        /// Required count.
        needed: u32,
        /// Available balance.
        available: u32,
    },
    /// Crafting would exceed the format ownership cap (4 for constructed, 1 for singleton).
    #[error("cannot craft `{card_key}`: owned {owned} + requested exceeds cap {cap}")]
    OwnershipCapExceeded {
        /// Card identifier or name.
        card_key: String,
        /// Copies already owned.
        owned: u32,
        /// Maximum allowed copies.
        cap: u32,
    },
}

/// Tracks wildcard balances and owned card copy counts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WildcardLedger {
    /// Available wildcard counts per rarity.
    pub balances: WildcardBalances,
    /// Owned copy counts keyed by card name/id.
    #[serde(default)]
    pub owned: BTreeMap<String, u32>,
}

impl WildcardLedger {
    /// Creates a ledger with starting wildcard balances and zero owned cards.
    #[must_use]
    pub fn new(balances: WildcardBalances) -> Self {
        Self {
            balances,
            owned: BTreeMap::new(),
        }
    }

    /// Creates a ledger with starting wildcard balances and pre-owned card counts.
    #[must_use]
    pub fn with_owned(balances: WildcardBalances, owned: BTreeMap<String, u32>) -> Self {
        Self { balances, owned }
    }

    /// Returns the number of owned copies of `card_key`.
    #[must_use]
    pub fn owned_copies(&self, card_key: &str) -> u32 {
        self.owned.get(card_key).copied().unwrap_or(0)
    }

    /// Returns the remaining wildcard balance for `rarity`.
    #[must_use]
    pub const fn balance(&self, rarity: Rarity) -> u32 {
        self.balances.get(rarity)
    }

    /// Computes missing card copies and wildcard costs for a deck.
    ///
    /// Caps desired copies per card at `1` when `singleton` is `true`, otherwise `4`.
    #[must_use]
    pub fn compute_missing_cost(
        &self,
        deck: &DeckList,
        singleton: bool,
        rarity_of: &dyn Fn(&str) -> Rarity,
    ) -> MissingDeckCost {
        let cap = if singleton { 1u32 } else { 4u32 };
        let mut desired: BTreeMap<String, u32> = BTreeMap::new();

        for section in [
            DeckSection::Commander,
            DeckSection::Companion,
            DeckSection::Deck,
            DeckSection::Sideboard,
        ] {
            for entry in deck.section(section) {
                let slot = desired.entry(entry.name.clone()).or_insert(0);
                *slot = slot.saturating_add(entry.quantity).min(cap);
            }
        }

        let mut required = WildcardBalances::default();
        let mut missing_cards = BTreeMap::new();
        let mut total_missing_copies = 0u32;

        for (card_key, needed_total) in desired {
            let owned = self.owned_copies(&card_key);
            if needed_total > owned {
                let delta = needed_total - owned;
                let rarity = rarity_of(&card_key);
                required.add(rarity, delta);
                missing_cards.insert(card_key, delta);
                total_missing_copies = total_missing_copies.saturating_add(delta);
            }
        }

        MissingDeckCost {
            required,
            missing_cards,
            total_missing_copies,
        }
    }

    /// Crafts `copies` of `card_key` using wildcards of `rarity`.
    pub fn craft_card(
        &mut self,
        card_key: &str,
        rarity: Rarity,
        copies: u32,
        singleton: bool,
    ) -> Result<(), WildcardError> {
        let cap = if singleton { 1u32 } else { 4u32 };
        let owned = self.owned_copies(card_key);
        if owned.saturating_add(copies) > cap {
            return Err(WildcardError::OwnershipCapExceeded {
                card_key: card_key.to_owned(),
                owned,
                cap,
            });
        }

        let available = self.balances.get(rarity);
        if available < copies {
            return Err(WildcardError::InsufficientWildcards {
                rarity,
                needed: copies,
                available,
            });
        }

        self.balances.set(rarity, available - copies);
        self.owned
            .insert(card_key.to_owned(), owned.saturating_add(copies));
        Ok(())
    }

    /// Atomically crafts every missing card for `deck`.
    ///
    /// If any rarity tier has insufficient wildcards, the ledger is left completely unchanged.
    pub fn craft_missing_for_deck(
        &mut self,
        deck: &DeckList,
        singleton: bool,
        rarity_of: &dyn Fn(&str) -> Rarity,
    ) -> Result<MissingDeckCost, WildcardError> {
        let cost = self.compute_missing_cost(deck, singleton, rarity_of);

        for rarity in [
            Rarity::Common,
            Rarity::Uncommon,
            Rarity::Rare,
            Rarity::Mythic,
        ] {
            let needed = cost.required.get(rarity);
            let available = self.balances.get(rarity);
            if available < needed {
                return Err(WildcardError::InsufficientWildcards {
                    rarity,
                    needed,
                    available,
                });
            }
        }

        for rarity in [
            Rarity::Common,
            Rarity::Uncommon,
            Rarity::Rare,
            Rarity::Mythic,
        ] {
            let needed = cost.required.get(rarity);
            let available = self.balances.get(rarity);
            self.balances.set(rarity, available - needed);
        }

        for (card_key, delta) in &cost.missing_cards {
            let slot = self.owned.entry(card_key.clone()).or_insert(0);
            *slot = slot.saturating_add(*delta);
        }

        Ok(cost)
    }
}
