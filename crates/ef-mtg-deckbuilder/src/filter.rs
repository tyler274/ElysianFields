//! Deckbuilder query/filter engine and deck mana-curve analytics.

use std::collections::BTreeMap;

use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::decklist::{CardCatalogSnapshot, CatalogCardEntry, DeckList, DeckSection};
use crate::wildcards::Rarity;

/// Comparison mode when filtering by colors or color identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMatchMode {
    /// Matches cards sharing at least one color with the filter (or colorless when empty).
    #[default]
    Any,
    /// Matches cards whose colors/identity are a subset of the filter.
    SubsetOf,
    /// Matches cards whose colors/identity exactly equal the filter.
    Exact,
}

/// Composable filter specification for querying a catalog slice.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeckQueryFilter {
    /// Optional color or color-identity mask to filter against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<ColorIdentity>,
    /// Matching semantics for `colors`.
    #[serde(default)]
    pub color_match_mode: ColorMatchMode,
    /// When `true`, compare against `color_identity`; otherwise compare against printed `colors`.
    #[serde(default)]
    pub match_color_identity: bool,
    /// Inclusive minimum mana value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_mana_value: Option<u32>,
    /// Inclusive maximum mana value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mana_value: Option<u32>,
    /// Allowed rarities (empty matches all rarities).
    #[serde(default)]
    pub rarities: Vec<Rarity>,
    /// Case-insensitive substring matched against `type_line`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_type: Option<String>,
    /// Case-insensitive tag matched against HSR `path_tag`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_tag: Option<String>,
    /// Case-insensitive exact match against `set_code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Case-insensitive substring matched against card `name` or `oracle_text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// Filters `cards` according to `filter`, preserving input order.
#[must_use]
pub fn filter_cards<'a>(
    cards: &'a [CatalogCardEntry],
    filter: &DeckQueryFilter,
) -> Vec<&'a CatalogCardEntry> {
    cards
        .iter()
        .filter(|card| matches_filter(card, filter))
        .collect()
}

fn matches_filter(card: &CatalogCardEntry, filter: &DeckQueryFilter) -> bool {
    if let Some(target) = filter.colors {
        let actual = if filter.match_color_identity {
            card.color_identity
        } else {
            card.colors
        };
        let color_ok = match filter.color_match_mode {
            ColorMatchMode::Any => {
                if target.is_empty() {
                    actual.is_empty()
                } else {
                    (actual.bits() & target.bits()) != 0
                }
            }
            ColorMatchMode::SubsetOf => actual.is_subset_of(target),
            ColorMatchMode::Exact => actual == target,
        };
        if !color_ok {
            return false;
        }
    }

    if let Some(min_mv) = filter.min_mana_value
        && card.mana_value < min_mv
    {
        return false;
    }

    if let Some(max_mv) = filter.max_mana_value
        && card.mana_value > max_mv
    {
        return false;
    }

    if !filter.rarities.is_empty() && !filter.rarities.contains(&card.rarity) {
        return false;
    }

    if let Some(card_type) = &filter.card_type {
        let needle = card_type.trim().to_ascii_lowercase();
        if !needle.is_empty() && !card.type_line.to_ascii_lowercase().contains(&needle) {
            return false;
        }
    }

    if let Some(path_tag) = &filter.path_tag {
        let needle = path_tag.trim().to_ascii_lowercase();
        if !needle.is_empty() {
            let matches_path = card
                .path_tag
                .as_deref()
                .is_some_and(|tag| tag.to_ascii_lowercase().contains(&needle));
            if !matches_path {
                return false;
            }
        }
    }

    if let Some(set_code) = &filter.set_code {
        let needle = set_code.trim();
        if !needle.is_empty() && !card.set_code.eq_ignore_ascii_case(needle) {
            return false;
        }
    }

    if let Some(text) = &filter.text {
        let needle = text.trim().to_ascii_lowercase();
        if !needle.is_empty() {
            let in_name = card.name.to_ascii_lowercase().contains(&needle);
            let in_oracle = card.oracle_text.to_ascii_lowercase().contains(&needle);
            if !in_name && !in_oracle {
                return false;
            }
        }
    }

    true
}

/// Summary analytics computed over a deck's commander + mainboard cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckAnalytics {
    /// Total cards counted (commander + mainboard).
    pub total_cards: usize,
    /// Non-land card count.
    pub nonland_cards: usize,
    /// Land card count.
    pub land_cards: usize,
    /// Mana curve histogram for non-land cards across buckets `0, 1, 2, 3, 4, 5, 6, 7+`.
    pub mana_curve: [usize; 8],
    /// Colored mana pip counts summed across all non-land cards.
    pub color_pips: BTreeMap<Color, usize>,
    /// Card counts grouped by primary card type.
    pub type_breakdown: BTreeMap<String, usize>,
    /// Mean mana value across non-land cards (`0.0` when `nonland_cards == 0`).
    pub average_mana_value: f64,
}

/// Computes mana curve, pip counts, type breakdown, and average mana value for a deck.
#[must_use]
pub fn compute_deck_analytics(deck: &DeckList, catalog: &CardCatalogSnapshot) -> DeckAnalytics {
    let mut total_cards = 0usize;
    let mut nonland_cards = 0usize;
    let mut land_cards = 0usize;
    let mut mana_curve = [0usize; 8];
    let mut mv_sum = 0u64;
    let mut color_pips = BTreeMap::new();
    let mut type_breakdown = BTreeMap::new();

    for section in [DeckSection::Commander, DeckSection::Deck] {
        for entry in deck.section(section) {
            let qty = entry.quantity as usize;
            total_cards = total_cards.saturating_add(qty);

            if let Some(card) = catalog.find_by_name(&entry.name) {
                let primary_type = extract_primary_type(&card.type_line);
                *type_breakdown.entry(primary_type).or_insert(0) += qty;

                if card.is_land() {
                    land_cards = land_cards.saturating_add(qty);
                } else {
                    nonland_cards = nonland_cards.saturating_add(qty);
                    let bucket = (card.mana_value as usize).min(7);
                    mana_curve[bucket] = mana_curve[bucket].saturating_add(qty);
                    mv_sum = mv_sum.saturating_add(u64::from(card.mana_value) * qty as u64);

                    for (&color, &pip_count) in &card.color_pips {
                        *color_pips.entry(color).or_insert(0) += pip_count as usize * qty;
                    }
                }
            }
        }
    }

    let average_mana_value = if nonland_cards == 0 {
        0.0
    } else {
        mv_sum as f64 / nonland_cards as f64
    };

    DeckAnalytics {
        total_cards,
        nonland_cards,
        land_cards,
        mana_curve,
        color_pips,
        type_breakdown,
        average_mana_value,
    }
}

fn extract_primary_type(type_line: &str) -> String {
    let left = type_line.split('\u{2014}').next().unwrap_or(type_line);
    let left = left.split('-').next().unwrap_or(left);
    for candidate in [
        "Creature",
        "Instant",
        "Sorcery",
        "Artifact",
        "Enchantment",
        "Planeswalker",
        "Battle",
        "Land",
    ] {
        if left
            .split_whitespace()
            .any(|tok| tok.eq_ignore_ascii_case(candidate))
        {
            return candidate.to_owned();
        }
    }
    "Other".to_owned()
}
