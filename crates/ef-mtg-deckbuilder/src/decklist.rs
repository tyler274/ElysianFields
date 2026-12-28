//! MTGA and Commander plain-text decklist parser, exporter, and legality validator.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::wildcards::Rarity;

/// Maximum sideboard size for standard Bo3 constructed play.
pub const STANDARD_MAX_SIDEBOARD: usize = 15;

/// Minimum mainboard size for standard constructed play.
pub const STANDARD_MIN_MAINBOARD: usize = 60;

/// Minimum mainboard size for limited play.
pub const LIMITED_MIN_MAINBOARD: usize = 40;

/// Exact total card count (commanders + main deck) for Commander decks (CR 903.5a).
pub const COMMANDER_EXACT_TOTAL: usize = 100;

/// Default copy limit for constructed non-basic cards (CR 100.2a).
pub const DEFAULT_CONSTRUCTED_COPY_LIMIT: u32 = 4;

/// Maximum sideboard (wishboard) size for Bo1 wishboard play.
pub const BO1_MAX_WISHBOARD: usize = 7;

/// Maximum sideboard size for HSR story duel play.
pub const HSR_STORY_DUEL_MAX_SIDEBOARD: usize = 10;

/// Section header within a plain-text decklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckSection {
    /// Designated commander(s) in Commander formats.
    Commander,
    /// Optional companion card.
    Companion,
    /// Main playable deck.
    Deck,
    /// Sideboard or wishboard cards.
    Sideboard,
    /// Unregistered brainstorming cards excluded from legality checks.
    Maybeboard,
}

impl DeckSection {
    /// Canonical order used when exporting decklists.
    pub const ALL: [Self; 5] = [
        Self::Commander,
        Self::Companion,
        Self::Deck,
        Self::Sideboard,
        Self::Maybeboard,
    ];

    /// Canonical plain-text header label for this section.
    #[must_use]
    pub const fn header(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Companion => "Companion",
            Self::Deck => "Deck",
            Self::Sideboard => "Sideboard",
            Self::Maybeboard => "Maybeboard",
        }
    }

    /// Parses a section header string (case-insensitive, optional trailing colon).
    #[must_use]
    pub fn parse_header(raw: &str) -> Option<Self> {
        let normalized = raw.trim().trim_end_matches(':').trim().to_ascii_lowercase();
        match normalized.as_str() {
            "commander" | "commanders" => Some(Self::Commander),
            "companion" | "companions" => Some(Self::Companion),
            "deck" | "main" | "maindeck" | "mainboard" => Some(Self::Deck),
            "sideboard" | "sb" => Some(Self::Sideboard),
            "maybeboard" | "maybe" => Some(Self::Maybeboard),
            _ => None,
        }
    }
}

impl fmt::Display for DeckSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.header())
    }
}

/// A single quantity + card line inside a [`DeckList`] section.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DeckEntry {
    /// Number of copies of the card.
    pub quantity: u32,
    /// Printed card name.
    pub name: String,
    /// Optional expansion set code (e.g., `STA`, `PEN`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Optional collector number (e.g., `42`, `12a`, `PEN-001`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
}

impl DeckEntry {
    /// Creates an entry with only quantity and card name.
    #[must_use]
    pub fn new(quantity: u32, name: impl Into<String>) -> Self {
        Self {
            quantity,
            name: name.into(),
            set_code: None,
            collector_number: None,
        }
    }

    /// Creates an entry with optional set code and collector number.
    #[must_use]
    pub fn with_printing(
        quantity: u32,
        name: impl Into<String>,
        set_code: Option<String>,
        collector_number: Option<String>,
    ) -> Self {
        Self {
            quantity,
            name: name.into(),
            set_code,
            collector_number,
        }
    }

    /// Formats this entry as a single plain-text decklist line.
    #[must_use]
    pub fn to_line(&self) -> String {
        let mut out = format!("{} {}", self.quantity, self.name);
        if let Some(set) = &self.set_code {
            out.push_str(" (");
            out.push_str(set);
            out.push(')');
            if let Some(num) = &self.collector_number {
                out.push(' ');
                out.push_str(num);
            }
        }
        out
    }
}

/// Complete multi-section decklist representation.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeckList {
    /// Optional human-readable deck title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Designated commander(s).
    #[serde(default)]
    pub commander: Vec<DeckEntry>,
    /// Companion slot(s).
    #[serde(default)]
    pub companion: Vec<DeckEntry>,
    /// Main deck cards.
    #[serde(default)]
    pub deck: Vec<DeckEntry>,
    /// Sideboard or wishboard cards.
    #[serde(default)]
    pub sideboard: Vec<DeckEntry>,
    /// Maybeboard cards excluded from legality validation.
    #[serde(default)]
    pub maybeboard: Vec<DeckEntry>,
}

impl DeckList {
    /// Creates an empty decklist.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a slice of entries in the requested section.
    #[must_use]
    pub fn section(&self, section: DeckSection) -> &[DeckEntry] {
        match section {
            DeckSection::Commander => &self.commander,
            DeckSection::Companion => &self.companion,
            DeckSection::Deck => &self.deck,
            DeckSection::Sideboard => &self.sideboard,
            DeckSection::Maybeboard => &self.maybeboard,
        }
    }

    /// Returns a mutable reference to entries in the requested section.
    pub fn section_mut(&mut self, section: DeckSection) -> &mut Vec<DeckEntry> {
        match section {
            DeckSection::Commander => &mut self.commander,
            DeckSection::Companion => &mut self.companion,
            DeckSection::Deck => &mut self.deck,
            DeckSection::Sideboard => &mut self.sideboard,
            DeckSection::Maybeboard => &mut self.maybeboard,
        }
    }

    /// Total card quantity inside `section`.
    #[must_use]
    pub fn total_in_section(&self, section: DeckSection) -> usize {
        self.section(section)
            .iter()
            .fold(0usize, |acc, e| acc.saturating_add(e.quantity as usize))
    }

    /// Total number of cards in the main `Deck` section.
    #[must_use]
    pub fn mainboard_count(&self) -> usize {
        self.total_in_section(DeckSection::Deck)
    }

    /// Total number of cards in the `Sideboard` section.
    #[must_use]
    pub fn sideboard_count(&self) -> usize {
        self.total_in_section(DeckSection::Sideboard)
    }

    /// Total number of cards in the `Commander` section.
    #[must_use]
    pub fn commander_count(&self) -> usize {
        self.total_in_section(DeckSection::Commander)
    }

    /// Expands the main `Deck` section into individual card name strings.
    #[must_use]
    pub fn expand_mainboard_names(&self) -> Vec<String> {
        let mut names = Vec::with_capacity(self.mainboard_count());
        for entry in &self.deck {
            for _ in 0..entry.quantity {
                names.push(entry.name.clone());
            }
        }
        names
    }
}

/// Errors produced when parsing a plain-text decklist.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DeckParseError {
    /// Line did not match either a section header or a valid quantity + card name entry.
    #[error("line {line_number}: invalid decklist entry `{line}` ({reason})")]
    InvalidLine {
        /// 1-based line number.
        line_number: usize,
        /// Raw trimmed line content.
        line: String,
        /// Human-readable reason for failure.
        reason: String,
    },
    /// Card quantity was zero.
    #[error("line {line_number}: quantity must be greater than zero in `{line}`")]
    ZeroQuantity {
        /// 1-based line number.
        line_number: usize,
        /// Raw trimmed line content.
        line: String,
    },
}

/// Parses an MTGA or Commander plain-text decklist into a structured [`DeckList`].
///
/// Supports `Commander`, `Companion`, `Deck`, `Sideboard`, and `Maybeboard` headers,
/// blank lines, and `#` / `//` comments.
pub fn parse_decklist(input: &str) -> Result<DeckList, DeckParseError> {
    let mut deck = DeckList::new();
    let mut current_section = DeckSection::Deck;

    for (idx, raw_line) in input.lines().enumerate() {
        let line_number = idx + 1;
        let line = raw_line.trim();

        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }

        if let Some(section) = DeckSection::parse_header(line) {
            current_section = section;
            continue;
        }

        let entry = parse_entry_line(line, line_number)?;
        deck.section_mut(current_section).push(entry);
    }

    Ok(deck)
}

fn parse_entry_line(line: &str, line_number: usize) -> Result<DeckEntry, DeckParseError> {
    let mut parts = line.splitn(2, char::is_whitespace);
    let qty_token = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();

    let qty_digits = qty_token
        .strip_suffix('x')
        .or_else(|| qty_token.strip_suffix('X'))
        .unwrap_or(qty_token);

    let quantity = qty_digits
        .parse::<u32>()
        .map_err(|err| DeckParseError::InvalidLine {
            line_number,
            line: line.to_owned(),
            reason: format!("expected positive integer quantity: {err}"),
        })?;

    if quantity == 0 {
        return Err(DeckParseError::ZeroQuantity {
            line_number,
            line: line.to_owned(),
        });
    }

    if rest.is_empty() {
        return Err(DeckParseError::InvalidLine {
            line_number,
            line: line.to_owned(),
            reason: "missing card name".to_owned(),
        });
    }

    let (name, set_code, collector_number) = parse_name_and_printing(rest);
    if name.is_empty() {
        return Err(DeckParseError::InvalidLine {
            line_number,
            line: line.to_owned(),
            reason: "missing card name before set code".to_owned(),
        });
    }

    Ok(DeckEntry {
        quantity,
        name,
        set_code,
        collector_number,
    })
}

fn parse_name_and_printing(rest: &str) -> (String, Option<String>, Option<String>) {
    // Match optional trailing `(SET)` or `(SET) <collector_number>` where SET is 2..=6 ASCII alnum.
    if let Some(open_idx) = rest.rfind(" (") {
        let after_open = &rest[open_idx + 2..];
        if let Some(close_rel) = after_open.find(')') {
            let candidate_set = &after_open[..close_rel];
            let valid_set = (2..=6).contains(&candidate_set.len())
                && candidate_set.chars().all(|c| c.is_ascii_alphanumeric());
            if valid_set {
                let trailing = after_open[close_rel + 1..].trim();
                let collector = if trailing.is_empty() {
                    None
                } else if !trailing.contains(char::is_whitespace) {
                    Some(trailing.to_owned())
                } else {
                    return (rest.trim().to_owned(), None, None);
                };
                let name = rest[..open_idx].trim().to_owned();
                return (name, Some(candidate_set.to_owned()), collector);
            }
        }
    }

    (rest.trim().to_owned(), None, None)
}

/// Losslessly exports a [`DeckList`] into canonical MTGA/Commander plain text.
#[must_use]
pub fn export_decklist(deck: &DeckList) -> String {
    let mut blocks: Vec<String> = Vec::new();
    for section in DeckSection::ALL {
        let entries = deck.section(section);
        if entries.is_empty() {
            continue;
        }
        let mut block = String::from(section.header());
        for entry in entries {
            block.push('\n');
            block.push_str(&entry.to_line());
        }
        blocks.push(block);
    }
    blocks.join("\n\n")
}

/// Supported deck construction formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckFormat {
    /// 60+ card mainboard, up to 15 sideboard, 4-copy limit.
    Standard60,
    /// Exact 100-card singleton deck with 1-2 commanders and strict color identity.
    Commander100,
    /// 40+ card limited deck with no 4-copy limit or sideboard cap.
    Limited40,
    /// 60+ card best-of-one deck with a 7-card wishboard and 4-copy limit.
    Bo1Wishboard,
    /// 40+ card HSR story duel deck with up to 10 sideboard cards and 4-copy limit.
    HsrStoryDuel,
}

/// Land classification for a catalog card entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandKind {
    /// Not a land card.
    NonLand,
    /// Non-basic land card (counts against copy limits).
    NonBasicLand,
    /// Basic land card (exempt from copy limits and singleton checks).
    BasicLand,
}

/// Canonical card catalog entry shared across legality validation, filtering, and analytics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogCardEntry {
    /// Stable card definition identifier.
    pub id: CardDefId,
    /// Printed display name.
    pub name: String,
    /// Uppercase set code.
    pub set_code: String,
    /// Optional collector number string.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
    /// Color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Printed mana cost colors.
    pub colors: ColorIdentity,
    /// Mana value (converted mana cost, CR 202.3).
    pub mana_value: u32,
    /// Colored mana pip counts in the card's cost.
    #[serde(default)]
    pub color_pips: BTreeMap<Color, u32>,
    /// Print rarity tier.
    pub rarity: Rarity,
    /// Full type line (e.g., `Legendary Creature - Human Soldier`).
    pub type_line: String,
    /// Rules / oracle text.
    pub oracle_text: String,
    /// Optional HSR Path identity tag (e.g., `Destruction`, `Harmony`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_tag: Option<String>,
    /// Land classification.
    #[serde(default = "default_land_kind")]
    pub land_kind: LandKind,
    /// Whether the card is legendary.
    #[serde(default)]
    pub is_legendary: bool,
    /// Commander slot eligibility.
    #[serde(default)]
    pub commander_legality: CommanderLegality,
}

const fn default_land_kind() -> LandKind {
    LandKind::NonLand
}

impl CatalogCardEntry {
    /// Returns `true` if this card is any kind of land.
    #[must_use]
    pub const fn is_land(&self) -> bool {
        matches!(self.land_kind, LandKind::NonBasicLand | LandKind::BasicLand)
    }

    /// Returns `true` if this card is a basic land (CR 903.5b / CR 100.2a).
    #[must_use]
    pub const fn is_basic_land(&self) -> bool {
        matches!(self.land_kind, LandKind::BasicLand)
    }

    /// Returns `true` if this card is eligible to sit in the command zone.
    #[must_use]
    pub fn can_be_commander(&self) -> bool {
        self.commander_legality != CommanderLegality::NotEligible
    }

    /// Returns the ASCII-safe display name for Bevy UI while leaving canonical `name` untouched.
    #[must_use]
    pub fn display_name(&self) -> Cow<'_, str> {
        ef_hsr_sets::ascii_safe_display_text(&self.name)
    }

    /// Returns the ASCII-safe display type line for Bevy UI.
    #[must_use]
    pub fn display_type_line(&self) -> Cow<'_, str> {
        ef_hsr_sets::ascii_safe_display_text(&self.type_line)
    }

    /// Returns the ASCII-safe display oracle text for Bevy UI.
    #[must_use]
    pub fn display_oracle_text(&self) -> Cow<'_, str> {
        ef_hsr_sets::ascii_safe_display_text(&self.oracle_text)
    }

    /// Builds a catalog entry from an `ef-hsr-sets` card specification.
    #[must_use]
    pub fn from_hsr_card_spec(spec: &ef_hsr_sets::HsrCardSpec) -> Self {
        let is_location = spec.role == ef_hsr_sets::CardRole::Location;
        let land_kind = if is_location {
            LandKind::NonBasicLand
        } else {
            LandKind::NonLand
        };
        let type_prefix = if spec.is_legendary { "Legendary " } else { "" };
        let role_type = match spec.role {
            ef_hsr_sets::CardRole::Trailblazer => "Creature - Trailblazer",
            ef_hsr_sets::CardRole::Companion => "Creature - Companion",
            ef_hsr_sets::CardRole::Boss => "Creature - Boss",
            ef_hsr_sets::CardRole::Support => "Creature - Support",
            ef_hsr_sets::CardRole::Location => "Land - Location",
            ef_hsr_sets::CardRole::Relic => "Artifact - Relic",
            ef_hsr_sets::CardRole::Event => "Sorcery - Event",
        };
        let card_def = spec.to_card_def();
        let mut color_pips = BTreeMap::new();
        for color in spec.color_identity.colors() {
            color_pips.insert(color, 1);
        }

        Self {
            id: spec.id.clone(),
            name: spec.name.clone(),
            set_code: spec.set.as_code().to_owned(),
            collector_number: None,
            color_identity: spec.color_identity,
            colors: spec.color_identity,
            mana_value: derive_hsr_mana_value(spec),
            color_pips,
            rarity: spec.rarity,
            type_line: format!("{type_prefix}{role_type}"),
            oracle_text: spec.rules_summary.clone(),
            path_tag: Some(spec.path.label().to_owned()),
            land_kind,
            is_legendary: spec.is_legendary,
            commander_legality: card_def.commander_legality,
        }
    }

    /// Builds a catalog entry from an `ef-hsr-sets` Penacony/planetary card record.
    #[must_use]
    pub fn from_hsr_record(record: &ef_hsr_sets::PenaconyCardRecord) -> Self {
        let mut entry = Self::from_hsr_card_spec(&record.spec);
        entry.collector_number = Some(record.assets.collector_number.clone());
        entry
    }
}

/// Returns the canonical printed mana value for known MTG reprints embedded in `ef-hsr-sets`.
fn known_mtg_reprint_mv(name: &str) -> Option<u32> {
    match name.trim().to_ascii_lowercase().as_str() {
        "aether vial" | "brainstorm" | "swords to plowshares" => Some(1),
        "abrade" | "anticipate" | "cathartic reunion" | "disenchant" | "raise the alarm"
        | "rampant growth" | "swiftfoot boots" => Some(2),
        "aetherflux reservoir" | "sanctum gargoyle" => Some(4),
        _ => None,
    }
}

/// Derives a deterministic, MTG-consistent mana value for an [`ef_hsr_sets::HsrCardSpec`].
///
/// `ef-hsr-sets::HsrCardSpec` does not carry a printed mana cost field, so this function:
/// 1. Returns `0` for [`ef_hsr_sets::CardRole::Location`] lands (CR 202.3a).
/// 2. Preserves exact printed mana values for known MTG reprints embedded in the HSR sets.
/// 3. Computes a realistic non-zero mana value from role, power/toughness, color count, rarity,
///    and boss-saga status for original HSR cards.
fn derive_hsr_mana_value(spec: &ef_hsr_sets::HsrCardSpec) -> u32 {
    if spec.role == ef_hsr_sets::CardRole::Location {
        return 0;
    }
    if let Some(mv) = known_mtg_reprint_mv(&spec.name) {
        return mv;
    }

    let color_count = u32::try_from(spec.color_identity.colors().count()).unwrap_or(0);
    let rarity_mv = match spec.rarity {
        Rarity::Common | Rarity::Uncommon => 2,
        Rarity::Rare => 3,
        Rarity::Mythic => 4,
    };

    let base_mv = if let Some((power, toughness)) = spec.power_toughness {
        let stat_sum = u32::try_from(power.max(0).saturating_add(toughness.max(0))).unwrap_or(0);
        let mut mv = stat_sum.saturating_add(1) / 2;
        if spec.role == ef_hsr_sets::CardRole::Boss && spec.boss_saga.is_some() {
            mv = mv.max(5);
        }
        mv
    } else {
        match spec.role {
            ef_hsr_sets::CardRole::Location => 0,
            ef_hsr_sets::CardRole::Relic => rarity_mv,
            ef_hsr_sets::CardRole::Event => match spec.rarity {
                Rarity::Common | Rarity::Uncommon => 2,
                Rarity::Rare => 3,
                Rarity::Mythic => 5,
            },
            ef_hsr_sets::CardRole::Trailblazer
            | ef_hsr_sets::CardRole::Companion
            | ef_hsr_sets::CardRole::Boss
            | ef_hsr_sets::CardRole::Support => match spec.rarity {
                Rarity::Common => 2,
                Rarity::Uncommon => 3,
                Rarity::Rare => 4,
                Rarity::Mythic => 5,
            },
        }
    };

    base_mv.max(color_count).clamp(1, 10)
}

/// Immutable snapshot of catalog cards for offline deck legality, filtering, and analytics.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardCatalogSnapshot {
    cards: Vec<CatalogCardEntry>,
}

impl CardCatalogSnapshot {
    /// Creates a catalog snapshot from the given card entries.
    #[must_use]
    pub fn new(cards: Vec<CatalogCardEntry>) -> Self {
        Self { cards }
    }

    /// Builds a snapshot containing all HSR planetary cards registered in `ef-hsr-sets`.
    #[must_use]
    pub fn from_hsr_catalog() -> Self {
        let mut seen = BTreeMap::new();
        let mut cards = Vec::new();
        for record in ef_hsr_sets::all_hsr_card_records() {
            if seen.insert(record.spec.id.clone(), ()).is_none() {
                cards.push(CatalogCardEntry::from_hsr_record(&record));
            }
        }
        for spec in ef_hsr_sets::full_catalog() {
            if seen.insert(spec.id.clone(), ()).is_none() {
                cards.push(CatalogCardEntry::from_hsr_card_spec(&spec));
            }
        }
        Self { cards }
    }

    /// Returns all entries in this snapshot.
    #[must_use]
    pub fn cards(&self) -> &[CatalogCardEntry] {
        &self.cards
    }

    /// Finds a card by canonical name or ASCII-normalized display equivalent (case-insensitive).
    #[must_use]
    pub fn find_by_name(&self, name: &str) -> Option<&CatalogCardEntry> {
        let needle = name.trim();
        if let Some(exact) = self
            .cards
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(needle))
        {
            return Some(exact);
        }
        let normalized_needle = ef_hsr_sets::ascii_safe_display_text(needle);
        self.cards.iter().find(|c| {
            ef_hsr_sets::ascii_safe_display_text(&c.name).eq_ignore_ascii_case(&normalized_needle)
        })
    }

    /// Finds a card by stable [`CardDefId`].
    #[must_use]
    pub fn find_by_id(&self, id: &CardDefId) -> Option<&CatalogCardEntry> {
        self.cards.iter().find(|c| &c.id == id)
    }
}

/// Specific legality failure emitted by [`validate_deck_legality`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckLegalityIssue {
    /// Mainboard has fewer cards than the format minimum.
    MainboardTooSmall {
        /// Required minimum mainboard count.
        min: usize,
        /// Actual mainboard count.
        actual: usize,
    },
    /// Total card count does not match the exact format requirement (e.g., 100 in Commander).
    TotalSizeMismatch {
        /// Exact required card count.
        expected: usize,
        /// Actual total count.
        actual: usize,
    },
    /// Sideboard exceeds the format maximum.
    SideboardTooLarge {
        /// Allowed maximum sideboard count.
        max: usize,
        /// Actual sideboard count.
        actual: usize,
    },
    /// Commander deck is missing a designated commander.
    MissingCommander,
    /// Commander deck specifies more than the allowed number of commanders.
    TooManyCommanders {
        /// Allowed maximum commanders.
        max: usize,
        /// Actual commander count.
        actual: usize,
    },
    /// Designated commander is not eligible for the command zone.
    IneligibleCommander {
        /// Offending card name.
        card_name: String,
    },
    /// Two designated commanders are not compatible partners.
    IncompatibleCommanders {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
    },
    /// Non-basic card exceeds the allowed copy limit.
    CopyLimitExceeded {
        /// Offending card name.
        card_name: String,
        /// Allowed maximum copies.
        max_copies: u32,
        /// Actual copies found.
        actual_copies: u32,
    },
    /// Card color identity falls outside the combined commander color identity.
    ColorIdentityViolation {
        /// Offending card name.
        card_name: String,
        /// Card's color identity.
        card_identity: ColorIdentity,
        /// Combined commander color identity.
        commander_identity: ColorIdentity,
    },
    /// Card was not found in the provided catalog snapshot.
    UnknownCard {
        /// Missing card name.
        card_name: String,
    },
}

/// Complete legality report for a deck validated against a [`DeckFormat`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckLegalityReport {
    /// Format checked.
    pub format: DeckFormat,
    /// `true` when `issues` is empty.
    pub is_legal: bool,
    /// Main `Deck` card count.
    pub mainboard_count: usize,
    /// `Sideboard` card count.
    pub sideboard_count: usize,
    /// `Commander` card count.
    pub commander_count: usize,
    /// Combined color identity of designated commanders (empty for non-Commander formats).
    pub commander_identity: ColorIdentity,
    /// All detected legality violations in deterministic order.
    pub issues: Vec<DeckLegalityIssue>,
}

/// Returns `true` if `name` is a canonical basic land name exempt from copy limits.
#[must_use]
pub fn is_basic_land_name(name: &str) -> bool {
    let trimmed = name.trim();
    matches!(
        trimmed.to_ascii_lowercase().as_str(),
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
            | "snow-covered wastes"
    )
}

/// Validates a [`DeckList`] against the specified [`DeckFormat`] and [`CardCatalogSnapshot`].
#[must_use]
pub fn validate_deck_legality(
    deck: &DeckList,
    format: DeckFormat,
    catalog: &CardCatalogSnapshot,
) -> DeckLegalityReport {
    let mainboard_count = deck.mainboard_count();
    let sideboard_count = deck.sideboard_count();
    let commander_count = deck.commander_count();
    let mut issues = Vec::new();
    let mut commander_identity = ColorIdentity::EMPTY;

    match format {
        DeckFormat::Standard60 => {
            if mainboard_count < STANDARD_MIN_MAINBOARD {
                issues.push(DeckLegalityIssue::MainboardTooSmall {
                    min: STANDARD_MIN_MAINBOARD,
                    actual: mainboard_count,
                });
            }
            if sideboard_count > STANDARD_MAX_SIDEBOARD {
                issues.push(DeckLegalityIssue::SideboardTooLarge {
                    max: STANDARD_MAX_SIDEBOARD,
                    actual: sideboard_count,
                });
            }
            check_copy_limits(
                deck,
                &[
                    DeckSection::Commander,
                    DeckSection::Companion,
                    DeckSection::Deck,
                    DeckSection::Sideboard,
                ],
                DEFAULT_CONSTRUCTED_COPY_LIMIT,
                catalog,
                &mut issues,
            );
        }
        DeckFormat::Bo1Wishboard => {
            if mainboard_count < STANDARD_MIN_MAINBOARD {
                issues.push(DeckLegalityIssue::MainboardTooSmall {
                    min: STANDARD_MIN_MAINBOARD,
                    actual: mainboard_count,
                });
            }
            if sideboard_count > BO1_MAX_WISHBOARD {
                issues.push(DeckLegalityIssue::SideboardTooLarge {
                    max: BO1_MAX_WISHBOARD,
                    actual: sideboard_count,
                });
            }
            check_copy_limits(
                deck,
                &[
                    DeckSection::Commander,
                    DeckSection::Companion,
                    DeckSection::Deck,
                    DeckSection::Sideboard,
                ],
                DEFAULT_CONSTRUCTED_COPY_LIMIT,
                catalog,
                &mut issues,
            );
        }
        DeckFormat::HsrStoryDuel => {
            if mainboard_count < LIMITED_MIN_MAINBOARD {
                issues.push(DeckLegalityIssue::MainboardTooSmall {
                    min: LIMITED_MIN_MAINBOARD,
                    actual: mainboard_count,
                });
            }
            if sideboard_count > HSR_STORY_DUEL_MAX_SIDEBOARD {
                issues.push(DeckLegalityIssue::SideboardTooLarge {
                    max: HSR_STORY_DUEL_MAX_SIDEBOARD,
                    actual: sideboard_count,
                });
            }
            check_copy_limits(
                deck,
                &[
                    DeckSection::Commander,
                    DeckSection::Companion,
                    DeckSection::Deck,
                    DeckSection::Sideboard,
                ],
                DEFAULT_CONSTRUCTED_COPY_LIMIT,
                catalog,
                &mut issues,
            );
        }
        DeckFormat::Limited40 => {
            if mainboard_count < LIMITED_MIN_MAINBOARD {
                issues.push(DeckLegalityIssue::MainboardTooSmall {
                    min: LIMITED_MIN_MAINBOARD,
                    actual: mainboard_count,
                });
            }
            check_known_cards(
                deck,
                &[DeckSection::Deck, DeckSection::Sideboard],
                catalog,
                &mut issues,
            );
        }
        DeckFormat::Commander100 => {
            commander_identity = validate_commander_section(deck, catalog, &mut issues);
            let total = commander_count.saturating_add(mainboard_count);
            if total != COMMANDER_EXACT_TOTAL {
                issues.push(DeckLegalityIssue::TotalSizeMismatch {
                    expected: COMMANDER_EXACT_TOTAL,
                    actual: total,
                });
            }
            if sideboard_count > 0 {
                issues.push(DeckLegalityIssue::SideboardTooLarge {
                    max: 0,
                    actual: sideboard_count,
                });
            }
            check_copy_limits(
                deck,
                &[DeckSection::Commander, DeckSection::Deck],
                1,
                catalog,
                &mut issues,
            );
            if commander_count > 0 {
                for entry in &deck.deck {
                    if let Some(card) = catalog.find_by_name(&entry.name)
                        && !card.color_identity.is_subset_of(commander_identity)
                    {
                        issues.push(DeckLegalityIssue::ColorIdentityViolation {
                            card_name: entry.name.clone(),
                            card_identity: card.color_identity,
                            commander_identity,
                        });
                    }
                }
            }
        }
    }

    DeckLegalityReport {
        format,
        is_legal: issues.is_empty(),
        mainboard_count,
        sideboard_count,
        commander_count,
        commander_identity,
        issues,
    }
}

fn validate_commander_section(
    deck: &DeckList,
    catalog: &CardCatalogSnapshot,
    issues: &mut Vec<DeckLegalityIssue>,
) -> ColorIdentity {
    let commander_count = deck.commander_count();
    if commander_count == 0 {
        issues.push(DeckLegalityIssue::MissingCommander);
        return ColorIdentity::EMPTY;
    }
    if commander_count > 2 {
        issues.push(DeckLegalityIssue::TooManyCommanders {
            max: 2,
            actual: commander_count,
        });
    }

    let mut identity = ColorIdentity::EMPTY;
    let mut resolved: Vec<(&str, &CatalogCardEntry)> = Vec::new();
    for entry in &deck.commander {
        match catalog.find_by_name(&entry.name) {
            Some(card) => {
                identity = identity.union(card.color_identity);
                if !card.can_be_commander() {
                    issues.push(DeckLegalityIssue::IneligibleCommander {
                        card_name: entry.name.clone(),
                    });
                }
                for _ in 0..entry.quantity {
                    resolved.push((entry.name.as_str(), card));
                }
            }
            None => {
                issues.push(DeckLegalityIssue::UnknownCard {
                    card_name: entry.name.clone(),
                });
            }
        }
    }

    if resolved.len() == 2 {
        let first_leg = resolved[0].1.commander_legality;
        let second_leg = resolved[1].1.commander_legality;
        let compatible = matches!(
            (first_leg, second_leg),
            (CommanderLegality::Partner, CommanderLegality::Partner)
                | (CommanderLegality::MultiSlot, CommanderLegality::MultiSlot)
        );
        if !compatible {
            issues.push(DeckLegalityIssue::IncompatibleCommanders {
                first: resolved[0].0.to_owned(),
                second: resolved[1].0.to_owned(),
            });
        }
    }

    identity
}

fn check_known_cards(
    deck: &DeckList,
    sections: &[DeckSection],
    catalog: &CardCatalogSnapshot,
    issues: &mut Vec<DeckLegalityIssue>,
) {
    let mut seen_unknown: BTreeMap<String, ()> = BTreeMap::new();
    for &section in sections {
        for entry in deck.section(section) {
            let key = entry.name.trim().to_ascii_lowercase();
            if catalog.find_by_name(&entry.name).is_none()
                && !is_basic_land_name(&entry.name)
                && seen_unknown.insert(key, ()).is_none()
            {
                issues.push(DeckLegalityIssue::UnknownCard {
                    card_name: entry.name.clone(),
                });
            }
        }
    }
}

fn check_copy_limits(
    deck: &DeckList,
    sections: &[DeckSection],
    max_copies: u32,
    catalog: &CardCatalogSnapshot,
    issues: &mut Vec<DeckLegalityIssue>,
) {
    let mut counts: BTreeMap<String, (String, u32, bool)> = BTreeMap::new();
    let mut seen_unknown: BTreeMap<String, ()> = BTreeMap::new();
    for &section in sections {
        for entry in deck.section(section) {
            let key = entry.name.trim().to_ascii_lowercase();
            let catalog_hit = catalog.find_by_name(&entry.name);
            let is_basic = is_basic_land_name(&entry.name)
                || catalog_hit.is_some_and(CatalogCardEntry::is_basic_land);
            if catalog_hit.is_none() && !is_basic && seen_unknown.insert(key.clone(), ()).is_none()
            {
                issues.push(DeckLegalityIssue::UnknownCard {
                    card_name: entry.name.clone(),
                });
            }
            let slot = counts
                .entry(key)
                .or_insert_with(|| (entry.name.clone(), 0, is_basic));
            slot.1 = slot.1.saturating_add(entry.quantity);
            slot.2 |= is_basic;
        }
    }

    for (_, (name, count, is_basic)) in counts {
        if !is_basic && count > max_copies {
            issues.push(DeckLegalityIssue::CopyLimitExceeded {
                card_name: name,
                max_copies,
                actual_copies: count,
            });
        }
    }
}
