//! Core canonical card record, legality, layout, and ingest configuration types.

use std::borrow::Cow;
use std::collections::BTreeMap;

use ef_format_ruleset_engine::FormatId;
use ef_mtg_deckbuilder::{CatalogCardEntry, LandKind, Rarity};
use ef_mtg_rules::{CardDefId, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::normalize::{ascii_display_text, parse_mana_pips};

/// Typed errors emitted by bulk JSON ingestion and JSONL index persistence.
#[derive(Debug, Error)]
pub enum BulkIngestError {
    /// Underlying JSON parsing or serialization failure.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// Root JSON container did not match the expected Scryfall array or MTGJSON object.
    #[error("invalid bulk payload root: {reason}")]
    InvalidRoot {
        /// Human-readable reason.
        reason: String,
    },
    /// Required field was absent from a card entry.
    #[error("missing required field `{field}` in {context}")]
    MissingField {
        /// Missing field name.
        field: &'static str,
        /// Context describing the failing card or document location.
        context: String,
    },
    /// Card record contained structurally invalid data.
    #[error("invalid card record `{name}`: {reason}")]
    InvalidRecord {
        /// Card name or index hint.
        name: String,
        /// Validation failure detail.
        reason: String,
    },
    /// Malformed line encountered while loading a compact JSONL index.
    #[error("jsonl line {line_number}: {source}")]
    JsonlLine {
        /// 1-based line number.
        line_number: usize,
        /// Underlying deserialization error.
        source: serde_json::Error,
    },
}

impl BulkIngestError {
    /// Returns an ASCII-safe diagnostic string suitable for Bevy UI rendering.
    #[must_use]
    pub fn display_message(&self) -> String {
        ascii_display_text(&self.to_string()).into_owned()
    }
}

/// Format legality state reported by Scryfall or MTGJSON bulk feeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegalityStatus {
    /// Card is legal in normal quantities.
    Legal,
    /// Card is not legal in the format.
    NotLegal,
    /// Card is banned in the format.
    Banned,
    /// Card is restricted to 1 copy per deck.
    Restricted,
}

impl LegalityStatus {
    /// Parses a Scryfall (`not_legal`) or MTGJSON (`Not Legal`) legality string.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        match normalized.as_str() {
            "legal" => Some(Self::Legal),
            "not_legal" | "notlegal" => Some(Self::NotLegal),
            "banned" => Some(Self::Banned),
            "restricted" => Some(Self::Restricted),
            _ => None,
        }
    }

    /// Returns `true` when at least one copy of the card may be played.
    #[must_use]
    pub const fn is_playable(self) -> bool {
        matches!(self, Self::Legal | Self::Restricted)
    }
}

/// Per-format legality map keyed by [`FormatId`] in deterministic sorted order.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FormatLegalities {
    /// Stored format legality entries.
    #[serde(default)]
    pub entries: BTreeMap<FormatId, LegalityStatus>,
}

impl FormatLegalities {
    /// Creates an empty legality table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the legality status for `format`.
    pub fn set(&mut self, format: FormatId, status: LegalityStatus) {
        self.entries.insert(format, status);
    }

    /// Returns the stored status for `format`, if present.
    #[must_use]
    pub fn get(&self, format: FormatId) -> Option<LegalityStatus> {
        self.entries.get(&format).copied()
    }

    /// Returns `true` when the card is explicitly `Legal` in `format`.
    #[must_use]
    pub fn is_legal(&self, format: FormatId) -> bool {
        self.get(format) == Some(LegalityStatus::Legal)
    }

    /// Returns `true` when the card is playable (`Legal` or `Restricted`) in `format`.
    #[must_use]
    pub fn is_playable(&self, format: FormatId) -> bool {
        self.get(format).is_some_and(LegalityStatus::is_playable)
    }

    /// Returns `true` when the card is explicitly `Banned` in `format`.
    #[must_use]
    pub fn is_banned(&self, format: FormatId) -> bool {
        self.get(format) == Some(LegalityStatus::Banned)
    }

    /// Returns `true` when the card is explicitly `Restricted` in `format`.
    #[must_use]
    pub fn is_restricted(&self, format: FormatId) -> bool {
        self.get(format) == Some(LegalityStatus::Restricted)
    }

    /// Number of format entries stored.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no format entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Canonical card layout taxonomy matching Scryfall and MTGJSON payloads.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CardLayout {
    /// Standard single-faced card.
    #[default]
    Normal,
    /// Two-half split or aftermath card.
    Split,
    /// Single-frame rotating flip card.
    Flip,
    /// Two-faced transforming card.
    Transform,
    /// Modal double-faced card (MDFC).
    ModalDfc,
    /// Melding card pair/result.
    Meld,
    /// Level-up card.
    Leveler,
    /// Class enchantment.
    Class,
    /// Case enchantment.
    Case,
    /// Saga enchantment.
    Saga,
    /// Creature/artifact/enchantment with an Adventure sub-card.
    Adventure,
    /// Mutate creature.
    Mutate,
    /// Prototype artifact creature.
    Prototype,
    /// Double-faced Battle card.
    Battle,
    /// Planechase planar card (non-constructed).
    Planar,
    /// Archenemy scheme card (non-constructed).
    Scheme,
    /// Vanguard avatar card (non-constructed).
    Vanguard,
    /// Token permanent (non-playable in decks).
    Token,
    /// Double-faced token (non-playable in decks).
    DoubleFacedToken,
    /// Emblem marker (non-playable in decks).
    Emblem,
    /// Un-set augment card (non-constructed).
    Augment,
    /// Un-set host card (non-constructed).
    Host,
    /// Art card insert (non-playable).
    ArtSeries,
    /// Reversible double-faced print.
    ReversibleCard,
    /// Any unrecognized layout string preserved verbatim.
    Other(String),
}

impl CardLayout {
    /// Parses a Scryfall or MTGJSON layout string (case-insensitive).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let normalized = raw.trim().to_ascii_lowercase().replace([' ', '-'], "_");
        match normalized.as_str() {
            "" | "normal" => Self::Normal,
            "split" | "aftermath" => Self::Split,
            "flip" => Self::Flip,
            "transform" => Self::Transform,
            "modal_dfc" | "modaldfc" => Self::ModalDfc,
            "meld" => Self::Meld,
            "leveler" => Self::Leveler,
            "class" => Self::Class,
            "case" => Self::Case,
            "saga" => Self::Saga,
            "adventure" => Self::Adventure,
            "mutate" => Self::Mutate,
            "prototype" => Self::Prototype,
            "battle" => Self::Battle,
            "planar" => Self::Planar,
            "scheme" => Self::Scheme,
            "vanguard" => Self::Vanguard,
            "token" => Self::Token,
            "double_faced_token" | "doublefacedtoken" => Self::DoubleFacedToken,
            "emblem" => Self::Emblem,
            "augment" => Self::Augment,
            "host" => Self::Host,
            "art_series" | "artseries" => Self::ArtSeries,
            "reversible_card" | "reversiblecard" => Self::ReversibleCard,
            other => Self::Other(other.to_owned()),
        }
    }

    /// Returns `true` for non-deckable layouts such as tokens, emblems, and art cards.
    #[must_use]
    pub const fn is_non_playable(&self) -> bool {
        matches!(
            self,
            Self::Token
                | Self::DoubleFacedToken
                | Self::Emblem
                | Self::ArtSeries
                | Self::Vanguard
                | Self::Scheme
                | Self::Planar
                | Self::Augment
                | Self::Host
        )
    }

    /// Returns `true` for layouts that normally carry two or more distinct faces/halves.
    #[must_use]
    pub const fn is_multi_face(&self) -> bool {
        matches!(
            self,
            Self::Split
                | Self::Flip
                | Self::Transform
                | Self::ModalDfc
                | Self::Meld
                | Self::Adventure
                | Self::Battle
                | Self::ReversibleCard
        )
    }
}

/// Compact bitmask capturing derived card classification flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardTraitBits(pub u8);

impl CardTraitBits {
    /// Card has the `Legendary` supertype.
    pub const LEGENDARY: u8 = 1 << 0;
    /// Card is a land.
    pub const LAND: u8 = 1 << 1;
    /// Card is a basic land.
    pub const BASIC_LAND: u8 = 1 << 2;
    /// Card can be a commander (legendary creature, explicit text, or Background).
    pub const CAN_BE_COMMANDER: u8 = 1 << 3;
    /// Card participates in Partner / Friends forever / Choose a Background / Doctor's companion.
    pub const PARTNER: u8 = 1 << 4;
    /// Card is a legendary Background enchantment.
    pub const BACKGROUND: u8 = 1 << 5;
    /// Card has the Companion keyword ability.
    pub const COMPANION: u8 = 1 << 6;
    /// Card appears on the Reserved List.
    pub const RESERVED: u8 = 1 << 7;

    /// Returns `true` when `bit` is set.
    #[must_use]
    pub const fn has(self, bit: u8) -> bool {
        (self.0 & bit) != 0
    }

    /// Sets `bit` if `enabled` is true.
    pub fn set(&mut self, bit: u8, enabled: bool) {
        if enabled {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
    }
}

/// Individual face or half of a multi-faced card record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardFaceRecord {
    /// Face display name (e.g., `Delver of Secrets`).
    pub name: String,
    /// Face mana cost string (e.g., `{U}`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mana_cost: String,
    /// Face type line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub type_line: String,
    /// Face oracle rules text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oracle_text: String,
    /// Printed color bitmask for this face.
    #[serde(default)]
    pub colors: ColorIdentity,
    /// Optional creature/vehicle power string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<String>,
    /// Optional creature/vehicle toughness string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<String>,
    /// Optional planeswalker starting loyalty string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<String>,
    /// Optional battle starting defense string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<String>,
}

impl CardFaceRecord {
    /// Returns an ASCII-safe display face name while preserving canonical `name`.
    #[must_use]
    pub fn display_name(&self) -> Cow<'_, str> {
        ascii_display_text(&self.name)
    }

    /// Returns an ASCII-safe display face type line.
    #[must_use]
    pub fn display_type_line(&self) -> Cow<'_, str> {
        ascii_display_text(&self.type_line)
    }

    /// Returns an ASCII-safe display face oracle text.
    #[must_use]
    pub fn display_oracle_text(&self) -> Cow<'_, str> {
        ascii_display_text(&self.oracle_text)
    }
}

/// Canonical offline card record produced identically by Scryfall and MTGJSON ingestors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BulkCardRecord {
    /// Stable identifier (oracle ID when available, otherwise deterministic slug).
    pub id: String,
    /// Canonical full card name (using ` // ` separator for multi-face cards).
    pub name: String,
    /// Card layout classification.
    #[serde(default)]
    pub layout: CardLayout,
    /// Combined or primary mana cost string.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mana_cost: String,
    /// Mana value scaled by 2 to represent half-mana values cleanly as an integer.
    #[serde(default)]
    pub mana_value_x2: u32,
    /// Printed color bitmask.
    #[serde(default)]
    pub colors: ColorIdentity,
    /// Commander color identity bitmask (CR 903.4).
    #[serde(default)]
    pub color_identity: ColorIdentity,
    /// Full type line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub type_line: String,
    /// Combined oracle text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub oracle_text: String,
    /// Keyword abilities reported by the feed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// Optional power string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<String>,
    /// Optional toughness string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<String>,
    /// Optional planeswalker loyalty string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<String>,
    /// Optional battle defense string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defense: Option<String>,
    /// Multi-face entries (populated when a card has multiple faces/halves).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<CardFaceRecord>,
    /// Print rarity tier.
    pub rarity: Rarity,
    /// Uppercase set code.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub set_code: String,
    /// Optional collector number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
    /// Per-format legality table.
    #[serde(default)]
    pub legalities: FormatLegalities,
    /// Optional EDHREC popularity rank (lower is more popular).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edhrec_rank: Option<u32>,
    /// Commander slot eligibility mapped directly to `ef-mtg-rules`.
    #[serde(default)]
    pub commander_legality: CommanderLegality,
    /// Compact classification flags (legendary, partner, background, companion, reserved, land).
    #[serde(default)]
    pub traits: CardTraitBits,
}

impl BulkCardRecord {
    /// Whole-number mana value (`mana_value_x2 / 2`).
    #[must_use]
    pub const fn mana_value(&self) -> u32 {
        self.mana_value_x2 / 2
    }

    /// Returns an ASCII-safe display card name while preserving canonical `name` for lookup.
    #[must_use]
    pub fn display_name(&self) -> Cow<'_, str> {
        ascii_display_text(&self.name)
    }

    /// Returns an ASCII-safe display type line for Bevy UI.
    #[must_use]
    pub fn display_type_line(&self) -> Cow<'_, str> {
        ascii_display_text(&self.type_line)
    }

    /// Returns an ASCII-safe display oracle text for Bevy UI.
    #[must_use]
    pub fn display_oracle_text(&self) -> Cow<'_, str> {
        ascii_display_text(&self.oracle_text)
    }

    /// Fractional mana value as `f32` (`mana_value_x2 as f32 * 0.5`).
    #[must_use]
    pub fn mana_value_f32(&self) -> f32 {
        (self.mana_value_x2 as f32) * 0.5
    }

    /// Returns `true` if the card is legendary.
    #[must_use]
    pub const fn is_legendary(&self) -> bool {
        self.traits.has(CardTraitBits::LEGENDARY)
    }

    /// Returns `true` if the card is a land.
    #[must_use]
    pub const fn is_land(&self) -> bool {
        self.traits.has(CardTraitBits::LAND)
    }

    /// Returns `true` if the card is a basic land.
    #[must_use]
    pub const fn is_basic_land(&self) -> bool {
        self.traits.has(CardTraitBits::BASIC_LAND)
    }

    /// Returns `true` if the card is eligible to sit in a command zone slot.
    #[must_use]
    pub const fn can_be_commander(&self) -> bool {
        self.traits.has(CardTraitBits::CAN_BE_COMMANDER)
    }

    /// Returns `true` if the card has a partner-style pairing mechanic.
    #[must_use]
    pub const fn is_partner(&self) -> bool {
        self.traits.has(CardTraitBits::PARTNER)
    }

    /// Returns `true` if the card is a legendary Background enchantment.
    #[must_use]
    pub const fn is_background(&self) -> bool {
        self.traits.has(CardTraitBits::BACKGROUND)
    }

    /// Returns `true` if the card has the Companion ability.
    #[must_use]
    pub const fn is_companion(&self) -> bool {
        self.traits.has(CardTraitBits::COMPANION)
    }

    /// Returns `true` if the card is on the Reserved List.
    #[must_use]
    pub const fn is_reserved(&self) -> bool {
        self.traits.has(CardTraitBits::RESERVED)
    }

    /// Returns the `ef-mtg-deckbuilder` land classification.
    #[must_use]
    pub const fn land_kind(&self) -> LandKind {
        if self.is_basic_land() {
            LandKind::BasicLand
        } else if self.is_land() {
            LandKind::NonBasicLand
        } else {
            LandKind::NonLand
        }
    }

    /// Converts this record directly into an `ef-mtg-deckbuilder` [`CatalogCardEntry`]
    /// consumable by `ef-format-ruleset-engine`.
    #[must_use]
    pub fn to_catalog_card_entry(&self) -> CatalogCardEntry {
        let pip_source = self
            .faces
            .first()
            .filter(|_| !self.mana_cost.contains(" // "))
            .map_or(self.mana_cost.as_str(), |f| f.mana_cost.as_str());
        CatalogCardEntry {
            id: CardDefId::new(self.id.clone()),
            name: self.name.clone(),
            set_code: self.set_code.clone(),
            collector_number: self.collector_number.clone(),
            color_identity: self.color_identity,
            colors: self.colors,
            mana_value: self.mana_value(),
            color_pips: parse_mana_pips(pip_source),
            rarity: self.rarity,
            type_line: self.type_line.clone(),
            oracle_text: self.oracle_text.clone(),
            path_tag: None,
            land_kind: self.land_kind(),
            is_legendary: self.is_legendary(),
            commander_legality: self.commander_legality,
        }
    }
}

/// Configuration flags controlling bulk ingestion behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestOptions {
    /// Retain tokens, emblems, art series, and other non-deckable layouts.
    pub include_non_playable: bool,
    /// Collapse duplicate printings sharing the same folded canonical card name.
    pub dedupe_by_name: bool,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            include_non_playable: false,
            dedupe_by_name: true,
        }
    }
}

/// Summary counters produced during bulk JSON ingestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IngestStats {
    /// Total raw entries examined in the source document.
    pub input_entries: usize,
    /// Canonical records retained after filtering and deduplication.
    pub ingested_cards: usize,
    /// Entries skipped due to non-playable layout (tokens, art series, emblems, etc.).
    pub skipped_non_playable: usize,
    /// Duplicate printings collapsed into an existing canonical record.
    pub skipped_duplicates: usize,
    /// Retained multi-face records (DFCs, MDFCs, split, adventure, flip, meld, battle).
    pub multi_face_cards: usize,
}

/// Combined output of [`crate::ingest_scryfall_json`] or [`crate::ingest_mtgjson_atomic`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestResult {
    /// Canonical ingested card records.
    pub records: Vec<BulkCardRecord>,
    /// Counters describing what was kept, filtered, and deduplicated.
    pub stats: IngestStats,
}
