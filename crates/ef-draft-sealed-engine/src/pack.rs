//! Deterministic seeded 15-card booster collation across HSR planar sets and MTG archetypes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_hsr_planar_expansion::{ExpansionCardRecord, ExpansionSetCode, build_hsr_planar_expansion};
use ef_hsr_sets::{CardRarity, CardRole, PathIdentity, PenaconyCardRecord, all_hsr_card_records};
use ef_mtg_cards::{CardType, evergreen_staples, parse_mana_cost};
use ef_mtg_catalog_scale::all_layouts_sample;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, CatalogCardEntry, MulliganSplitMixExt, SplitMix64};
use serde::{Deserialize, Serialize};

use crate::error::DraftEngineError;

/// Standard Booster Pack size (1 Rare/Mythic + 3 Uncommon + 10 Common + 1 Land/Wildcard).
pub const STANDARD_PACK_SIZE: usize = 15;

/// Number of Rare or Mythic Rare slots per standard booster pack.
pub const PACK_RARE_MYTHIC_SLOTS: usize = 1;

/// Number of Uncommon slots per standard booster pack.
pub const PACK_UNCOMMON_SLOTS: usize = 3;

/// Number of Common slots per standard booster pack.
pub const PACK_COMMON_SLOTS: usize = 10;

/// Number of Land or Wildcard slots per standard booster pack.
pub const PACK_LAND_WILDCARD_SLOTS: usize = 1;

/// Odds denominator for upgrading the Rare slot to Mythic Rare (`1` in `8` packs).
pub const MYTHIC_ODDS_DENOMINATOR: u64 = 8;

/// One of the five Magic colors in canonical WUBRG order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftColor {
    /// White (`W`).
    White,
    /// Blue (`U`).
    Blue,
    /// Black (`B`).
    Black,
    /// Red (`R`).
    Red,
    /// Green (`G`).
    Green,
}

impl DraftColor {
    /// All five colors in canonical WUBRG order.
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];

    /// Single-letter mana symbol code.
    #[must_use]
    pub const fn as_code(self) -> char {
        match self {
            Self::White => 'W',
            Self::Blue => 'U',
            Self::Black => 'B',
            Self::Red => 'R',
            Self::Green => 'G',
        }
    }

    /// Bit flag matching `ef-mtg-rules::ColorIdentity` encoding.
    #[must_use]
    pub const fn bit(self) -> u8 {
        match self {
            Self::White => 1 << 0,
            Self::Blue => 1 << 1,
            Self::Black => 1 << 2,
            Self::Red => 1 << 3,
            Self::Green => 1 << 4,
        }
    }

    /// Canonical basic land name for this color.
    #[must_use]
    pub const fn basic_land_name(self) -> &'static str {
        match self {
            Self::White => "Plains",
            Self::Blue => "Island",
            Self::Black => "Swamp",
            Self::Red => "Mountain",
            Self::Green => "Forest",
        }
    }

    /// Canonical basic land identifier for this color.
    #[must_use]
    pub const fn basic_land_id(self) -> &'static str {
        match self {
            Self::White => "basic-plains",
            Self::Blue => "basic-island",
            Self::Black => "basic-swamp",
            Self::Red => "basic-mountain",
            Self::Green => "basic-forest",
        }
    }

    /// Parses a single uppercase or lowercase WUBRG code character.
    #[must_use]
    pub const fn from_char(ch: char) -> Option<Self> {
        match ch {
            'W' | 'w' => Some(Self::White),
            'U' | 'u' => Some(Self::Blue),
            'B' | 'b' => Some(Self::Black),
            'R' | 'r' => Some(Self::Red),
            'G' | 'g' => Some(Self::Green),
            _ => None,
        }
    }

    /// Lowercase serde key matching `ef-mtg-rules::Color`.
    #[must_use]
    pub const fn serde_key(self) -> &'static str {
        match self {
            Self::White => "white",
            Self::Blue => "blue",
            Self::Black => "black",
            Self::Red => "red",
            Self::Green => "green",
        }
    }
}

impl fmt::Display for DraftColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_code())
    }
}

/// Compact 5-bit color identity mask compatible with `ef-mtg-rules::ColorIdentity`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct ColorMask(u8);

impl ColorMask {
    /// Colorless mask containing no color bits.
    pub const EMPTY: Self = Self(0);

    /// Creates a mask from a single [`DraftColor`].
    #[must_use]
    pub const fn from_color(color: DraftColor) -> Self {
        Self(color.bit())
    }

    /// Creates a mask from a slice of colors.
    #[must_use]
    pub fn from_colors(colors: &[DraftColor]) -> Self {
        let mut bits = 0u8;
        for &c in colors {
            bits |= c.bit();
        }
        Self(bits)
    }

    /// Parses a `ColorIdentity::Display` string such as `"WU"`, `"BRG"`, or `"C"`.
    #[must_use]
    pub fn from_display_str(raw: &str) -> Self {
        let mut bits = 0u8;
        for ch in raw.chars() {
            if let Some(color) = DraftColor::from_char(ch) {
                bits |= color.bit();
            }
        }
        Self(bits)
    }

    /// Returns the raw 5-bit representation.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if no color bits are set.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns `true` if `color` is set in this mask.
    #[must_use]
    pub const fn contains(self, color: DraftColor) -> bool {
        (self.0 & color.bit()) != 0
    }

    /// Returns the union of two masks.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns the intersection of two masks.
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Returns `true` if all colors in `self` are also present in `other`.
    #[must_use]
    pub const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }

    /// Number of distinct colors present in this mask.
    #[must_use]
    pub const fn count(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Returns the colors present in canonical WUBRG order.
    #[must_use]
    pub fn colors(self) -> Vec<DraftColor> {
        DraftColor::ALL
            .into_iter()
            .filter(|&c| self.contains(c))
            .collect()
    }

    /// All ten canonical two-color pairs.
    pub const ALL_PAIRS: [Self; 10] = [
        Self(DraftColor::White.bit() | DraftColor::Blue.bit()),
        Self(DraftColor::Blue.bit() | DraftColor::Black.bit()),
        Self(DraftColor::Black.bit() | DraftColor::Red.bit()),
        Self(DraftColor::Red.bit() | DraftColor::Green.bit()),
        Self(DraftColor::Green.bit() | DraftColor::White.bit()),
        Self(DraftColor::White.bit() | DraftColor::Black.bit()),
        Self(DraftColor::Blue.bit() | DraftColor::Red.bit()),
        Self(DraftColor::Black.bit() | DraftColor::Green.bit()),
        Self(DraftColor::Red.bit() | DraftColor::White.bit()),
        Self(DraftColor::Green.bit() | DraftColor::Blue.bit()),
    ];
}

impl fmt::Display for ColorMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("C");
        }
        for color in DraftColor::ALL {
            if self.contains(color) {
                write!(f, "{color}")?;
            }
        }
        Ok(())
    }
}

/// Booster slot assignment for a collated card instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackSlot {
    /// Rare or Mythic Rare slot (1 per pack).
    RareMythic,
    /// Uncommon slot (3 per pack).
    Uncommon,
    /// Common slot (10 per pack).
    Common,
    /// Land or wildcard slot (1 per pack).
    LandWildcard,
}

/// Controls how collation behaves when a pool lacks distinct cards for a rarity slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollationPolicy {
    /// Fail fast if the pool does not contain enough cards for any required slot.
    Strict,
    /// Fill missing rarity slots deterministically from adjacent rarities / full pool.
    #[default]
    FallbackFromPool,
}

/// Source taxonomy for a [`CardPool`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolSource {
    /// Base 356-card HSR full-descriptor catalog (`PEN`, `PE2`, `XLU`, `AMP`, `HSS`, `JVI`).
    HsrFullCatalog,
    /// 60-card HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`).
    HsrPlanarExpansion,
    /// Single 15-card HSR planar expansion set.
    HsrPlanarSet {
        /// Expansion set code.
        set_code: String,
    },
    /// Unified 416-card HSR catalog (`HsrFullCatalog` + `HsrPlanarExpansion`).
    HsrCombined,
    /// MTG evergreen staples + 23-layout archetype sample.
    MtgArchetypeMix,
    /// Combined HSR + MTG draft cube.
    CombinedHsrAndMtg,
    /// Caller-supplied custom card pool.
    Custom {
        /// Human-readable pool label.
        label: String,
    },
}

/// Normalized template for a single printable card in a draft or sealed pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCardTemplate {
    /// Stable card definition identifier.
    pub card_id: String,
    /// Display name.
    pub name: String,
    /// Uppercase set code (e.g., `PEN`, `BLB`, `CAT`).
    pub set_code: String,
    /// Optional collector number string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
    /// Five-color identity bitmask.
    pub color_mask: ColorMask,
    /// Colored pip counts per color for curve/land-suggestion weighting.
    #[serde(default)]
    pub color_pips: BTreeMap<DraftColor, u32>,
    /// Mana value (converted mana cost).
    pub mana_value: u32,
    /// Printed rarity tier.
    pub rarity: CardRarity,
    /// Full printed type line.
    pub type_line: String,
    /// Rules / oracle text.
    pub oracle_text: String,
    /// Optional HSR Path identity label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_tag: Option<String>,
    /// Whether this card is any kind of land.
    pub is_land: bool,
    /// Whether this card is a basic land.
    pub is_basic_land: bool,
    /// Whether this card is legendary.
    pub is_legendary: bool,
    /// Heuristic limited evaluation rating (`1..=100`).
    pub power_rating: u16,
}

impl DraftCardTemplate {
    /// Builds a basic land template for `color`.
    #[must_use]
    pub fn basic_land(color: DraftColor) -> Self {
        Self {
            card_id: color.basic_land_id().to_owned(),
            name: color.basic_land_name().to_owned(),
            set_code: "BAS".to_owned(),
            collector_number: Some(format!("{}", color.as_code())),
            color_mask: ColorMask::EMPTY,
            color_pips: BTreeMap::new(),
            mana_value: 0,
            rarity: CardRarity::Common,
            type_line: format!("Basic Land - {}", color.basic_land_name()),
            oracle_text: format!("({{T}}: Add {{{color}}}.)"),
            path_tag: None,
            is_land: true,
            is_basic_land: true,
            is_legendary: false,
            power_rating: 12,
        }
    }

    /// Converts a `DraftCardTemplate` into a `CatalogCardEntry` via canonical serde JSON.
    pub fn to_catalog_entry(&self) -> Result<CatalogCardEntry, DraftEngineError> {
        let mut color_pips = serde_json::Map::new();
        for (&color, &count) in &self.color_pips {
            color_pips.insert(color.serde_key().to_owned(), serde_json::json!(count));
        }
        let land_kind = if self.is_basic_land {
            "basic_land"
        } else if self.is_land {
            "non_basic_land"
        } else {
            "non_land"
        };
        let commander_legality = if self.is_legendary && self.type_line.contains("Creature") {
            "single"
        } else {
            "not_eligible"
        };
        let value = serde_json::json!({
            "id": self.card_id,
            "name": self.name,
            "set_code": self.set_code,
            "collector_number": self.collector_number,
            "color_identity": self.color_mask.bits(),
            "colors": self.color_mask.bits(),
            "mana_value": self.mana_value,
            "color_pips": color_pips,
            "rarity": self.rarity,
            "type_line": self.type_line,
            "oracle_text": self.oracle_text,
            "path_tag": self.path_tag,
            "land_kind": land_kind,
            "is_legendary": self.is_legendary,
            "commander_legality": commander_legality,
        });
        Ok(serde_json::from_value(value)?)
    }
}

/// Unique physical card instance inside a booster pack, draft pool, or sealed pool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftCardInstance {
    /// Strictly unique instance identifier within the generator/event.
    pub uid: u64,
    /// Underlying printed card definition.
    pub template: DraftCardTemplate,
    /// Booster slot from which this instance was collated.
    pub slot: PackSlot,
    /// Pack identifier where this card was opened.
    pub pack_origin: usize,
    /// Original seat that opened the pack (`0..seat_count` in draft, `0` in sealed).
    pub seat_origin: usize,
}

/// Collated 15-card booster pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoosterPack {
    /// Zero-based pack identifier within the event.
    pub pack_id: usize,
    /// Draft round index (`0..packs_per_seat`).
    pub round: usize,
    /// Seat that originally opened this pack.
    pub seat_origin: usize,
    /// Human-readable set or pool label.
    pub set_label: String,
    /// Ordered cards in this pack (length `STANDARD_PACK_SIZE` = 15).
    pub cards: Vec<DraftCardInstance>,
}

impl BoosterPack {
    /// Number of cards remaining in the pack.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Returns `true` when all cards have been picked from this pack.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Count of cards collated into `slot`.
    #[must_use]
    pub fn slot_count(&self, slot: PackSlot) -> usize {
        self.cards.iter().filter(|c| c.slot == slot).count()
    }

    /// Count of Rare or Mythic Rare slot cards.
    #[must_use]
    pub fn rare_mythic_count(&self) -> usize {
        self.slot_count(PackSlot::RareMythic)
    }

    /// Count of Uncommon slot cards.
    #[must_use]
    pub fn uncommon_count(&self) -> usize {
        self.slot_count(PackSlot::Uncommon)
    }

    /// Count of Common slot cards.
    #[must_use]
    pub fn common_count(&self) -> usize {
        self.slot_count(PackSlot::Common)
    }

    /// Count of Land or Wildcard slot cards.
    #[must_use]
    pub fn land_wildcard_count(&self) -> usize {
        self.slot_count(PackSlot::LandWildcard)
    }

    /// Number of cards containing each color in this pack.
    #[must_use]
    pub fn color_distribution(&self) -> BTreeMap<DraftColor, usize> {
        let mut counts = BTreeMap::new();
        for card in &self.cards {
            for color in card.template.color_mask.colors() {
                *counts.entry(color).or_insert(0) += 1;
            }
        }
        counts
    }

    /// Checks that this freshly generated pack satisfies exact 15-card collation invariants.
    #[must_use]
    pub fn verify_collation(&self) -> bool {
        let uids: BTreeSet<u64> = self.cards.iter().map(|c| c.uid).collect();
        self.cards.len() == STANDARD_PACK_SIZE
            && uids.len() == STANDARD_PACK_SIZE
            && self.rare_mythic_count() == PACK_RARE_MYTHIC_SLOTS
            && self.uncommon_count() == PACK_UNCOMMON_SLOTS
            && self.common_count() == PACK_COMMON_SLOTS
            && self.land_wildcard_count() == PACK_LAND_WILDCARD_SLOTS
    }
}

/// Curated card pool ready for deterministic booster collation and legality bridging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPool {
    /// Human-readable pool label.
    pub label: String,
    /// Provenance metadata.
    pub source: PoolSource,
    /// Deduplicated card templates ordered deterministically by `card_id`.
    pub templates: Vec<DraftCardTemplate>,
}

impl CardPool {
    /// Builds a pool from caller-supplied templates, deduplicating by `card_id`.
    pub fn from_templates(
        label: impl Into<String>,
        source: PoolSource,
        templates: Vec<DraftCardTemplate>,
    ) -> Result<Self, DraftEngineError> {
        let mut dedup: BTreeMap<String, DraftCardTemplate> = BTreeMap::new();
        for tpl in templates {
            dedup.entry(tpl.card_id.clone()).or_insert(tpl);
        }
        if dedup.is_empty() {
            return Err(DraftEngineError::EmptyPool);
        }
        Ok(Self {
            label: label.into(),
            source,
            templates: dedup.into_values().collect(),
        })
    }

    /// Builds a pool from the 356 base HSR full-descriptor records plus basic lands.
    #[must_use]
    pub fn from_hsr_full_catalog() -> Self {
        let mut templates: Vec<DraftCardTemplate> = all_hsr_card_records()
            .iter()
            .map(template_from_hsr_record)
            .collect();
        append_basic_lands(&mut templates);
        Self::from_templates("HSR Full Catalog", PoolSource::HsrFullCatalog, templates)
            .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    /// Builds a pool from the 60-card HSR planar expansion (`BLB`, `XZA`, `AMC`, `AEC`) plus basic lands.
    #[must_use]
    pub fn from_hsr_planar_expansion() -> Self {
        let mut templates: Vec<DraftCardTemplate> = build_hsr_planar_expansion()
            .iter()
            .map(template_from_expansion_record)
            .collect();
        append_basic_lands(&mut templates);
        Self::from_templates(
            "HSR Planar Expansion (BLB/XZA/AMC/AEC)",
            PoolSource::HsrPlanarExpansion,
            templates,
        )
        .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    /// Builds a pool from a single 15-card HSR planar expansion set plus basic lands.
    #[must_use]
    pub fn from_hsr_expansion_set(set: ExpansionSetCode) -> Self {
        let mut templates: Vec<DraftCardTemplate> = ef_hsr_planar_expansion::cards_for_set(set)
            .iter()
            .map(template_from_expansion_record)
            .collect();
        append_basic_lands(&mut templates);
        Self::from_templates(
            format!("{} - {}", set.as_code(), sanitize_ascii_label(set.label())),
            PoolSource::HsrPlanarSet {
                set_code: set.as_code().to_owned(),
            },
            templates,
        )
        .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    /// Builds the unified 416-card HSR pool (356 base + 60 expansion) plus basic lands.
    #[must_use]
    pub fn from_hsr_combined() -> Self {
        let mut templates: Vec<DraftCardTemplate> = all_hsr_card_records()
            .iter()
            .map(template_from_hsr_record)
            .collect();
        templates.extend(
            build_hsr_planar_expansion()
                .iter()
                .map(template_from_expansion_record),
        );
        append_basic_lands(&mut templates);
        Self::from_templates("HSR Combined (416+)", PoolSource::HsrCombined, templates)
            .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    /// Builds a pool from MTG evergreen staples (`ef-mtg-cards`) and 23-layout archetypes (`ef-mtg-catalog-scale`).
    #[must_use]
    pub fn from_mtg_archetypes() -> Self {
        let mut templates = collect_mtg_templates();
        append_basic_lands(&mut templates);
        Self::from_templates(
            "MTG Staples & 23-Layout Archetypes",
            PoolSource::MtgArchetypeMix,
            templates,
        )
        .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    /// Builds a combined cube spanning all HSR sets and MTG archetype staples.
    #[must_use]
    pub fn from_combined_hsr_and_mtg() -> Self {
        let mut templates: Vec<DraftCardTemplate> = all_hsr_card_records()
            .iter()
            .map(template_from_hsr_record)
            .collect();
        templates.extend(
            build_hsr_planar_expansion()
                .iter()
                .map(template_from_expansion_record),
        );
        templates.extend(collect_mtg_templates());
        append_basic_lands(&mut templates);
        Self::from_templates(
            "Combined HSR + MTG Cube",
            PoolSource::CombinedHsrAndMtg,
            templates,
        )
        .unwrap_or_else(|_| Self::fallback_basics_only())
    }

    fn fallback_basics_only() -> Self {
        let mut templates = Vec::new();
        append_basic_lands(&mut templates);
        Self {
            label: "Basics".to_owned(),
            source: PoolSource::Custom {
                label: "Basics".to_owned(),
            },
            templates,
        }
    }

    /// Returns the number of unique card templates in the pool.
    #[must_use]
    pub fn len(&self) -> usize {
        self.templates.len()
    }

    /// Returns `true` if the pool contains zero templates.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.templates.is_empty()
    }

    /// Returns template counts grouped by print rarity.
    #[must_use]
    pub fn rarity_counts(&self) -> BTreeMap<CardRarity, usize> {
        let mut counts = BTreeMap::new();
        for tpl in &self.templates {
            *counts.entry(tpl.rarity).or_insert(0) += 1;
        }
        counts
    }

    /// Exports this pool as an `ef-mtg-deckbuilder::CardCatalogSnapshot` for legality validation.
    pub fn to_catalog_snapshot(&self) -> Result<CardCatalogSnapshot, DraftEngineError> {
        let mut entries = Vec::with_capacity(self.templates.len());
        for tpl in &self.templates {
            entries.push(tpl.to_catalog_entry()?);
        }
        Ok(CardCatalogSnapshot::new(entries))
    }
}

fn append_basic_lands(templates: &mut Vec<DraftCardTemplate>) {
    for color in DraftColor::ALL {
        templates.push(DraftCardTemplate::basic_land(color));
    }
}

fn collect_mtg_templates() -> Vec<DraftCardTemplate> {
    let mut templates = Vec::new();
    let staples = evergreen_staples();
    for bp in staples.all() {
        let color_mask = ColorMask::from_display_str(&bp.color_identity.to_string());
        let is_land = bp.type_line.types.contains(&CardType::Land);
        let is_basic_land = bp
            .type_line
            .supertypes
            .contains(&ef_mtg_cards::Supertype::Basic)
            && is_land;
        let mana_value = bp.mana_cost.mana_value();
        let rarity = if is_basic_land {
            CardRarity::Common
        } else if matches!(
            bp.name.as_str(),
            "Wrath of God" | "Rhystic Study" | "Command Tower"
        ) {
            CardRarity::Rare
        } else if matches!(bp.name.as_str(), "Sol Ring" | "Arcane Signet" | "Cultivate") {
            CardRarity::Uncommon
        } else {
            CardRarity::Common
        };
        let color_pips = default_pips_from_mask(color_mask);
        let oracle_text = bp.oracle_text.clone();
        let type_line = bp.type_line.to_string();
        let power_rating = compute_power_rating(rarity, mana_value, &type_line, &oracle_text, None);
        templates.push(DraftCardTemplate {
            card_id: bp.id.0.clone(),
            name: bp.name.clone(),
            set_code: "STAP".to_owned(),
            collector_number: None,
            color_mask,
            color_pips,
            mana_value,
            rarity,
            type_line,
            oracle_text,
            path_tag: None,
            is_land,
            is_basic_land,
            is_legendary: bp
                .type_line
                .supertypes
                .contains(&ef_mtg_cards::Supertype::Legendary),
            power_rating,
        });
    }

    for (idx, raw) in all_layouts_sample().into_iter().enumerate() {
        let Some(face) = raw.faces.first() else {
            continue;
        };
        let color_mask = ColorMask::from_colors(
            &raw.color_identity
                .iter()
                .filter_map(|code| code.chars().next().and_then(DraftColor::from_char))
                .collect::<Vec<_>>(),
        );
        let (parsed_mask, color_pips, mana_value) = face.mana_cost.as_deref().map_or(
            (color_mask, default_pips_from_mask(color_mask), 2),
            |cost| parse_cost_details(&raw.name, cost, color_mask),
        );
        let rarity = match idx % 10 {
            0 => CardRarity::Mythic,
            1 | 2 => CardRarity::Rare,
            3..=5 => CardRarity::Uncommon,
            _ => CardRarity::Common,
        };
        let is_land = face.type_line.contains("Land");
        let is_legendary = face.type_line.contains("Legendary");
        let power_rating =
            compute_power_rating(rarity, mana_value, &face.type_line, &face.oracle_text, None);
        templates.push(DraftCardTemplate {
            card_id: format!("cat-{}", raw.collector_number),
            name: sanitize_ascii_label(&raw.name),
            set_code: raw.set_code,
            collector_number: Some(raw.collector_number),
            color_mask: parsed_mask,
            color_pips,
            mana_value,
            rarity,
            type_line: sanitize_ascii_label(&face.type_line),
            oracle_text: sanitize_ascii_label(&face.oracle_text),
            path_tag: None,
            is_land,
            is_basic_land: false,
            is_legendary,
            power_rating,
        });
    }

    templates
}

fn template_from_hsr_record(record: &PenaconyCardRecord) -> DraftCardTemplate {
    let spec = &record.spec;
    let color_mask = ColorMask::from_display_str(&spec.color_identity.to_string());
    let color_pips = default_pips_from_mask(color_mask);
    let is_land = spec.role == CardRole::Location;
    let type_prefix = if spec.is_legendary { "Legendary " } else { "" };
    let role_type = match spec.role {
        CardRole::Trailblazer => "Creature - Trailblazer",
        CardRole::Companion => "Creature - Companion",
        CardRole::Boss => "Creature - Boss",
        CardRole::Support => "Creature - Support",
        CardRole::Location => "Land - Location",
        CardRole::Relic => "Artifact - Relic",
        CardRole::Event => "Sorcery - Event",
    };
    let type_line = format!("{type_prefix}{role_type}");
    let mana_value = if is_land {
        0
    } else {
        match spec.rarity {
            CardRarity::Common => 2,
            CardRarity::Uncommon => 3,
            CardRarity::Rare => 4,
            CardRarity::Mythic => 5,
        }
    };
    let path_tag = Some(sanitize_ascii_label(spec.path.label()));
    let name = sanitize_ascii_label(&spec.name);
    let oracle_text = sanitize_ascii_label(&spec.rules_summary);
    let power_rating = compute_power_rating(
        spec.rarity,
        mana_value,
        &type_line,
        &oracle_text,
        path_tag.as_deref(),
    );

    DraftCardTemplate {
        card_id: spec.id.0.clone(),
        name,
        set_code: spec.set.as_code().to_owned(),
        collector_number: Some(record.assets.collector_number.clone()),
        color_mask,
        color_pips,
        mana_value,
        rarity: spec.rarity,
        type_line,
        oracle_text,
        path_tag,
        is_land,
        is_basic_land: false,
        is_legendary: spec.is_legendary,
        power_rating,
    }
}

fn template_from_expansion_record(record: &ExpansionCardRecord) -> DraftCardTemplate {
    let fallback_mask = path_color_mask(&record.path_tag);
    let (color_mask, color_pips, mana_value) =
        parse_cost_details(&record.name, &record.mana_cost, fallback_mask);
    let type_line = sanitize_ascii_label(&record.type_line);
    let oracle_text = sanitize_ascii_label(&record.rules_text);
    let path_tag = sanitize_ascii_label(&record.path_tag);
    let is_land = type_line.contains("Land");
    let is_legendary = type_line.contains("Legendary");
    let power_rating = compute_power_rating(
        record.rarity,
        mana_value,
        &type_line,
        &oracle_text,
        Some(&path_tag),
    );

    DraftCardTemplate {
        card_id: record.card_id.clone(),
        name: sanitize_ascii_label(&record.name),
        set_code: record.set_code.as_code().to_owned(),
        collector_number: Some(record.card_id.clone()),
        color_mask,
        color_pips,
        mana_value,
        rarity: record.rarity,
        type_line,
        oracle_text,
        path_tag: Some(path_tag),
        is_land,
        is_basic_land: false,
        is_legendary,
        power_rating,
    }
}

fn sanitize_ascii_label(input: &str) -> String {
    if input.is_ascii() {
        return input.to_owned();
    }
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii() {
            out.push(ch);
            continue;
        }
        match ch {
            '\u{2014}' | '\u{2013}' | '\u{2212}' => out.push('-'),
            '\u{00B7}' | '\u{2022}' => out.push('|'),
            '\u{00D7}' => out.push('x'),
            '\u{2192}' => out.push_str("->"),
            '\u{2190}' => out.push_str("<-"),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{2605}' | '\u{2606}' => out.push('*'),
            _ => out.push(' '),
        }
    }
    out
}

fn path_color_mask(path_tag: &str) -> ColorMask {
    for path in PathIdentity::ALL {
        if path.label().eq_ignore_ascii_case(path_tag) {
            return ColorMask::from_display_str(&path.canonical_color_identity().to_string());
        }
    }
    ColorMask::EMPTY
}

fn parse_cost_details(
    card_name: &str,
    raw_cost: &str,
    fallback_mask: ColorMask,
) -> (ColorMask, BTreeMap<DraftColor, u32>, u32) {
    let mut pips = BTreeMap::new();
    let mut mask = ColorMask::EMPTY;
    let mut generic_mv = 0u32;

    if let Ok(parsed) = parse_mana_cost(card_name, raw_cost) {
        let mv = parsed.mana_value();
        let mut remaining = raw_cost.chars().peekable();
        while let Some(ch) = remaining.next() {
            if ch != '{' {
                continue;
            }
            let mut token = String::new();
            for inner in remaining.by_ref() {
                if inner == '}' {
                    break;
                }
                token.push(inner);
            }
            for symbol in token.chars() {
                if let Some(color) = DraftColor::from_char(symbol) {
                    mask = mask.union(ColorMask::from_color(color));
                    *pips.entry(color).or_insert(0) += 1;
                }
            }
        }
        if mask.is_empty() {
            mask = fallback_mask;
        }
        if pips.is_empty() && !mask.is_empty() {
            pips = default_pips_from_mask(mask);
        }
        return (mask, pips, mv);
    }

    // Fallback conservative parser for non-brace strings.
    for ch in raw_cost.chars() {
        if let Some(color) = DraftColor::from_char(ch) {
            mask = mask.union(ColorMask::from_color(color));
            *pips.entry(color).or_insert(0) += 1;
        } else if let Some(digit) = ch.to_digit(10) {
            generic_mv = generic_mv.saturating_add(digit);
        }
    }
    if mask.is_empty() {
        mask = fallback_mask;
    }
    let pip_sum: u32 = pips.values().copied().sum();
    (mask, pips, generic_mv.saturating_add(pip_sum))
}

fn default_pips_from_mask(mask: ColorMask) -> BTreeMap<DraftColor, u32> {
    let mut pips = BTreeMap::new();
    for color in mask.colors() {
        pips.insert(color, 1);
    }
    pips
}

fn compute_power_rating(
    rarity: CardRarity,
    mana_value: u32,
    type_line: &str,
    oracle_text: &str,
    path_tag: Option<&str>,
) -> u16 {
    let base: i32 = match rarity {
        CardRarity::Common => 36,
        CardRarity::Uncommon => 52,
        CardRarity::Rare => 70,
        CardRarity::Mythic => 84,
    };
    let lower = oracle_text.to_ascii_lowercase();
    let mut bonus = 0i32;
    if type_line.contains("Creature") {
        bonus += 6;
    }
    if lower.contains("destroy") || lower.contains("exile") || lower.contains("damage") {
        bonus += 8;
    }
    if lower.contains("draw") || lower.contains("counter target") || lower.contains("ultimate") {
        bonus += 6;
    }
    if lower.contains("shield") || lower.contains("break") || lower.contains("flying") {
        bonus += 4;
    }
    if path_tag.is_some() {
        bonus += 2;
    }
    let curve_adj = match mana_value {
        0 => -10,
        1..=3 => 4,
        4..=5 => 0,
        _ => -4,
    };
    (base + bonus + curve_adj).clamp(10, 100) as u16
}

/// Deterministic booster pack collator with UID conservation and color-balanced commons.
#[derive(Debug, Clone)]
pub struct PackGenerator {
    rng: SplitMix64,
    pool: CardPool,
    policy: CollationPolicy,
    next_uid: u64,
    mythics: Vec<DraftCardTemplate>,
    rares: Vec<DraftCardTemplate>,
    uncommons: Vec<DraftCardTemplate>,
    commons: Vec<DraftCardTemplate>,
    lands: Vec<DraftCardTemplate>,
    all_nonbasic: Vec<DraftCardTemplate>,
}

impl PackGenerator {
    /// Creates a new deterministic booster generator seeded by `seed`.
    #[must_use]
    pub fn new(seed: u64, pool: CardPool, policy: CollationPolicy) -> Self {
        let mut mythics = Vec::new();
        let mut rares = Vec::new();
        let mut uncommons = Vec::new();
        let mut commons = Vec::new();
        let mut lands = Vec::new();
        let mut all_nonbasic = Vec::new();

        for tpl in &pool.templates {
            if tpl.is_land {
                lands.push(tpl.clone());
            }
            if !tpl.is_basic_land {
                all_nonbasic.push(tpl.clone());
                match tpl.rarity {
                    CardRarity::Mythic => mythics.push(tpl.clone()),
                    CardRarity::Rare => rares.push(tpl.clone()),
                    CardRarity::Uncommon => uncommons.push(tpl.clone()),
                    CardRarity::Common => commons.push(tpl.clone()),
                }
            }
        }

        Self {
            rng: SplitMix64::new(seed),
            pool,
            policy,
            next_uid: 1,
            mythics,
            rares,
            uncommons,
            commons,
            lands,
            all_nonbasic,
        }
    }

    /// Returns a reference to the underlying [`CardPool`].
    #[must_use]
    pub fn pool(&self) -> &CardPool {
        &self.pool
    }

    /// Next unique instance UID that will be assigned.
    #[must_use]
    pub const fn next_uid(&self) -> u64 {
        self.next_uid
    }

    /// Generates a single collated 15-card [`BoosterPack`].
    pub fn generate_pack(
        &mut self,
        pack_id: usize,
        round: usize,
        seat_origin: usize,
    ) -> Result<BoosterPack, DraftEngineError> {
        if self.pool.templates.is_empty() {
            return Err(DraftEngineError::EmptyPool);
        }

        let mut used_ids: BTreeSet<String> = BTreeSet::new();
        let mut cards = Vec::with_capacity(STANDARD_PACK_SIZE);

        // 1. Rare / Mythic slot (1/8 mythic upgrade when available).
        let roll_mythic = self.rng.next_u64().is_multiple_of(MYTHIC_ODDS_DENOMINATOR);
        let rare_tpl = self.draw_rare_or_mythic(roll_mythic, &used_ids)?;
        let _ = used_ids.insert(rare_tpl.card_id.clone());
        cards.push(self.instantiate(rare_tpl, PackSlot::RareMythic, pack_id, seat_origin));

        // 2. Three Uncommon slots.
        for _ in 0..PACK_UNCOMMON_SLOTS {
            let tpl = self.draw_uncommon(&used_ids)?;
            let _ = used_ids.insert(tpl.card_id.clone());
            cards.push(self.instantiate(tpl, PackSlot::Uncommon, pack_id, seat_origin));
        }

        // 3. Ten color-balanced Common slots.
        let common_tpls = self.draw_balanced_commons(PACK_COMMON_SLOTS, &mut used_ids)?;
        for tpl in common_tpls {
            cards.push(self.instantiate(tpl, PackSlot::Common, pack_id, seat_origin));
        }

        // 4. One Land / Wildcard slot.
        let land_tpl = self.draw_land_or_wildcard(&used_ids)?;
        cards.push(self.instantiate(land_tpl, PackSlot::LandWildcard, pack_id, seat_origin));

        let pack = BoosterPack {
            pack_id,
            round,
            seat_origin,
            set_label: self.pool.label.clone(),
            cards,
        };
        if !pack.verify_collation() {
            return Err(DraftEngineError::PackGenerationFailed {
                reason: format!("pack {pack_id} violated 15-card collation invariant"),
            });
        }
        Ok(pack)
    }

    /// Generates `seat_count * packs_per_seat` packs grouped by round and seat origin.
    pub fn generate_pod_packs(
        &mut self,
        seat_count: usize,
        packs_per_seat: usize,
    ) -> Result<Vec<BoosterPack>, DraftEngineError> {
        let total = seat_count.checked_mul(packs_per_seat).ok_or_else(|| {
            DraftEngineError::InvalidConfig {
                reason: "pod pack count overflows usize".to_owned(),
            }
        })?;
        let mut packs = Vec::with_capacity(total);
        let mut pack_id = 0usize;
        for round in 0..packs_per_seat {
            for seat in 0..seat_count {
                packs.push(self.generate_pack(pack_id, round, seat)?);
                pack_id += 1;
            }
        }
        Ok(packs)
    }

    fn instantiate(
        &mut self,
        template: DraftCardTemplate,
        slot: PackSlot,
        pack_origin: usize,
        seat_origin: usize,
    ) -> DraftCardInstance {
        let uid = self.next_uid;
        self.next_uid = self.next_uid.saturating_add(1);
        DraftCardInstance {
            uid,
            template,
            slot,
            pack_origin,
            seat_origin,
        }
    }

    fn draw_rare_or_mythic(
        &mut self,
        prefer_mythic: bool,
        used_ids: &BTreeSet<String>,
    ) -> Result<DraftCardTemplate, DraftEngineError> {
        if prefer_mythic && let Some(tpl) = pick_from_slice(&mut self.rng, &self.mythics, used_ids)
        {
            return Ok(tpl);
        }
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.rares, used_ids) {
            return Ok(tpl);
        }
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.mythics, used_ids) {
            return Ok(tpl);
        }
        if self.policy == CollationPolicy::Strict {
            return Err(DraftEngineError::MissingRaritySlot {
                rarity: CardRarity::Rare,
                required: PACK_RARE_MYTHIC_SLOTS,
                available: self.rares.len() + self.mythics.len(),
            });
        }
        self.pick_fallback(used_ids)
    }

    fn draw_uncommon(
        &mut self,
        used_ids: &BTreeSet<String>,
    ) -> Result<DraftCardTemplate, DraftEngineError> {
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.uncommons, used_ids) {
            return Ok(tpl);
        }
        if self.policy == CollationPolicy::Strict {
            return Err(DraftEngineError::MissingRaritySlot {
                rarity: CardRarity::Uncommon,
                required: PACK_UNCOMMON_SLOTS,
                available: self.uncommons.len(),
            });
        }
        self.pick_fallback(used_ids)
    }

    fn draw_balanced_commons(
        &mut self,
        count: usize,
        used_ids: &mut BTreeSet<String>,
    ) -> Result<Vec<DraftCardTemplate>, DraftEngineError> {
        if self.policy == CollationPolicy::Strict && self.commons.len() < count {
            return Err(DraftEngineError::MissingRaritySlot {
                rarity: CardRarity::Common,
                required: count,
                available: self.commons.len(),
            });
        }

        let mut picked = Vec::with_capacity(count);
        let mut color_counts = [0usize; 5];

        for _ in 0..count {
            let source_slice = if !self.commons.is_empty() {
                &self.commons
            } else if !self.all_nonbasic.is_empty() {
                &self.all_nonbasic
            } else {
                &self.pool.templates
            };

            let mut candidates: Vec<&DraftCardTemplate> = source_slice
                .iter()
                .filter(|tpl| !used_ids.contains(&tpl.card_id))
                .collect();

            if candidates.is_empty() {
                if self.policy == CollationPolicy::Strict {
                    return Err(DraftEngineError::MissingRaritySlot {
                        rarity: CardRarity::Common,
                        required: count,
                        available: self.commons.len(),
                    });
                }
                // Fall back to other nonbasic cards before allowing repeats.
                candidates = self
                    .all_nonbasic
                    .iter()
                    .filter(|tpl| !used_ids.contains(&tpl.card_id))
                    .collect();
            }

            if candidates.is_empty() {
                candidates = source_slice.iter().collect();
            }

            let chosen =
                pick_least_represented_color(&mut self.rng, &candidates, &mut color_counts);
            let _ = used_ids.insert(chosen.card_id.clone());
            picked.push(chosen);
        }

        Ok(picked)
    }

    fn draw_land_or_wildcard(
        &mut self,
        used_ids: &BTreeSet<String>,
    ) -> Result<DraftCardTemplate, DraftEngineError> {
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.lands, used_ids) {
            return Ok(tpl);
        }
        if !self.lands.is_empty() {
            let idx = self.rng.gen_range(self.lands.len());
            return Ok(self.lands[idx].clone());
        }
        if self.policy == CollationPolicy::Strict {
            return Err(DraftEngineError::PackGenerationFailed {
                reason: "pool contains no land cards for the land/wildcard slot".to_owned(),
            });
        }
        self.pick_fallback(used_ids)
    }

    fn pick_fallback(
        &mut self,
        used_ids: &BTreeSet<String>,
    ) -> Result<DraftCardTemplate, DraftEngineError> {
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.all_nonbasic, used_ids) {
            return Ok(tpl);
        }
        if let Some(tpl) = pick_from_slice(&mut self.rng, &self.pool.templates, used_ids) {
            return Ok(tpl);
        }
        if self.pool.templates.is_empty() {
            return Err(DraftEngineError::EmptyPool);
        }
        let idx = self.rng.gen_range(self.pool.templates.len());
        Ok(self.pool.templates[idx].clone())
    }
}

fn pick_from_slice(
    rng: &mut SplitMix64,
    slice: &[DraftCardTemplate],
    used_ids: &BTreeSet<String>,
) -> Option<DraftCardTemplate> {
    let unused: Vec<&DraftCardTemplate> = slice
        .iter()
        .filter(|tpl| !used_ids.contains(&tpl.card_id))
        .collect();
    if unused.is_empty() {
        return None;
    }
    let idx = rng.gen_range(unused.len());
    Some(unused[idx].clone())
}

fn pick_least_represented_color(
    rng: &mut SplitMix64,
    candidates: &[&DraftCardTemplate],
    color_counts: &mut [usize; 5],
) -> DraftCardTemplate {
    // Group candidates by minimum existing count of their colors to balance packs.
    let mut best_weight = usize::MAX;
    let mut best_indices = Vec::new();
    for (idx, tpl) in candidates.iter().enumerate() {
        let weight = tpl
            .color_mask
            .colors()
            .into_iter()
            .map(|c| color_counts[color_index(c)])
            .min()
            .unwrap_or(1);
        if weight < best_weight {
            best_weight = weight;
            best_indices.clear();
            best_indices.push(idx);
        } else if weight == best_weight {
            best_indices.push(idx);
        }
    }
    let chosen_idx = best_indices[rng.gen_range(best_indices.len())];
    let tpl = candidates[chosen_idx].clone();
    for color in tpl.color_mask.colors() {
        color_counts[color_index(color)] += 1;
    }
    tpl
}

const fn color_index(color: DraftColor) -> usize {
    match color {
        DraftColor::White => 0,
        DraftColor::Blue => 1,
        DraftColor::Black => 2,
        DraftColor::Red => 3,
        DraftColor::Green => 4,
    }
}
