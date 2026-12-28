use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;
use thiserror::Error;

/// Five MTG mana colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Color {
    W,
    U,
    B,
    R,
    G,
}

impl Color {
    /// Canonical WUBRG order.
    pub const ALL: &'static [Self] = &[Self::W, Self::U, Self::B, Self::R, Self::G];

    /// Single-letter mana symbol identifier.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::W => "W",
            Self::U => "U",
            Self::B => "B",
            Self::R => "R",
            Self::G => "G",
        }
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Functional card tags used by the bracket estimator and goldfish simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CardRole {
    Land,
    BasicLand,
    FastMana,
    Ramp,
    Tutor,
    FreeInteraction,
    ExtraTurn,
    MassLandDenial,
    GameChanger,
    ComboPiece,
    Removal,
    Draw,
    Creature,
    Other,
}

/// Normalizes a card name for case-insensitive deterministic matching.
#[must_use]
fn is_invisible_or_bidi_format(ch: char) -> bool {
    ef_core::spoiler_norm::is_invisible_format_char(ch)
}

pub fn normalize_card_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_space = true;
    for ch in name.trim().chars() {
        if ch.is_control() || is_invisible_or_bidi_format(ch) {
            continue;
        }
        let ch = match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            other => other,
        };
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// A single card line inside a managed vault deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCard {
    pub name: String,
    pub quantity: u32,
    pub mana_value: u8,
    #[serde(default)]
    pub colors: BTreeSet<Color>,
    #[serde(default)]
    pub produced_colors: BTreeSet<Color>,
    #[serde(default)]
    pub roles: BTreeSet<CardRole>,
    #[serde(default)]
    pub set_code: Option<String>,
    #[serde(default)]
    pub collector_number: Option<String>,
    #[serde(default)]
    pub foil: bool,
}

impl DeckCard {
    /// Creates a non-land card entry with default empty sets.
    #[must_use]
    pub fn new(name: impl Into<String>, quantity: u32, mana_value: u8) -> Self {
        Self {
            name: name.into(),
            quantity,
            mana_value,
            colors: BTreeSet::new(),
            produced_colors: BTreeSet::new(),
            roles: BTreeSet::new(),
            set_code: None,
            collector_number: None,
            foil: false,
        }
    }

    /// Creates a land card entry producing the supplied mana colors.
    #[must_use]
    pub fn land(
        name: impl Into<String>,
        quantity: u32,
        produced_colors: impl IntoIterator<Item = Color>,
        basic: bool,
    ) -> Self {
        let mut roles = BTreeSet::new();
        roles.insert(CardRole::Land);
        if basic {
            roles.insert(CardRole::BasicLand);
        }
        Self {
            name: name.into(),
            quantity,
            mana_value: 0,
            colors: BTreeSet::new(),
            produced_colors: produced_colors.into_iter().collect(),
            roles,
            set_code: None,
            collector_number: None,
            foil: false,
        }
    }

    /// Builder helper to set mana colors.
    #[must_use]
    pub fn with_colors(mut self, colors: impl IntoIterator<Item = Color>) -> Self {
        self.colors = colors.into_iter().collect();
        self
    }

    /// Builder helper to add produced mana colors.
    #[must_use]
    pub fn with_produced_colors(mut self, colors: impl IntoIterator<Item = Color>) -> Self {
        self.produced_colors = colors.into_iter().collect();
        self
    }

    /// Builder helper to attach functional roles.
    #[must_use]
    pub fn with_roles(mut self, roles: impl IntoIterator<Item = CardRole>) -> Self {
        self.roles.extend(roles);
        self
    }

    /// Whether this entry is a land (by explicit role or basic land name).
    #[must_use]
    pub fn is_land(&self) -> bool {
        if self.roles.contains(&CardRole::Land) || self.roles.contains(&CardRole::BasicLand) {
            return true;
        }
        let norm = normalize_card_name(&self.name);
        matches!(
            norm.as_str(),
            "plains"
                | "island"
                | "swamp"
                | "mountain"
                | "forest"
                | "wastes"
                | "snow-covered plains"
                | "snow-covered island"
                | "snow-covered swamp"
                | "snow-covered mountain"
                | "snow-covered forest"
        )
    }

    /// Whether this entry is a basic land.
    #[must_use]
    pub fn is_basic_land(&self) -> bool {
        if self.roles.contains(&CardRole::BasicLand) {
            return true;
        }
        let norm = normalize_card_name(&self.name);
        matches!(
            norm.as_str(),
            "plains"
                | "island"
                | "swamp"
                | "mountain"
                | "forest"
                | "wastes"
                | "snow-covered plains"
                | "snow-covered island"
                | "snow-covered swamp"
                | "snow-covered mountain"
                | "snow-covered forest"
        )
    }

    /// Canonical normalized lowercase card name.
    #[must_use]
    pub fn normalized_name(&self) -> String {
        normalize_card_name(&self.name)
    }
}

/// Editable payload used when creating or updating a deck inside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckDraft {
    pub name: String,
    pub format: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub commanders: Vec<DeckCard>,
    #[serde(default)]
    pub mainboard: Vec<DeckCard>,
    #[serde(default)]
    pub sideboard: Vec<DeckCard>,
    #[serde(default)]
    pub tags: BTreeSet<String>,
    #[serde(default)]
    pub favorite: bool,
}

impl DeckDraft {
    /// Creates a new Commander draft with the provided name.
    #[must_use]
    pub fn commander(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            format: "commander".to_string(),
            description: String::new(),
            commanders: Vec::new(),
            mainboard: Vec::new(),
            sideboard: Vec::new(),
            tags: BTreeSet::new(),
            favorite: false,
        }
    }
}

/// Persisted deck record stored in [`crate::DeckCollectionManager`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultDeck {
    pub id: String,
    pub name: String,
    pub format: String,
    pub description: String,
    pub commanders: Vec<DeckCard>,
    pub mainboard: Vec<DeckCard>,
    pub sideboard: Vec<DeckCard>,
    pub tags: BTreeSet<String>,
    pub favorite: bool,
    pub revision: u64,
    pub updated_seq: u64,
}

impl VaultDeck {
    /// Total copies in the playable deck (`commanders + mainboard`).
    #[must_use]
    pub fn playable_card_count(&self) -> u32 {
        self.commanders
            .iter()
            .chain(self.mainboard.iter())
            .fold(0u32, |acc, c| acc.saturating_add(c.quantity))
    }

    /// Total copies across commanders, mainboard, and sideboard.
    #[must_use]
    pub fn total_card_count(&self) -> u32 {
        let side = self
            .sideboard
            .iter()
            .fold(0u32, |acc, c| acc.saturating_add(c.quantity));
        self.playable_card_count().saturating_add(side)
    }

    /// Total land count in the mainboard.
    #[must_use]
    pub fn land_count(&self) -> u32 {
        self.mainboard
            .iter()
            .filter(|c| c.is_land())
            .fold(0u32, |acc, c| acc.saturating_add(c.quantity))
    }

    /// Combined color identity inferred from commanders and mainboard cards.
    #[must_use]
    pub fn color_identity(&self) -> BTreeSet<Color> {
        let mut out = BTreeSet::new();
        for card in self.commanders.iter().chain(self.mainboard.iter()) {
            out.extend(card.colors.iter().copied());
            if !card.is_land() {
                continue;
            }
            out.extend(card.produced_colors.iter().copied());
        }
        out
    }

    /// Required mana colors across non-land spells in commanders and mainboard.
    #[must_use]
    pub fn spell_colors(&self) -> BTreeSet<Color> {
        let mut out = BTreeSet::new();
        for card in self.commanders.iter().chain(self.mainboard.iter()) {
            if !card.is_land() {
                out.extend(card.colors.iter().copied());
            }
        }
        out
    }
}

/// Criteria for querying decks in the vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckFilter {
    pub query: Option<String>,
    pub tag: Option<String>,
    pub format: Option<String>,
    pub color: Option<Color>,
    pub favorite_only: bool,
    pub bracket: Option<u8>,
}

/// Lightweight summary row returned by [`crate::DeckCollectionManager::list_summaries`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSummary {
    pub id: String,
    pub name: String,
    pub format: String,
    pub playable_cards: u32,
    pub land_count: u32,
    pub favorite: bool,
    pub tags: BTreeSet<String>,
    pub bracket: u8,
    pub revision: u64,
    pub digest: u64,
}

/// Errors produced by deck vault CRUD, serialization, or query operations.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ManagerError {
    #[error("deck name cannot be empty")]
    EmptyDeckName,
    #[error("deck format cannot be empty")]
    EmptyFormat,
    #[error("deck not found: {0}")]
    DeckNotFound(String),
    #[error("tag cannot be empty")]
    EmptyTag,
    #[error("invalid card entry '{name}': quantity must be > 0")]
    InvalidCardQuantity { name: String },
    #[error("failed to serialize vault state: {0}")]
    SerializeError(String),
    #[error("failed to deserialize vault state: {0}")]
    DeserializeError(String),
}
