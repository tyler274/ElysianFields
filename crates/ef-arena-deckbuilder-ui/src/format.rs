//! Supported deckbuilder format identifiers, format defaults, and banlist annotations.

use std::collections::BTreeSet;
use std::fmt;

use ef_core::spoiler_norm::strip_control_and_invisible;
use serde::{Deserialize, Serialize};

/// Target constructed or Commander format selectable in the deckbuilder.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum FormatId {
    /// 100-card singleton Commander (EDH) with 40 starting life and strict color identity.
    #[default]
    Commander,
    /// 60+ card rotating Standard constructed format.
    Standard,
    /// 60+ card Modern constructed format.
    Modern,
    /// 60+ card Legacy constructed format.
    Legacy,
    /// 60+ card Vintage constructed format with a restricted list.
    Vintage,
    /// 60+ card commons-only Pauper constructed format.
    Pauper,
    /// 60+ card Pioneer constructed format.
    Pioneer,
    /// 60-card Oathbreaker format with Planeswalker commander and signature spell.
    Oathbreaker,
    /// 60-card singleton Brawl format.
    Brawl,
    /// 50-card singleton Tiny Leaders format capped at mana value 3.
    TinyLeaders,
    /// 100-card singleton Pauper Commander format.
    PauperCommander,
    /// 100-card singleton HSR Planar Commander format.
    HsrPlanarCommander,
    /// Unrestricted custom Sandbox format for testing and casual play.
    Sandbox,
}

impl FormatId {
    /// All supported format identifiers in selector display order.
    pub const ALL: [Self; 13] = [
        Self::Commander,
        Self::Standard,
        Self::Modern,
        Self::Legacy,
        Self::Vintage,
        Self::Pauper,
        Self::Pioneer,
        Self::Oathbreaker,
        Self::Brawl,
        Self::TinyLeaders,
        Self::PauperCommander,
        Self::HsrPlanarCommander,
        Self::Sandbox,
    ];

    /// Canonical kebab-case format slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Commander => "commander",
            Self::Standard => "standard",
            Self::Modern => "modern",
            Self::Legacy => "legacy",
            Self::Vintage => "vintage",
            Self::Pauper => "pauper",
            Self::Pioneer => "pioneer",
            Self::Oathbreaker => "oathbreaker",
            Self::Brawl => "brawl",
            Self::TinyLeaders => "tiny-leaders",
            Self::PauperCommander => "pauper-commander",
            Self::HsrPlanarCommander => "hsr-planar-commander",
            Self::Sandbox => "sandbox",
        }
    }

    /// Parses a kebab-case (or underscore-tolerant) format slug.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        let normalized = raw.trim().to_ascii_lowercase().replace('_', "-");
        Self::ALL.into_iter().find(|f| f.as_str() == normalized)
    }

    /// Human-readable display label for the format selector dropdown.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Standard => "Standard",
            Self::Modern => "Modern",
            Self::Legacy => "Legacy",
            Self::Vintage => "Vintage",
            Self::Pauper => "Pauper",
            Self::Pioneer => "Pioneer",
            Self::Oathbreaker => "Oathbreaker",
            Self::Brawl => "Brawl",
            Self::TinyLeaders => "Tiny Leaders",
            Self::PauperCommander => "Pauper Commander",
            Self::HsrPlanarCommander => "HSR Planar Commander",
            Self::Sandbox => "Sandbox",
        }
    }

    /// Structural mode describing whether the format uses a command zone and singleton rule.
    #[must_use]
    pub const fn structure(self) -> FormatStructure {
        match self {
            Self::Commander
            | Self::Oathbreaker
            | Self::Brawl
            | Self::TinyLeaders
            | Self::PauperCommander
            | Self::HsrPlanarCommander => FormatStructure::CommanderZone,
            Self::Standard
            | Self::Modern
            | Self::Legacy
            | Self::Vintage
            | Self::Pauper
            | Self::Pioneer => FormatStructure::Constructed60,
            Self::Sandbox => FormatStructure::Sandbox,
        }
    }

    /// Returns `true` if this format designates one or more commanders.
    #[must_use]
    pub const fn uses_commander_zone(self) -> bool {
        matches!(self.structure(), FormatStructure::CommanderZone)
    }

    /// Returns `true` if this format allows optional partner commander pairing by default.
    #[must_use]
    pub const fn allows_partner(self) -> bool {
        matches!(
            self,
            Self::Commander | Self::PauperCommander | Self::HsrPlanarCommander | Self::Sandbox
        )
    }

    /// Returns the baseline rule defaults for this format.
    #[must_use]
    pub const fn default_rules(self) -> FormatDefaults {
        match self {
            Self::Commander | Self::PauperCommander | Self::HsrPlanarCommander => FormatDefaults {
                copy_limit: Some(1),
                min_deck_size: 100,
                max_deck_size: Some(100),
                sideboard_max: 0,
                starting_life: 40,
                max_mana_value: None,
                color_identity_required: true,
                requires_commander: true,
                planeswalker_commander_default: false,
            },
            Self::Standard
            | Self::Modern
            | Self::Legacy
            | Self::Vintage
            | Self::Pauper
            | Self::Pioneer => FormatDefaults {
                copy_limit: Some(4),
                min_deck_size: 60,
                max_deck_size: None,
                sideboard_max: 15,
                starting_life: 20,
                max_mana_value: None,
                color_identity_required: false,
                requires_commander: false,
                planeswalker_commander_default: false,
            },
            Self::Oathbreaker => FormatDefaults {
                copy_limit: Some(1),
                min_deck_size: 60,
                max_deck_size: Some(60),
                sideboard_max: 0,
                starting_life: 20,
                max_mana_value: None,
                color_identity_required: true,
                requires_commander: true,
                planeswalker_commander_default: true,
            },
            Self::Brawl => FormatDefaults {
                copy_limit: Some(1),
                min_deck_size: 60,
                max_deck_size: Some(60),
                sideboard_max: 0,
                starting_life: 25,
                max_mana_value: None,
                color_identity_required: true,
                requires_commander: true,
                planeswalker_commander_default: true,
            },
            Self::TinyLeaders => FormatDefaults {
                copy_limit: Some(1),
                min_deck_size: 50,
                max_deck_size: Some(50),
                sideboard_max: 0,
                starting_life: 25,
                max_mana_value: Some(3),
                color_identity_required: true,
                requires_commander: true,
                planeswalker_commander_default: false,
            },
            Self::Sandbox => FormatDefaults {
                copy_limit: None,
                min_deck_size: 1,
                max_deck_size: None,
                sideboard_max: 50,
                starting_life: 40,
                max_mana_value: None,
                color_identity_required: false,
                requires_commander: false,
                planeswalker_commander_default: true,
            },
        }
    }
}

impl fmt::Display for FormatId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// High-level structural category for a [`FormatId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatStructure {
    /// Formats with a command zone, singleton deck, and color identity rules.
    CommanderZone,
    /// Traditional 60-card minimum constructed formats with a 15-card sideboard.
    Constructed60,
    /// Unrestricted custom sandbox format.
    Sandbox,
}

/// Baseline numeric and structural rules for a [`FormatId`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatDefaults {
    /// Non-basic copy limit (`None` = unlimited).
    pub copy_limit: Option<u32>,
    /// Minimum total deck size (including commanders when `requires_commander` is true).
    pub min_deck_size: u32,
    /// Optional maximum total deck size.
    pub max_deck_size: Option<u32>,
    /// Maximum sideboard card count.
    pub sideboard_max: u32,
    /// Starting life total for matches in this format.
    pub starting_life: u32,
    /// Optional hard cap on card mana value (e.g. `Some(3)` for Tiny Leaders).
    pub max_mana_value: Option<u32>,
    /// Whether commander color identity is enforced by default.
    pub color_identity_required: bool,
    /// Whether a designated commander is required by default.
    pub requires_commander: bool,
    /// Whether planeswalkers are eligible commanders by default.
    pub planeswalker_commander_default: bool,
}

/// Offline banlist and restricted-list annotations keyed by canonical lowercased card name.
///
/// Allows the deckbuilder UI crate to surface red/amber/teal badges and legality filters
/// independently of any backend ruleset engine crate.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct FormatBanlistAnnotations {
    /// Format-level banned card names (stored lowercased for case-insensitive matching).
    #[serde(default)]
    pub banned_cards: BTreeSet<String>,
    /// Format-level restricted (max 1 copy) card names (stored lowercased).
    #[serde(default)]
    pub restricted_cards: BTreeSet<String>,
}

impl FormatBanlistAnnotations {
    /// Creates an empty banlist/restricted annotation set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a banned card name (normalized to trimmed lowercase).
    pub fn add_banned(&mut self, card_name: impl AsRef<str>) {
        let key = normalize_card_key(card_name.as_ref());
        if !key.is_empty() {
            self.banned_cards.insert(key);
        }
    }

    /// Inserts a restricted card name (normalized to trimmed lowercase).
    pub fn add_restricted(&mut self, card_name: impl AsRef<str>) {
        let key = normalize_card_key(card_name.as_ref());
        if !key.is_empty() {
            self.restricted_cards.insert(key);
        }
    }

    /// Returns `true` if `card_name` is on the baseline banned list.
    #[must_use]
    pub fn is_banned(&self, card_name: &str) -> bool {
        self.banned_cards.contains(&normalize_card_key(card_name))
    }

    /// Returns `true` if `card_name` is on the baseline restricted list.
    #[must_use]
    pub fn is_restricted(&self, card_name: &str) -> bool {
        self.restricted_cards
            .contains(&normalize_card_key(card_name))
    }

    /// Provides representative offline baseline ban/restricted lists for a format.
    #[must_use]
    pub fn default_for(format: FormatId) -> Self {
        let mut out = Self::new();
        match format {
            FormatId::Commander | FormatId::HsrPlanarCommander => {
                for name in [
                    "Black Lotus",
                    "Mana Crypt",
                    "Jeweled Lotus",
                    "Dockside Extortionist",
                    "Nadu, Winged Wisdom",
                    "Time Vault",
                    "Ancestral Recall",
                ] {
                    out.add_banned(name);
                }
            }
            FormatId::Vintage => {
                for name in [
                    "Black Lotus",
                    "Ancestral Recall",
                    "Mana Crypt",
                    "Sol Ring",
                    "Time Vault",
                ] {
                    out.add_restricted(name);
                }
            }
            FormatId::Legacy | FormatId::Modern | FormatId::Pioneer | FormatId::Standard => {
                for name in [
                    "Black Lotus",
                    "Ancestral Recall",
                    "Mana Crypt",
                    "Time Vault",
                ] {
                    out.add_banned(name);
                }
            }
            FormatId::Pauper | FormatId::PauperCommander => {
                for name in ["Black Lotus", "Sol Ring", "Mana Crypt"] {
                    out.add_banned(name);
                }
            }
            FormatId::Brawl | FormatId::Oathbreaker | FormatId::TinyLeaders => {
                for name in ["Black Lotus", "Mana Crypt", "Jeweled Lotus"] {
                    out.add_banned(name);
                }
            }
            FormatId::Sandbox => {}
        }
        out
    }
}

/// Normalizes a card name for case-insensitive set/map lookups.
#[must_use]
pub fn normalize_card_key(name: &str) -> String {
    strip_control_and_invisible(name)
        .trim()
        .to_ascii_lowercase()
}
