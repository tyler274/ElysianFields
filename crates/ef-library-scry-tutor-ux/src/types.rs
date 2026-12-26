//! Core domain types shared across library choice and reveal modals.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::LibraryModalError;

/// Player seat index (0-based).
pub type SeatId = u8;

/// Card color identity / color values used for filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardColor {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
}

/// Primary card types exposed as Tutor modal tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
    Land,
    Creature,
    Artifact,
    Enchantment,
    Instant,
    Sorcery,
    Planeswalker,
    Battle,
    Kindred,
}

impl CardType {
    /// Standard display label for UI tabs and filter summaries.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Land => "Land",
            Self::Creature => "Creature",
            Self::Artifact => "Artifact",
            Self::Enchantment => "Enchantment",
            Self::Instant => "Instant",
            Self::Sorcery => "Sorcery",
            Self::Planeswalker => "Planeswalker",
            Self::Battle => "Battle",
            Self::Kindred => "Kindred",
        }
    }
}

/// Card supertypes relevant to search predicates (e.g. Basic Land).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Supertype {
    Basic,
    Legendary,
    Snow,
}

/// Card descriptor carried inside library modals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryCard {
    pub card_id: String,
    pub name: String,
    pub mana_value: u8,
    pub mana_cost: String,
    pub supertypes: Vec<Supertype>,
    pub types: Vec<CardType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<CardColor>,
    pub type_line: String,
    pub oracle_text: String,
    pub power_toughness: Option<String>,
}

impl LibraryCard {
    /// Creates a minimal basic land card descriptor.
    #[must_use]
    pub fn basic_land(card_id: impl Into<String>, name: impl Into<String>, subtype: &str) -> Self {
        let name_str = name.into();
        Self {
            card_id: card_id.into(),
            type_line: format!("Basic Land — {subtype}"),
            name: name_str,
            mana_value: 0,
            mana_cost: String::new(),
            supertypes: vec![Supertype::Basic],
            types: vec![CardType::Land],
            subtypes: vec![subtype.to_owned()],
            colors: vec![],
            oracle_text: String::new(),
            power_toughness: None,
        }
    }

    /// Creates a minimal nonland spell or permanent card descriptor.
    #[must_use]
    pub fn spell(
        card_id: impl Into<String>,
        name: impl Into<String>,
        mana_value: u8,
        mana_cost: impl Into<String>,
        types: Vec<CardType>,
        colors: Vec<CardColor>,
    ) -> Self {
        let type_line = types
            .iter()
            .map(|t| t.label())
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            card_id: card_id.into(),
            name: name.into(),
            mana_value,
            mana_cost: mana_cost.into(),
            supertypes: vec![],
            types,
            subtypes: vec![],
            colors,
            type_line,
            oracle_text: String::new(),
            power_toughness: None,
        }
    }

    /// Attaches subtypes and updates `type_line` cleanly when none was set manually.
    #[must_use]
    pub fn with_subtypes(mut self, subtypes: Vec<&str>) -> Self {
        self.subtypes = subtypes.into_iter().map(str::to_owned).collect();
        if !self.subtypes.is_empty() {
            let supers = self
                .supertypes
                .iter()
                .map(|s| match s {
                    Supertype::Basic => "Basic",
                    Supertype::Legendary => "Legendary",
                    Supertype::Snow => "Snow",
                })
                .collect::<Vec<_>>()
                .join(" ");
            let main = self
                .types
                .iter()
                .map(|t| t.label())
                .collect::<Vec<_>>()
                .join(" ");
            let prefix = if supers.is_empty() {
                main
            } else {
                format!("{supers} {main}")
            };
            self.type_line = format!("{prefix} — {}", self.subtypes.join(" "));
        }
        self
    }

    /// Attaches oracle text.
    #[must_use]
    pub fn with_oracle_text(mut self, text: impl Into<String>) -> Self {
        self.oracle_text = text.into();
        self
    }

    /// Attaches power/toughness text (e.g. `"2/2"`).
    #[must_use]
    pub fn with_pt(mut self, pt: impl Into<String>) -> Self {
        self.power_toughness = Some(pt.into());
        self
    }

    /// Returns true if this card has the `Land` type.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.has_type(CardType::Land)
    }

    /// Returns true if this card is a nonland card.
    #[must_use]
    pub fn is_nonland(&self) -> bool {
        !self.is_land()
    }

    /// Returns true if this card is a Basic Land.
    #[must_use]
    pub fn is_basic_land(&self) -> bool {
        self.supertypes.contains(&Supertype::Basic) && self.is_land()
    }

    /// Returns true if this card has the given card type.
    #[must_use]
    pub fn has_type(&self, card_type: CardType) -> bool {
        self.types.contains(&card_type)
    }

    /// Returns true if this card matches the given color filter.
    #[must_use]
    pub fn has_color(&self, color: CardColor) -> bool {
        match color {
            CardColor::Colorless => {
                self.colors.is_empty() || self.colors.contains(&CardColor::Colorless)
            }
            other => self.colors.contains(&other),
        }
    }

    /// Case-insensitive substring match against name, type line, or oracle text.
    #[must_use]
    pub fn matches_text(&self, query: &str) -> bool {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return true;
        }
        let needle = trimmed.to_ascii_lowercase();
        self.name.to_ascii_lowercase().contains(&needle)
            || self.type_line.to_ascii_lowercase().contains(&needle)
            || self.oracle_text.to_ascii_lowercase().contains(&needle)
    }
}

/// Opaque card-back placeholder sent to seats without permission to view a card.
///
/// Intentionally carries zero card IDs, names, costs, types, or colors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactedCard {
    pub slot_index: usize,
    pub card_back_token: String,
}

impl RedactedCard {
    /// Creates a deterministic opaque card-back placeholder.
    #[must_use]
    pub fn new(slot_index: usize) -> Self {
        Self {
            slot_index,
            card_back_token: format!("hidden_slot_{slot_index}"),
        }
    }
}

/// Visibility-tagged card slot returned in seat-redacted modal views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "visibility", rename_all = "snake_case")]
pub enum ModalCardSlot {
    Visible { card: Box<LibraryCard> },
    Hidden { back: RedactedCard },
}

/// Deterministic public log entry emitted when a modal commits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicLogEvent {
    pub seat: SeatId,
    pub action_kind: String,
    pub message: String,
}

/// Verifies that no duplicate `card_id` exists in `cards`.
pub(crate) fn ensure_unique_card_ids(cards: &[LibraryCard]) -> Result<(), LibraryModalError> {
    let mut seen = BTreeSet::new();
    for card in cards {
        if !seen.insert(card.card_id.as_str()) {
            return Err(LibraryModalError::DuplicateCardId {
                card_id: card.card_id.clone(),
            });
        }
    }
    Ok(())
}

/// Moves an element inside `order` from `from_index` to `to_index`.
pub(crate) fn move_index(
    order: &mut Vec<String>,
    from_index: usize,
    to_index: usize,
) -> Result<(), LibraryModalError> {
    let len = order.len();
    if from_index >= len {
        return Err(LibraryModalError::IndexOutOfBounds {
            index: from_index,
            len,
        });
    }
    if to_index >= len {
        return Err(LibraryModalError::IndexOutOfBounds {
            index: to_index,
            len,
        });
    }
    if from_index != to_index {
        let item = order.remove(from_index);
        order.insert(to_index, item);
    }
    Ok(())
}
