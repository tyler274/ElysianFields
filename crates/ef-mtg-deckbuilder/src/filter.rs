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
                let type_slot: &mut usize = type_breakdown.entry(primary_type).or_insert(0);
                *type_slot = type_slot.saturating_add(qty);

                if card.is_land() {
                    land_cards = land_cards.saturating_add(qty);
                } else {
                    nonland_cards = nonland_cards.saturating_add(qty);
                    let bucket = (card.mana_value as usize).min(7);
                    mana_curve[bucket] = mana_curve[bucket].saturating_add(qty);
                    mv_sum = mv_sum
                        .saturating_add(u64::from(card.mana_value).saturating_mul(qty as u64));

                    for (&color, &pip_count) in &card.color_pips {
                        let pip_slot: &mut usize = color_pips.entry(color).or_insert(0);
                        *pip_slot =
                            pip_slot.saturating_add((pip_count as usize).saturating_mul(qty));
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

/// One labeled bucket in a live deckbuilder mana-curve histogram.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManaCurveBucket {
    /// Mana-value bucket index (`0..=7`), where `7` represents `7+`.
    pub mana_value_bucket: u8,
    /// Non-land card count in this bucket.
    pub count: usize,
    /// Share of all non-land cards in basis points (`0..=10_000`).
    pub share_bps: u16,
    /// `true` when this bucket is the non-zero mode (ties go to the lowest bucket).
    pub is_peak: bool,
}

/// Ordered WUBRG pip totals, basis-point shares, and color-density counts for a deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorIdentityPipsSummary {
    /// White mana pips (`W`) across non-land cards.
    pub white_pips: usize,
    /// Blue mana pips (`U`) across non-land cards.
    pub blue_pips: usize,
    /// Black mana pips (`B`) across non-land cards.
    pub black_pips: usize,
    /// Red mana pips (`R`) across non-land cards.
    pub red_pips: usize,
    /// Green mana pips (`G`) across non-land cards.
    pub green_pips: usize,
    /// Total colored mana pips summed across non-land cards.
    pub total_colored_pips: usize,
    /// Basis-point share (`0..=10_000`) for each WUBRG color relative to `total_colored_pips`.
    pub pip_share_bps: BTreeMap<Color, u16>,
    /// Union of color identities across all recognized commander and mainboard cards.
    pub active_color_mask: ColorIdentity,
    /// Non-land cards with zero colored mana pips.
    pub colorless_nonland_cards: usize,
    /// Non-land cards with two or more distinct colors in printed pips.
    pub multicolor_nonland_cards: usize,
    /// Land cards recognized in the catalog.
    pub land_cards: usize,
    /// Non-land cards recognized in the catalog.
    pub nonland_cards: usize,
}

/// Combined live deckbuilder analytics preview suitable for instant UI feedback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckAnalyticsPreview {
    /// Base deck analytics report from [`compute_deck_analytics`].
    pub analytics: DeckAnalytics,
    /// Histogram buckets across mana values `0, 1, 2, 3, 4, 5, 6, 7+`.
    pub curve_buckets: [ManaCurveBucket; 8],
    /// Peak (mode) mana-value bucket, or `None` when no non-land cards are present.
    pub peak_mana_value_bucket: Option<u8>,
    /// Ordered WUBRG pip breakdown and color-density summary.
    pub pips_summary: ColorIdentityPipsSummary,
    /// Share of recognized cards that are lands in basis points (`0..=10_000`).
    pub land_share_bps: u16,
    /// Number of card copies in commander + mainboard missing from the catalog snapshot.
    pub unknown_cards: usize,
}

fn ratio_bps(part: usize, whole: usize) -> u16 {
    if whole == 0 {
        return 0;
    }
    let scaled = (part as u128).saturating_mul(10_000);
    (scaled / (whole as u128)).min(10_000) as u16
}

/// Builds 8 mana-curve histogram buckets with basis-point shares and peak detection.
#[must_use]
pub fn build_mana_curve_buckets(
    mana_curve: &[usize; 8],
    nonland_cards: usize,
) -> ([ManaCurveBucket; 8], Option<u8>) {
    let mut peak_idx: Option<usize> = None;
    let mut peak_count = 0usize;
    for (idx, &count) in mana_curve.iter().enumerate() {
        if count > peak_count {
            peak_count = count;
            peak_idx = Some(idx);
        }
    }

    let mut buckets = [ManaCurveBucket {
        mana_value_bucket: 0,
        count: 0,
        share_bps: 0,
        is_peak: false,
    }; 8];
    for (idx, slot) in buckets.iter_mut().enumerate() {
        let count = mana_curve[idx];
        *slot = ManaCurveBucket {
            mana_value_bucket: idx as u8,
            count,
            share_bps: ratio_bps(count, nonland_cards),
            is_peak: peak_idx == Some(idx),
        };
    }

    (buckets, peak_idx.map(|idx| idx as u8))
}

/// Computes WUBRG pip totals, basis-point shares, active color identity mask,
/// and colorless/multicolor non-land counts across commander and mainboard sections.
#[must_use]
pub fn compute_color_identity_pips_summary(
    deck: &DeckList,
    catalog: &CardCatalogSnapshot,
) -> ColorIdentityPipsSummary {
    let mut color_pips = [0usize; 5];
    let mut active_color_mask = ColorIdentity::EMPTY;
    let mut colorless_nonland_cards = 0usize;
    let mut multicolor_nonland_cards = 0usize;
    let mut land_cards = 0usize;
    let mut nonland_cards = 0usize;

    for section in [DeckSection::Commander, DeckSection::Deck] {
        for entry in deck.section(section) {
            let qty = entry.quantity as usize;
            if let Some(card) = catalog.find_by_name(&entry.name) {
                active_color_mask = active_color_mask.union(card.color_identity);
                if card.is_land() {
                    land_cards = land_cards.saturating_add(qty);
                    continue;
                }

                nonland_cards = nonland_cards.saturating_add(qty);
                let mut distinct_colors = 0usize;
                for (idx, color) in Color::ALL.iter().enumerate() {
                    let count = card.color_pips.get(color).copied().unwrap_or(0) as usize;
                    if count > 0 {
                        distinct_colors = distinct_colors.saturating_add(1);
                        color_pips[idx] = color_pips[idx].saturating_add(count.saturating_mul(qty));
                    }
                }
                if distinct_colors == 0 {
                    colorless_nonland_cards = colorless_nonland_cards.saturating_add(qty);
                } else if distinct_colors >= 2 {
                    multicolor_nonland_cards = multicolor_nonland_cards.saturating_add(qty);
                }
            }
        }
    }

    let total_colored_pips = color_pips
        .iter()
        .copied()
        .fold(0usize, usize::saturating_add);
    let mut pip_share_bps = BTreeMap::new();
    for (idx, color) in Color::ALL.iter().copied().enumerate() {
        pip_share_bps.insert(color, ratio_bps(color_pips[idx], total_colored_pips));
    }

    ColorIdentityPipsSummary {
        white_pips: color_pips[0],
        blue_pips: color_pips[1],
        black_pips: color_pips[2],
        red_pips: color_pips[3],
        green_pips: color_pips[4],
        total_colored_pips,
        pip_share_bps,
        active_color_mask,
        colorless_nonland_cards,
        multicolor_nonland_cards,
        land_cards,
        nonland_cards,
    }
}

/// Computes the full live deckbuilder analytics preview for commander + mainboard cards.
#[must_use]
pub fn compute_deck_analytics_preview(
    deck: &DeckList,
    catalog: &CardCatalogSnapshot,
) -> DeckAnalyticsPreview {
    let analytics = compute_deck_analytics(deck, catalog);
    let (curve_buckets, peak_mana_value_bucket) =
        build_mana_curve_buckets(&analytics.mana_curve, analytics.nonland_cards);
    let pips_summary = compute_color_identity_pips_summary(deck, catalog);
    let recognized_cards = analytics.land_cards.saturating_add(analytics.nonland_cards);
    let land_share_bps = ratio_bps(analytics.land_cards, recognized_cards);
    let unknown_cards = analytics.total_cards.saturating_sub(recognized_cards);

    DeckAnalyticsPreview {
        analytics,
        curve_buckets,
        peak_mana_value_bucket,
        pips_summary,
        land_share_bps,
        unknown_cards,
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
