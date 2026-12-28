//! Typed ViewModel records, filters, analytics, legality diagnostics, and saved-deck store.

use std::collections::BTreeMap;

use ef_core::spoiler_norm::strip_control_and_invisible;
use ef_decklist_import::DecklistFormat;
use ef_mtg_deckbuilder::{ColorMatchMode, DeckList, DeckSection, Rarity};
use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::DeckbuilderUiError;
use crate::format::{FormatId, normalize_card_key};
use crate::rule0::Rule0OverridePayload;

/// Active deck pane sections surfaced by the MTG Arena-style builder UI.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DeckPaneSection {
    /// Designated Commander (and optional Partner) slots.
    Commander,
    /// Primary playable deck list.
    #[default]
    Mainboard,
    /// Optional sideboard / wishboard.
    Sideboard,
}

impl DeckPaneSection {
    /// Converts into the underlying [`DeckSection`] used by `ef-mtg-deckbuilder`.
    #[must_use]
    pub const fn to_deck_section(self) -> DeckSection {
        match self {
            Self::Commander => DeckSection::Commander,
            Self::Mainboard => DeckSection::Deck,
            Self::Sideboard => DeckSection::Sideboard,
        }
    }
}

/// Legality status filter pill in the collection browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegalityFilter {
    /// Show every card in the collection regardless of legality.
    #[default]
    All,
    /// Show only cards legal under the active format and Rule-0 settings.
    LegalOnly,
    /// Show only banned, house-banned, restricted-violation, or color-identity-illegal cards.
    BannedOrIllegal,
    /// Show only cards explicitly unbanned or rescued by Rule-0 overrides.
    Rule0Unbanned,
}

/// Deterministic primary sort field for the collection browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionSort {
    /// Sort by Mana Value -> Name -> Rarity -> Color.
    #[default]
    ManaValue,
    /// Sort by Name -> MV -> Rarity -> Color.
    Name,
    /// Sort by Rarity -> MV -> Name -> Color.
    Rarity,
    /// Sort by Color Identity -> MV -> Name -> Rarity.
    Color,
}

/// Color pip filter state supporting `W`, `U`, `B`, `R`, `G`, and `C` (colorless).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ColorPipFilter {
    /// Selected colored mana pips (`W`/`U`/`B`/`R`/`G`).
    pub colors: ColorIdentity,
    /// Whether the colorless (`C`) pip pill is toggled on.
    pub colorless: bool,
    /// How selected pips match against a card's color identity.
    pub match_mode: ColorMatchMode,
}

impl ColorPipFilter {
    /// Returns `true` when no color or colorless pip pills are active.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.colors.is_empty() && !self.colorless
    }

    /// Toggles a colored pip pill (`W`, `U`, `B`, `R`, or `G`).
    pub fn toggle_color(&mut self, color: Color) {
        let bit = color.bit();
        let next = self.colors.bits() ^ bit;
        self.colors = rebuild_color_identity(next);
    }

    /// Toggles the colorless (`C`) pip pill.
    pub fn toggle_colorless(&mut self) {
        self.colorless = !self.colorless;
    }

    /// Clears all color and colorless pip pills.
    pub fn clear(&mut self) {
        self.colors = ColorIdentity::EMPTY;
        self.colorless = false;
    }

    /// Checks whether `card_identity` satisfies this pip filter.
    #[must_use]
    pub const fn matches(self, card_identity: ColorIdentity) -> bool {
        if self.is_empty() {
            return true;
        }
        if card_identity.is_empty() {
            return match self.match_mode {
                ColorMatchMode::Any => self.colorless,
                ColorMatchMode::SubsetOf => true,
                ColorMatchMode::Exact => self.colorless && self.colors.is_empty(),
            };
        }
        match self.match_mode {
            ColorMatchMode::Any => (card_identity.bits() & self.colors.bits()) != 0,
            ColorMatchMode::SubsetOf => card_identity.is_subset_of(self.colors),
            ColorMatchMode::Exact => !self.colorless && card_identity.bits() == self.colors.bits(),
        }
    }
}

/// Rebuilds a [`ColorIdentity`] from a 5-bit WUBRG mask using the public API.
#[must_use]
pub fn rebuild_color_identity(bits: u8) -> ColorIdentity {
    let mut out = ColorIdentity::EMPTY;
    for color in Color::ALL {
        if (bits & color.bit()) != 0 {
            out = out.union(ColorIdentity::from_color(color));
        }
    }
    out
}

/// Live filter configuration for the collection browser pane.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CollectionFilter {
    /// Free-text search matched case-insensitively against name and oracle text.
    pub search_text: String,
    /// Color identity pip toggles (`W`/`U`/`B`/`R`/`G`/`C`).
    pub color_pips: ColorPipFilter,
    /// Inclusive minimum mana value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_mv: Option<u32>,
    /// Inclusive maximum mana value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mv: Option<u32>,
    /// Optional case-insensitive substring matched against `type_line`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_filter: Option<String>,
    /// Legality filter pill.
    pub legality: LegalityFilter,
    /// When `true`, show only cards eligible for the Commander slot under active rules.
    pub commander_only: bool,
    /// Deterministic sorting mode.
    pub sort_by: CollectionSort,
}

impl CollectionFilter {
    /// Resets every filter knob to show the entire collection in canonical order.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// UI badge color tone attached to legality pills and diagnostic rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeTone {
    /// Fully legal under active format and Rule-0 rules.
    Green,
    /// Hard illegality (banned, house-banned, or color identity violation).
    Red,
    /// Warning or copy-cap restriction (restricted card, deck size mismatch).
    Amber,
    /// Legal specifically because a Rule-0 override allowed or unbanned it.
    Teal,
}

/// Per-card legality badge rendered in both collection rows and deck rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardLegalityBadge {
    /// Card is legal under baseline rules.
    Legal,
    /// Card is banned on the format's official banlist.
    Banned,
    /// Card is explicitly house-banned by the Lobby Admin.
    HouseBanned,
    /// Card is restricted (max 1 copy) on the format or house restricted list.
    Restricted,
    /// Card's color identity falls outside the combined commander color identity.
    ColorIdentityViolation,
    /// Card would normally be banned/off-color but is allowed by Rule-0 override.
    Rule0Allowed,
    /// Deck is missing a required commander in the command zone.
    MissingCommander,
    /// Designated commander or partner pairing is invalid for this format.
    InvalidCommander,
    /// Deck card count violates the format's minimum or maximum size bounds.
    DeckSizeViolation,
}

impl CardLegalityBadge {
    /// Visual tone corresponding to this badge.
    #[must_use]
    pub const fn tone(self) -> BadgeTone {
        match self {
            Self::Legal => BadgeTone::Green,
            Self::Banned
            | Self::HouseBanned
            | Self::ColorIdentityViolation
            | Self::MissingCommander
            | Self::InvalidCommander
            | Self::DeckSizeViolation => BadgeTone::Red,
            Self::Restricted => BadgeTone::Amber,
            Self::Rule0Allowed => BadgeTone::Teal,
        }
    }

    /// Returns `true` for badges representing an illegal/error state.
    #[must_use]
    pub const fn is_illegal(self) -> bool {
        matches!(
            self,
            Self::Banned
                | Self::HouseBanned
                | Self::ColorIdentityViolation
                | Self::MissingCommander
                | Self::InvalidCommander
                | Self::DeckSizeViolation
        )
    }

    /// Short uppercase pill label suitable for Arena-style UI badges.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Legal => "LEGAL",
            Self::Banned => "BANNED",
            Self::HouseBanned => "HOUSE BANNED",
            Self::Restricted => "RESTRICTED",
            Self::ColorIdentityViolation => "OFF-COLOR",
            Self::Rule0Allowed => "RULE-0",
            Self::MissingCommander => "MISSING CMDR",
            Self::InvalidCommander => "INVALID CMDR",
            Self::DeckSizeViolation => "DECK SIZE",
        }
    }
}

/// Severity classification for a deck legality diagnostic entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    /// Blocks deck legality.
    Error,
    /// Informational Rule-0 or restriction notice that does not invalidate the deck alone.
    Notice,
}

/// Navigation target invoked when the user clicks a legality diagnostic issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiagnosticJumpTarget {
    /// Focus the offending card in the browser and highlight its deck section.
    Card {
        /// Card name to focus.
        card_name: String,
        /// Section containing the card, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        section: Option<DeckPaneSection>,
    },
    /// Switch the collection browser legality filter pill.
    FilterLegality {
        /// Legality filter to activate.
        filter: LegalityFilter,
    },
    /// Jump straight to the Commander slot with `commander_only` enabled.
    CommanderSlot,
    /// Highlight the deck total count indicator.
    DeckSize,
}

/// Single clickable diagnostic row inside [`LegalitySummaryView`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalityDiagnosticItem {
    /// Stable 1-based row ID for click dispatch.
    pub id: usize,
    /// Severity level.
    pub severity: DiagnosticSeverity,
    /// Badge associated with this diagnostic.
    pub badge: CardLegalityBadge,
    /// Optional offending card name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_name: Option<String>,
    /// Optional section containing the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<DeckPaneSection>,
    /// Human-readable diagnostic explanation.
    pub message: String,
    /// Click jump destination.
    pub jump_target: DiagnosticJumpTarget,
}

/// Live legality report and per-card badges for the active deck and collection.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LegalitySummaryView {
    /// `true` when zero `DiagnosticSeverity::Error` items exist.
    pub is_legal: bool,
    /// Count of blocking legality errors.
    pub error_count: usize,
    /// Count of non-blocking informational notices (e.g., Rule-0 allowed cards).
    pub notice_count: usize,
    /// Combined commander color identity (`EMPTY` when no commander or color identity ignored).
    pub commander_identity: ColorIdentity,
    /// Per-card badges keyed by canonical lowercase card name.
    pub card_badges: BTreeMap<String, CardLegalityBadge>,
    /// Ordered clickable diagnostic rows.
    pub issues: Vec<LegalityDiagnosticItem>,
}

impl LegalitySummaryView {
    /// Looks up the badge for `card_name`, defaulting to [`CardLegalityBadge::Legal`].
    #[must_use]
    pub fn badge_for(&self, card_name: &str) -> CardLegalityBadge {
        self.card_badges
            .get(&normalize_card_key(card_name))
            .copied()
            .unwrap_or(CardLegalityBadge::Legal)
    }
}

/// Colored mana pip counts across nonland cards in canonical WUBRG order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ColorPipCounts {
    /// White pips (`W`).
    pub white: u32,
    /// Blue pips (`U`).
    pub blue: u32,
    /// Black pips (`B`).
    pub black: u32,
    /// Red pips (`R`).
    pub red: u32,
    /// Green pips (`G`).
    pub green: u32,
}

impl ColorPipCounts {
    /// Adds `amount` pips for `color`.
    pub fn add(&mut self, color: Color, amount: u32) {
        match color {
            Color::White => self.white = self.white.saturating_add(amount),
            Color::Blue => self.blue = self.blue.saturating_add(amount),
            Color::Black => self.black = self.black.saturating_add(amount),
            Color::Red => self.red = self.red.saturating_add(amount),
            Color::Green => self.green = self.green.saturating_add(amount),
        }
    }

    /// Reads pip count for `color`.
    #[must_use]
    pub const fn get(self, color: Color) -> u32 {
        match color {
            Color::White => self.white,
            Color::Blue => self.blue,
            Color::Black => self.black,
            Color::Red => self.red,
            Color::Green => self.green,
        }
    }
}

/// Primary card type counts across Commander + Mainboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CardTypeCounts {
    /// Land cards.
    pub land: u32,
    /// Creature cards (non-land).
    pub creature: u32,
    /// Instant cards.
    pub instant: u32,
    /// Sorcery cards.
    pub sorcery: u32,
    /// Artifact cards (when not Creature/Land).
    pub artifact: u32,
    /// Enchantment cards (when not Creature/Land).
    pub enchantment: u32,
    /// Planeswalker cards.
    pub planeswalker: u32,
    /// Any other card type.
    pub other: u32,
}

/// Integer-only deterministic deck analytics summary (zero float nondeterminism).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DeckAnalyticsView {
    /// Total cards counted across Commander + Mainboard.
    pub total_cards: u32,
    /// Total nonland cards counted across Commander + Mainboard.
    pub nonland_cards: u32,
    /// Total land cards counted across Commander + Mainboard.
    pub land_cards: u32,
    /// Sideboard card count.
    pub sideboard_cards: u32,
    /// Mana curve histogram for nonland cards across buckets `0, 1, 2, 3, 4, 5, 6, 7+`.
    pub mana_curve: [u32; 8],
    /// Colored pip breakdown in WUBRG order.
    pub color_pips: ColorPipCounts,
    /// Card type breakdown across primary types.
    pub type_counts: CardTypeCounts,
    /// Fixed-point average nonland mana value scaled by 100 (e.g., `340` = `3.40`).
    pub avg_mv_x100: u32,
}

impl DeckAnalyticsView {
    /// Formats [`Self::avg_mv_x100`] as a fixed two-decimal string (e.g., `"3.40"`).
    #[must_use]
    pub fn format_avg_mv(&self) -> String {
        format!("{}.{:02}", self.avg_mv_x100 / 100, self.avg_mv_x100 % 100)
    }
}

/// Total card count / target indicator displayed in the active deck header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCountIndicator {
    /// Total cards counting toward format size (commanders + mainboard).
    pub current: u32,
    /// Minimum required cards for the active format/override.
    pub target_min: u32,
    /// Optional maximum allowed cards for the active format/override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_max: Option<u32>,
    /// Number of commander cards slotted (0..=2).
    pub commanders: u32,
    /// Number of mainboard cards slotted.
    pub mainboard: u32,
    /// Number of sideboard cards slotted.
    pub sideboard: u32,
    /// Formatted display indicator (e.g., `"100/100"`, `"45/60"`, `"60/60+"`).
    pub label: String,
}

/// Projected row inside the filtered & sorted collection browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionRowView {
    /// Card name.
    pub name: String,
    /// Set code.
    pub set_code: String,
    /// Mana value.
    pub mana_value: u32,
    /// Color identity mask.
    pub color_identity: ColorIdentity,
    /// Display string for color identity (e.g., `"WU"`, `"C"`).
    pub color_identity_label: String,
    /// Card rarity.
    pub rarity: Rarity,
    /// Full type line.
    pub type_line: String,
    /// Copies currently in the active deck (Commander + Mainboard + Sideboard).
    pub copies_in_deck: u32,
    /// Eligible for the commander slot under active rules.
    pub can_be_commander: bool,
    /// Computed legality badge.
    pub badge: CardLegalityBadge,
    /// Badge visual tone.
    pub badge_tone: BadgeTone,
}

/// A single row inside a grouped active deck pane section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckRowView {
    /// Card name.
    pub name: String,
    /// Copy quantity in this section.
    pub quantity: u32,
    /// Mana value (0 if unknown in catalog).
    pub mana_value: u32,
    /// Type line (empty if unknown in catalog).
    pub type_line: String,
    /// Computed legality badge.
    pub badge: CardLegalityBadge,
    /// Visual badge tone.
    pub badge_tone: BadgeTone,
}

/// Complete read-only projection of the active deck pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveDeckView {
    /// Active deck display name.
    pub deck_name: String,
    /// Optional primary Commander slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commander: Option<DeckRowView>,
    /// Optional Partner Commander slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_commander: Option<DeckRowView>,
    /// Sorted mainboard rows.
    pub mainboard: Vec<DeckRowView>,
    /// Sorted sideboard rows.
    pub sideboard: Vec<DeckRowView>,
    /// Total count vs format target indicator.
    pub count_indicator: DeckCountIndicator,
}

/// Top-level projected Deckbuilder view combining deck, analytics, legality, and import/export metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckbuilderView {
    /// Active deck rows and count indicator.
    pub active_deck: ActiveDeckView,
    /// Integer-only deck analytics summary.
    pub analytics: DeckAnalyticsView,
    /// Live legality report and clickable diagnostics.
    pub legality: LegalitySummaryView,
    /// Auto-detected (or hinted) source format from the most recent decklist import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_import_format: Option<DecklistFormat>,
    /// Non-fatal warnings emitted by the most recent decklist import.
    #[serde(default)]
    pub import_warnings: Vec<String>,
    /// Active export target format.
    pub export_format: DecklistFormat,
}

/// Saved custom deck record stored inside [`SavedDeckStore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedDeckRecord {
    /// Stable deterministic slug identifier.
    pub id: String,
    /// Human-readable deck title.
    pub name: String,
    /// Target format slug.
    pub format: FormatId,
    /// Full multi-section decklist.
    pub deck: DeckList,
    /// Optional Rule-0 override snapshot saved alongside this deck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule0_snapshot: Option<Rule0OverridePayload>,
    /// Deterministic FNV-1a digest of the record's contents.
    pub digest: u64,
}

impl SavedDeckRecord {
    /// Creates a new record and computes its deterministic digest.
    #[must_use]
    pub fn new(
        id: String,
        name: String,
        format: FormatId,
        mut deck: DeckList,
        rule0_snapshot: Option<Rule0OverridePayload>,
    ) -> Self {
        deck.name = Some(name.clone());
        let mut record = Self {
            id,
            name,
            format,
            deck,
            rule0_snapshot,
            digest: 0,
        };
        record.recompute_digest();
        record
    }

    /// Recomputes [`Self::digest`] deterministically over `(id, name, format, deck, rule0_snapshot)`.
    pub fn recompute_digest(&mut self) {
        self.digest = json_digest(&(
            &self.id,
            &self.name,
            self.format,
            &self.deck,
            &self.rule0_snapshot,
        ));
    }
}

/// Deterministic JSON-backed store for named custom decks.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SavedDeckStore {
    /// Decks keyed by deterministic slug ID (`BTreeMap` guarantees sorted output).
    pub decks: BTreeMap<String, SavedDeckRecord>,
}

impl SavedDeckStore {
    /// Creates an empty saved deck store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Generates a deterministic unique slug for `name`.
    #[must_use]
    pub fn make_unique_id(&self, name: &str) -> String {
        let mut base = String::new();
        let mut last_dash = false;
        for ch in name.trim().to_ascii_lowercase().chars() {
            if ch.is_ascii_alphanumeric() {
                base.push(ch);
                last_dash = false;
            } else if !last_dash && !base.is_empty() {
                base.push('-');
                last_dash = true;
            }
        }
        let base = base.trim_end_matches('-');
        let stem = if base.is_empty() { "deck" } else { base };
        if !self.decks.contains_key(stem) {
            return stem.to_owned();
        }
        let mut suffix = 2u32;
        loop {
            let candidate = format!("{stem}-{suffix}");
            if !self.decks.contains_key(&candidate) {
                return candidate;
            }
            suffix = suffix.saturating_add(1);
        }
    }

    /// Inserts a new saved deck record or replaces an existing record with `existing_id`.
    pub fn upsert(
        &mut self,
        existing_id: Option<&str>,
        name: &str,
        format: FormatId,
        deck: DeckList,
        rule0_snapshot: Option<Rule0OverridePayload>,
    ) -> Result<SavedDeckRecord, DeckbuilderUiError> {
        let cleaned = strip_control_and_invisible(name);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return Err(DeckbuilderUiError::EmptyDeckName);
        }
        let id = match existing_id {
            Some(id) if self.decks.contains_key(id) => id.to_owned(),
            _ => self.make_unique_id(trimmed),
        };
        let record =
            SavedDeckRecord::new(id.clone(), trimmed.to_owned(), format, deck, rule0_snapshot);
        self.decks.insert(id, record.clone());
        Ok(record)
    }

    /// Looks up a saved deck by ID.
    #[must_use]
    pub fn get(&self, deck_id: &str) -> Option<&SavedDeckRecord> {
        self.decks.get(deck_id)
    }

    /// Renames an existing saved deck in place and refreshes its digest.
    pub fn rename(
        &mut self,
        deck_id: &str,
        new_name: &str,
    ) -> Result<SavedDeckRecord, DeckbuilderUiError> {
        let cleaned = strip_control_and_invisible(new_name);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return Err(DeckbuilderUiError::EmptyDeckName);
        }
        let record =
            self.decks
                .get_mut(deck_id)
                .ok_or_else(|| DeckbuilderUiError::SavedDeckNotFound {
                    deck_id: deck_id.to_owned(),
                })?;
        record.name = trimmed.to_owned();
        record.deck.name = Some(trimmed.to_owned());
        record.recompute_digest();
        Ok(record.clone())
    }

    /// Duplicates an existing saved deck under `new_name` with a fresh unique ID.
    pub fn duplicate(
        &mut self,
        deck_id: &str,
        new_name: &str,
    ) -> Result<SavedDeckRecord, DeckbuilderUiError> {
        let cleaned = strip_control_and_invisible(new_name);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            return Err(DeckbuilderUiError::EmptyDeckName);
        }
        let source = self
            .decks
            .get(deck_id)
            .ok_or_else(|| DeckbuilderUiError::SavedDeckNotFound {
                deck_id: deck_id.to_owned(),
            })?
            .clone();
        let new_id = self.make_unique_id(trimmed);
        let copy = SavedDeckRecord::new(
            new_id.clone(),
            trimmed.to_owned(),
            source.format,
            source.deck,
            source.rule0_snapshot,
        );
        self.decks.insert(new_id, copy.clone());
        Ok(copy)
    }

    /// Deletes a saved deck by ID, returning the removed record.
    pub fn delete(&mut self, deck_id: &str) -> Result<SavedDeckRecord, DeckbuilderUiError> {
        self.decks
            .remove(deck_id)
            .ok_or_else(|| DeckbuilderUiError::SavedDeckNotFound {
                deck_id: deck_id.to_owned(),
            })
    }

    /// Serializes the entire store deterministically to pretty JSON.
    pub fn to_json_pretty(&self) -> Result<String, DeckbuilderUiError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parses a saved deck store from JSON and verifies/recomputes digests.
    pub fn from_json(json: &str) -> Result<Self, DeckbuilderUiError> {
        let mut store: Self = serde_json::from_str(json)?;
        for record in store.decks.values_mut() {
            record.recompute_digest();
        }
        Ok(store)
    }

    /// Computes a deterministic 64-bit FNV-1a digest over all saved decks.
    #[must_use]
    pub fn digest(&self) -> u64 {
        json_digest(self)
    }
}
