//! Single-pass facet histogram counts for color, card type, mana value, and rarity.

use serde::{Deserialize, Serialize};

use crate::types::{CardType, ColorSet, Rarity, SearchCard};

/// Per-color histogram counts (a multicolor card increments each of its colors plus `multicolor`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorFacets {
    pub white: usize,
    pub blue: usize,
    pub black: usize,
    pub red: usize,
    pub green: usize,
    pub colorless: usize,
    pub multicolor: usize,
}

/// Per-type histogram counts (multi-type cards increment every matching type).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeFacets {
    pub land: usize,
    pub creature: usize,
    pub artifact: usize,
    pub enchantment: usize,
    pub instant: usize,
    pub sorcery: usize,
    pub planeswalker: usize,
    pub battle: usize,
    pub kindred: usize,
    pub saga: usize,
}

/// Per-rarity histogram counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RarityFacets {
    pub common: usize,
    pub uncommon: usize,
    pub rare: usize,
    pub mythic: usize,
}

/// Single-pass facet histogram across all matched cards.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetCounts {
    pub total_matches: usize,
    pub by_color: ColorFacets,
    pub by_type: TypeFacets,
    /// Mana value buckets for `0`, `1`, `2`, `3`, `4`, `5`, `6`, and `7+`.
    pub by_mana_value: [usize; 8],
    pub by_rarity: RarityFacets,
}

impl FacetCounts {
    /// Creates an empty facet histogram.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Accumulates one matched card into all facet histograms in O(1).
    pub fn observe(&mut self, card: &SearchCard) {
        self.total_matches += 1;

        if card.colors.is_empty() {
            self.by_color.colorless += 1;
        } else {
            if card.colors.contains(ColorSet::WHITE) {
                self.by_color.white += 1;
            }
            if card.colors.contains(ColorSet::BLUE) {
                self.by_color.blue += 1;
            }
            if card.colors.contains(ColorSet::BLACK) {
                self.by_color.black += 1;
            }
            if card.colors.contains(ColorSet::RED) {
                self.by_color.red += 1;
            }
            if card.colors.contains(ColorSet::GREEN) {
                self.by_color.green += 1;
            }
            if card.colors.is_multicolor() {
                self.by_color.multicolor += 1;
            }
        }

        for card_type in &card.types {
            match card_type {
                CardType::Land => self.by_type.land += 1,
                CardType::Creature => self.by_type.creature += 1,
                CardType::Artifact => self.by_type.artifact += 1,
                CardType::Enchantment => self.by_type.enchantment += 1,
                CardType::Instant => self.by_type.instant += 1,
                CardType::Sorcery => self.by_type.sorcery += 1,
                CardType::Planeswalker => self.by_type.planeswalker += 1,
                CardType::Battle => self.by_type.battle += 1,
                CardType::Kindred => self.by_type.kindred += 1,
            }
        }
        if card.is_saga() {
            self.by_type.saga += 1;
        }

        let bucket = usize::try_from(card.mana_value).unwrap_or(7).min(7);
        self.by_mana_value[bucket] += 1;

        match card.rarity {
            Rarity::Common => self.by_rarity.common += 1,
            Rarity::Uncommon => self.by_rarity.uncommon += 1,
            Rarity::Rare => self.by_rarity.rare += 1,
            Rarity::Mythic => self.by_rarity.mythic += 1,
        }
    }

    /// Computes facet histograms over a slice of cards in a single pass.
    #[must_use]
    pub fn from_cards(cards: &[SearchCard]) -> Self {
        let mut facets = Self::new();
        for card in cards {
            facets.observe(card);
        }
        facets
    }
}
