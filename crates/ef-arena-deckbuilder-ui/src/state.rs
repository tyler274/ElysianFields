//! Pure-Rust deterministic reducer and ViewModel for the MTG Arena-style decklist builder.

use std::collections::BTreeMap;

use ef_core::spoiler_norm::strip_control_and_invisible;
use ef_decklist_import::{
    DeckEntry as ImportDeckEntry, DeckSection as ImportDeckSection, DecklistFormat,
    FormatDetection, ImportedDecklist, detect_format as detect_universal_format,
    export_decklist as export_universal_decklist, import_decklist as import_universal_decklist,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckList, Rarity, export_decklist,
    is_basic_land_name, parse_decklist,
};
use ef_mtg_rules::{Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::format::{FormatBanlistAnnotations, FormatId, normalize_card_key};
use crate::rule0::{
    LobbyAdminCommand, LobbyRole, Rule0EditorState, Rule0OverridePayload, Rule0Preset, Rule0Toggle,
};
use crate::view::{
    ActiveDeckView, CardLegalityBadge, CardTypeCounts, CollectionFilter, CollectionRowView,
    CollectionSort, ColorPipCounts, DeckAnalyticsView, DeckCountIndicator, DeckPaneSection,
    DeckRowView, DeckbuilderView, DiagnosticJumpTarget, DiagnosticSeverity, LegalityDiagnosticItem,
    LegalityFilter, LegalitySummaryView, SavedDeckStore,
};

/// Maximum byte length for user-facing diagnostic and error messages.
pub const MAX_DECKBUILDER_DIAG_BYTES: usize = 256;

/// Maximum number of non-fatal import warnings retained on deckbuilder state.
pub const MAX_IMPORT_WARNINGS: usize = 64;

/// Maps control and non-ASCII characters to `'?'` and truncates safely at `max_bytes`.
fn sanitize_ascii_diag(raw: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_bytes));
    for ch in raw.chars() {
        if out.len() >= max_bytes {
            break;
        }
        if ch.is_ascii() && (' '..='~').contains(&ch) {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

const fn default_export_format() -> DecklistFormat {
    DecklistFormat::MtgaText
}

/// Inputs dispatched from a GUI shell (desktop, Bevy, or web/wasm) into [`DeckbuilderState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "input", rename_all = "snake_case")]
pub enum DeckbuilderInput {
    /// Switch the target format and reset Rule-0 draft to that format's defaults.
    SelectFormat {
        /// New format identifier.
        format: FormatId,
    },
    /// Replace offline banlist/restricted annotations for the active format.
    SyncFormatAnnotations {
        /// Ban/restricted card list annotations.
        annotations: FormatBanlistAnnotations,
    },
    /// Update free-text collection search query.
    SetSearchText {
        /// Search substring matched against card name and oracle text.
        text: String,
    },
    /// Toggle a colored pip pill (`W`, `U`, `B`, `R`, or `G`) in the collection filter.
    ToggleColorPip {
        /// Color to toggle.
        color: Color,
    },
    /// Toggle the colorless (`C`) pip pill in the collection filter.
    ToggleColorlessPip,
    /// Set the mana value filter bounds (`min`, `max`).
    SetManaValueRange {
        /// Optional inclusive minimum mana value.
        min: Option<u32>,
        /// Optional inclusive maximum mana value.
        max: Option<u32>,
    },
    /// Set or clear the card type-line substring filter.
    SetTypeFilter {
        /// Type substring (`None` or empty clears the filter).
        card_type: Option<String>,
    },
    /// Switch the collection legality filter pill.
    SetLegalityFilter {
        /// Legality filter mode.
        filter: LegalityFilter,
    },
    /// Toggle the commander-eligible filter switch.
    SetCommanderOnlyFilter {
        /// Whether to restrict browser rows to eligible commanders.
        enabled: bool,
    },
    /// Change the deterministic collection sort field.
    SetSortBy {
        /// Sort key.
        sort_by: CollectionSort,
    },
    /// Clear all collection browser filters back to default.
    ResetFilters,
    /// Rename the active deck buffer.
    SetDeckName {
        /// New deck display name.
        name: String,
    },
    /// Assign the primary Commander slot.
    SetCommander {
        /// Card name to place in the primary Commander slot.
        card_name: String,
    },
    /// Assign the optional Partner Commander slot.
    SetPartnerCommander {
        /// Card name to place in the Partner Commander slot.
        card_name: String,
    },
    /// Clear the primary Commander slot.
    ClearCommander,
    /// Clear the Partner Commander slot.
    ClearPartnerCommander,
    /// Add `quantity` copies of a card to a deck section (click or drag-and-drop).
    AddCard {
        /// Target deck pane section.
        section: DeckPaneSection,
        /// Printed card name.
        card_name: String,
        /// Copies to add (values of `0` are ignored).
        quantity: u32,
    },
    /// Increment a card's quantity by `+1` in `section`.
    IncrementCard {
        /// Section containing the card.
        section: DeckPaneSection,
        /// Card name.
        card_name: String,
    },
    /// Decrement a card's quantity by `-1` in `section`, removing the row at `0`.
    DecrementCard {
        /// Section containing the card.
        section: DeckPaneSection,
        /// Card name.
        card_name: String,
    },
    /// Remove every copy of `card_name` from `section`.
    RemoveCard {
        /// Section containing the card.
        section: DeckPaneSection,
        /// Card name.
        card_name: String,
    },
    /// Move one copy of `card_name` between deck sections.
    MoveCard {
        /// Source section.
        from: DeckPaneSection,
        /// Destination section.
        to: DeckPaneSection,
        /// Card name.
        card_name: String,
    },
    /// Click a legality diagnostic row to jump straight to its offending card/filter.
    ClickDiagnosticIssue {
        /// 1-based issue identifier from [`LegalitySummaryView::issues`].
        issue_id: usize,
    },
    /// Import an MTGA/Commander plain-text decklist into the active deck.
    ImportMtgaText {
        /// Raw multi-line decklist text.
        text: String,
    },
    /// Import a decklist in any of the 13 supported internet formats via `ef-decklist-import`.
    ImportUniversalDecklist {
        /// Raw decklist payload (plain text, CSV, JSON, or XML).
        text: String,
        /// Optional explicit format hint; when `None`, the format is auto-detected.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        format_hint: Option<DecklistFormat>,
    },
    /// Export the active deck as canonical MTGA/Commander plain text.
    ExportMtgaText,
    /// Export the active deck in the currently selected [`DeckbuilderState::export_format`].
    ExportCurrentFormat,
    /// Select the target export format used for previews and universal exports.
    SetExportFormat {
        /// Desired export format.
        format: DecklistFormat,
    },
    /// Save the active deck into the JSON store (updates active ID or inserts new).
    SaveCurrentDeck,
    /// Save the active deck into the JSON store under a new explicit name.
    SaveDeckAs {
        /// Deck title for the new saved record.
        name: String,
    },
    /// Load a saved deck by ID into the active deck editor.
    LoadSavedDeck {
        /// Saved deck slug ID.
        deck_id: String,
    },
    /// Rename an existing saved deck record.
    RenameSavedDeck {
        /// Saved deck slug ID.
        deck_id: String,
        /// New display name.
        new_name: String,
    },
    /// Duplicate an existing saved deck record.
    DuplicateSavedDeck {
        /// Source saved deck slug ID.
        deck_id: String,
        /// Name for the duplicate copy.
        new_name: String,
    },
    /// Delete a saved deck record from the store.
    DeleteSavedDeck {
        /// Saved deck slug ID.
        deck_id: String,
    },
    /// Serialize the saved deck store to pretty JSON.
    ExportSavedDecksJson,
    /// Replace the saved deck store from a serialized JSON payload.
    ImportSavedDecksJson {
        /// Serialized [`SavedDeckStore`] JSON.
        json: String,
    },
    /// Toggle a boolean Lobby Admin Rule-0 policy knob.
    SetRule0Toggle {
        /// Toggle identifier.
        toggle: Rule0Toggle,
        /// Desired boolean state.
        enabled: bool,
    },
    /// Add a card to the Rule-0 explicit unban list.
    Rule0AddUnbanned {
        /// Card name to unban.
        card_name: String,
    },
    /// Remove a card from the Rule-0 explicit unban list.
    Rule0RemoveUnbanned {
        /// Card name to remove.
        card_name: String,
    },
    /// Add a card to the Rule-0 house ban list.
    Rule0AddHouseBanned {
        /// Card name to house-ban.
        card_name: String,
    },
    /// Remove a card from the Rule-0 house ban list.
    Rule0RemoveHouseBanned {
        /// Card name to remove.
        card_name: String,
    },
    /// Add a card to the Rule-0 house restricted list (max 1 copy).
    Rule0AddHouseRestricted {
        /// Card name to restrict.
        card_name: String,
    },
    /// Remove a card from the Rule-0 house restricted list.
    Rule0RemoveHouseRestricted {
        /// Card name to remove.
        card_name: String,
    },
    /// Set the Rule-0 non-basic copy limit (`None` = unlimited).
    Rule0SetCopyLimit {
        /// Optional maximum copies per non-basic card.
        limit: Option<u32>,
    },
    /// Set the Rule-0 minimum and optional maximum deck sizes.
    Rule0SetDeckSize {
        /// Minimum total cards.
        min: u32,
        /// Optional maximum total cards.
        max: Option<u32>,
    },
    /// Set the Rule-0 starting life total.
    Rule0SetStartingLife {
        /// Starting life total.
        life: u32,
    },
    /// Set the Rule-0 maximum mana value per card (`None` = no cap).
    Rule0SetMaxManaValue {
        /// Optional mana value cap (e.g., `Some(3)` for Tiny Leaders).
        max_mv: Option<u32>,
    },
    /// Apply a one-click Lobby Admin Rule-0 preset button.
    ApplyRule0Preset {
        /// Preset to apply.
        preset: Rule0Preset,
    },
    /// Commit the current Rule-0 override and emit [`LobbyAdminCommand::ApplyRulesetOverride`].
    CommitRule0Override,
}

/// Typed outputs emitted by [`DeckbuilderState::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DeckbuilderAction {
    /// Active format switched.
    FormatChanged {
        /// Newly selected format.
        format: FormatId,
    },
    /// Active deck contents changed and analytics/legality refreshed.
    DeckUpdated {
        /// Total cards counting toward format size.
        total_cards: u32,
        /// Whether the deck is now legal under active format and Rule-0 settings.
        is_legal: bool,
    },
    /// Diagnostic issue jump executed.
    JumpedToDiagnostic {
        /// Clicked issue identifier.
        issue_id: usize,
        /// Optional offending card name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        card_name: Option<String>,
        /// Target navigation instruction for the shell.
        target: DiagnosticJumpTarget,
    },
    /// Plain-text MTGA decklist imported successfully.
    DeckImported {
        /// Imported deck name.
        name: String,
        /// Number of commander cards imported.
        commander_count: usize,
        /// Number of mainboard cards imported.
        mainboard_count: usize,
        /// Number of sideboard cards imported.
        sideboard_count: usize,
    },
    /// Plain-text MTGA import failed cleanly without modifying the active deck.
    ImportFailed {
        /// Optional 1-based line number where parsing failed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_number: Option<usize>,
        /// User-friendly error message.
        message: String,
    },
    /// Active deck exported to canonical MTGA plain text or selected universal format.
    DeckExported {
        /// Serialized decklist payload.
        text: String,
    },
    /// Active decklist export target format changed.
    ExportFormatChanged {
        /// Newly selected export format.
        format: DecklistFormat,
    },
    /// Saved deck store updated.
    SavedDeckUpdated {
        /// Affected saved deck ID.
        deck_id: String,
        /// Affected saved deck display name.
        name: String,
        /// Updated deterministic digest of the saved record.
        digest: u64,
    },
    /// Saved deck loaded into the active editor.
    SavedDeckLoaded {
        /// Loaded saved deck ID.
        deck_id: String,
        /// Loaded saved deck name.
        name: String,
    },
    /// Saved deck removed from the store.
    SavedDeckDeleted {
        /// Removed saved deck ID.
        deck_id: String,
    },
    /// Saved deck store serialized to JSON.
    SavedDecksJsonExported {
        /// Pretty JSON snapshot of the saved deck store.
        json: String,
        /// Deterministic digest of the exported store.
        digest: u64,
    },
    /// Saved deck store loaded from JSON.
    SavedDecksJsonImported {
        /// Number of saved decks loaded.
        deck_count: usize,
        /// Deterministic digest of the imported store.
        digest: u64,
    },
    /// A requested deck store or input operation failed cleanly.
    OperationFailed {
        /// User-friendly failure message.
        message: String,
    },
    /// Lobby Admin Rule-0 draft updated.
    Rule0DraftUpdated {
        /// Deterministic FNV-1a digest of the updated draft override payload.
        override_digest: u64,
        /// Preset applied, if the update came from a preset button.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<Rule0Preset>,
    },
    /// Typed lobby command ready for Bevy GUI and TCP lobby transport.
    EmitLobbyCommand(LobbyAdminCommand),
    /// Non-admin attempted a restricted Lobby Admin Rule-0 operation.
    RejectedNonAdmin {
        /// Action label that was denied.
        attempted_action: String,
        /// Clear user-facing rejection explanation.
        message: String,
    },
}

/// Complete pure-Rust ViewModel state for the MTG Arena-style Deckbuilder & Rule-0 Editor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckbuilderState {
    /// Currently selected format.
    pub format: FormatId,
    /// Card catalog snapshot backing the collection browser, analytics, and legality checks.
    pub catalog: CardCatalogSnapshot,
    /// Offline banlist and restricted-list annotations for the active format.
    pub annotations: FormatBanlistAnnotations,
    /// Live collection browser filters and sort key.
    pub filter: CollectionFilter,
    /// Active deck name.
    pub deck_name: String,
    /// Optional saved deck ID corresponding to the currently edited deck.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_saved_deck_id: Option<String>,
    /// Primary Commander slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commander: Option<DeckEntry>,
    /// Optional Partner Commander slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner_commander: Option<DeckEntry>,
    /// Active mainboard entries.
    pub mainboard: Vec<DeckEntry>,
    /// Active sideboard entries.
    pub sideboard: Vec<DeckEntry>,
    /// Active section focus updated by edits and diagnostic jumps.
    pub active_section: DeckPaneSection,
    /// Currently focused card name (e.g., after clicking a legality diagnostic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focused_card: Option<String>,
    /// Last user-facing import/export error banner, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    /// Auto-detected (or hinted) source format from the most recent decklist import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_import_format: Option<DecklistFormat>,
    /// Non-fatal warnings emitted by the most recent decklist import.
    #[serde(default)]
    pub import_warnings: Vec<String>,
    /// Active target format for decklist exports and previews.
    #[serde(default = "default_export_format")]
    pub export_format: DecklistFormat,
    /// Lobby Admin Rule-0 editor state.
    pub rule0_editor: Rule0EditorState,
    /// Saved custom decks JSON store.
    pub saved_decks: SavedDeckStore,
    /// Most recently computed integer-only deck analytics.
    pub analytics: DeckAnalyticsView,
    /// Most recently computed clickable legality summary.
    pub legality: LegalitySummaryView,
}

impl DeckbuilderState {
    /// Constructs a new deckbuilder state with default Commander format rules.
    #[must_use]
    pub fn new(
        catalog: CardCatalogSnapshot,
        format: FormatId,
        lobby_id: impl Into<String>,
        role: LobbyRole,
    ) -> Self {
        let mut state = Self {
            format,
            catalog,
            annotations: FormatBanlistAnnotations::default_for(format),
            filter: CollectionFilter::default(),
            deck_name: format!("Untitled {} Deck", format.display_name()),
            active_saved_deck_id: None,
            commander: None,
            partner_commander: None,
            mainboard: Vec::new(),
            sideboard: Vec::new(),
            active_section: DeckPaneSection::Mainboard,
            focused_card: None,
            last_error: None,
            detected_import_format: None,
            import_warnings: Vec::new(),
            export_format: DecklistFormat::MtgaText,
            rule0_editor: Rule0EditorState::new(lobby_id, format, role),
            saved_decks: SavedDeckStore::new(),
            analytics: DeckAnalyticsView::default(),
            legality: LegalitySummaryView::default(),
        };
        state.recompute_derived();
        state
    }

    /// Processes a single [`DeckbuilderInput`] deterministically and emits typed actions.
    pub fn apply(&mut self, input: DeckbuilderInput) -> Vec<DeckbuilderAction> {
        match input {
            DeckbuilderInput::SelectFormat { format } => {
                self.format = format;
                self.annotations = FormatBanlistAnnotations::default_for(format);
                self.rule0_editor.overrides = Rule0OverridePayload::from_format_defaults(format);
                self.rule0_editor.active_preset = None;
                self.rule0_editor.has_uncommitted_changes = false;
                self.last_error = None;
                self.recompute_derived();
                vec![DeckbuilderAction::FormatChanged { format }]
            }
            DeckbuilderInput::SyncFormatAnnotations { annotations } => {
                self.annotations = annotations;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::SetSearchText { text } => {
                self.filter.search_text = strip_control_and_invisible(&text);
                Vec::new()
            }
            DeckbuilderInput::ToggleColorPip { color } => {
                self.filter.color_pips.toggle_color(color);
                Vec::new()
            }
            DeckbuilderInput::ToggleColorlessPip => {
                self.filter.color_pips.toggle_colorless();
                Vec::new()
            }
            DeckbuilderInput::SetManaValueRange { min, max } => {
                self.filter.min_mv = min;
                self.filter.max_mv = max;
                Vec::new()
            }
            DeckbuilderInput::SetTypeFilter { card_type } => {
                self.filter.type_filter = card_type
                    .map(|s| s.trim().to_owned())
                    .filter(|s| !s.is_empty());
                Vec::new()
            }
            DeckbuilderInput::SetLegalityFilter { filter } => {
                self.filter.legality = filter;
                Vec::new()
            }
            DeckbuilderInput::SetCommanderOnlyFilter { enabled } => {
                self.filter.commander_only = enabled;
                Vec::new()
            }
            DeckbuilderInput::SetSortBy { sort_by } => {
                self.filter.sort_by = sort_by;
                Vec::new()
            }
            DeckbuilderInput::ResetFilters => {
                self.filter.reset();
                Vec::new()
            }
            DeckbuilderInput::SetDeckName { name } => {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    return vec![self.fail_op("Deck name cannot be empty.")];
                }
                self.deck_name = trimmed.to_owned();
                self.last_error = None;
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::SetCommander { card_name } => {
                let trimmed = card_name.trim();
                if trimmed.is_empty() {
                    return vec![self.fail_op("Commander card name cannot be empty.")];
                }
                self.commander = Some(DeckEntry::new(1, trimmed));
                self.active_section = DeckPaneSection::Commander;
                self.focused_card = Some(trimmed.to_owned());
                self.last_error = None;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::SetPartnerCommander { card_name } => {
                let trimmed = card_name.trim();
                if trimmed.is_empty() {
                    return vec![self.fail_op("Partner commander card name cannot be empty.")];
                }
                self.partner_commander = Some(DeckEntry::new(1, trimmed));
                self.active_section = DeckPaneSection::Commander;
                self.focused_card = Some(trimmed.to_owned());
                self.last_error = None;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::ClearCommander => {
                self.commander = None;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::ClearPartnerCommander => {
                self.partner_commander = None;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::AddCard {
                section,
                card_name,
                quantity,
            } => {
                if quantity == 0 {
                    return Vec::new();
                }
                let trimmed = card_name.trim();
                if trimmed.is_empty() {
                    return vec![self.fail_op("Card name cannot be empty.")];
                }
                match section {
                    DeckPaneSection::Commander => {
                        if self.commander.is_none() {
                            self.commander = Some(DeckEntry::new(1, trimmed));
                        } else if self.partner_commander.is_none() {
                            self.partner_commander = Some(DeckEntry::new(1, trimmed));
                        } else {
                            self.commander = Some(DeckEntry::new(1, trimmed));
                        }
                    }
                    DeckPaneSection::Mainboard => add_entry(&mut self.mainboard, trimmed, quantity),
                    DeckPaneSection::Sideboard => add_entry(&mut self.sideboard, trimmed, quantity),
                }
                self.active_section = section;
                self.focused_card = Some(trimmed.to_owned());
                self.last_error = None;
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::IncrementCard { section, card_name } => {
                self.apply(DeckbuilderInput::AddCard {
                    section,
                    card_name,
                    quantity: 1,
                })
            }
            DeckbuilderInput::DecrementCard { section, card_name } => {
                match section {
                    DeckPaneSection::Commander => {
                        if self
                            .partner_commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.partner_commander = None;
                        } else if self
                            .commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.commander = None;
                        }
                    }
                    DeckPaneSection::Mainboard => {
                        decrement_entry(&mut self.mainboard, &card_name, 1);
                    }
                    DeckPaneSection::Sideboard => {
                        decrement_entry(&mut self.sideboard, &card_name, 1);
                    }
                }
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::RemoveCard { section, card_name } => {
                match section {
                    DeckPaneSection::Commander => {
                        if self
                            .partner_commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.partner_commander = None;
                        } else if self
                            .commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.commander = None;
                        }
                    }
                    DeckPaneSection::Mainboard => remove_entry(&mut self.mainboard, &card_name),
                    DeckPaneSection::Sideboard => remove_entry(&mut self.sideboard, &card_name),
                }
                self.recompute_derived();
                vec![self.deck_updated_action()]
            }
            DeckbuilderInput::MoveCard {
                from,
                to,
                card_name,
            } => {
                if from == to {
                    return Vec::new();
                }
                let removed = match from {
                    DeckPaneSection::Commander => {
                        if self
                            .partner_commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.partner_commander.take().map(|e| e.name)
                        } else if self
                            .commander
                            .as_ref()
                            .is_some_and(|e| e.name.eq_ignore_ascii_case(card_name.trim()))
                        {
                            self.commander.take().map(|e| e.name)
                        } else {
                            None
                        }
                    }
                    DeckPaneSection::Mainboard => {
                        decrement_entry(&mut self.mainboard, &card_name, 1)
                    }
                    DeckPaneSection::Sideboard => {
                        decrement_entry(&mut self.sideboard, &card_name, 1)
                    }
                };
                if let Some(name) = removed {
                    return self.apply(DeckbuilderInput::AddCard {
                        section: to,
                        card_name: name,
                        quantity: 1,
                    });
                }
                Vec::new()
            }
            DeckbuilderInput::ClickDiagnosticIssue { issue_id } => {
                self.handle_diagnostic_click(issue_id)
            }
            DeckbuilderInput::ImportMtgaText { text } => self.handle_mtga_import(&text),
            DeckbuilderInput::ImportUniversalDecklist { text, format_hint } => {
                self.handle_universal_import(&text, format_hint)
            }
            DeckbuilderInput::ExportMtgaText => {
                let text = self.export_mtga_text();
                vec![DeckbuilderAction::DeckExported { text }]
            }
            DeckbuilderInput::ExportCurrentFormat => {
                let text = self.export_current_format();
                vec![DeckbuilderAction::DeckExported { text }]
            }
            DeckbuilderInput::SetExportFormat { format } => {
                self.export_format = format;
                vec![DeckbuilderAction::ExportFormatChanged { format }]
            }
            DeckbuilderInput::SaveCurrentDeck => {
                let name = self.deck_name.clone();
                let active_id = self.active_saved_deck_id.clone();
                self.save_deck_inner(active_id.as_deref(), &name)
            }
            DeckbuilderInput::SaveDeckAs { name } => self.save_deck_inner(None, &name),
            DeckbuilderInput::LoadSavedDeck { deck_id } => self.load_saved_deck(&deck_id),
            DeckbuilderInput::RenameSavedDeck { deck_id, new_name } => {
                match self.saved_decks.rename(&deck_id, &new_name) {
                    Ok(record) => {
                        if self.active_saved_deck_id.as_deref() == Some(deck_id.as_str()) {
                            self.deck_name = record.name.clone();
                        }
                        self.last_error = None;
                        vec![DeckbuilderAction::SavedDeckUpdated {
                            deck_id: record.id,
                            name: record.name,
                            digest: record.digest,
                        }]
                    }
                    Err(err) => vec![self.fail_op(err.to_string())],
                }
            }
            DeckbuilderInput::DuplicateSavedDeck { deck_id, new_name } => {
                match self.saved_decks.duplicate(&deck_id, &new_name) {
                    Ok(record) => {
                        self.last_error = None;
                        vec![DeckbuilderAction::SavedDeckUpdated {
                            deck_id: record.id,
                            name: record.name,
                            digest: record.digest,
                        }]
                    }
                    Err(err) => vec![self.fail_op(err.to_string())],
                }
            }
            DeckbuilderInput::DeleteSavedDeck { deck_id } => {
                match self.saved_decks.delete(&deck_id) {
                    Ok(removed) => {
                        if self.active_saved_deck_id.as_deref() == Some(deck_id.as_str()) {
                            self.active_saved_deck_id = None;
                        }
                        self.last_error = None;
                        vec![DeckbuilderAction::SavedDeckDeleted {
                            deck_id: removed.id,
                        }]
                    }
                    Err(err) => vec![self.fail_op(err.to_string())],
                }
            }
            DeckbuilderInput::ExportSavedDecksJson => match self.saved_decks.to_json_pretty() {
                Ok(json) => {
                    let digest = self.saved_decks.digest();
                    self.last_error = None;
                    vec![DeckbuilderAction::SavedDecksJsonExported { json, digest }]
                }
                Err(err) => vec![self.fail_op(err.to_string())],
            },
            DeckbuilderInput::ImportSavedDecksJson { json } => {
                match SavedDeckStore::from_json(&json) {
                    Ok(store) => {
                        let deck_count = store.decks.len();
                        let digest = store.digest();
                        self.saved_decks = store;
                        self.last_error = None;
                        vec![DeckbuilderAction::SavedDecksJsonImported { deck_count, digest }]
                    }
                    Err(err) => vec![self.fail_op(err.to_string())],
                }
            }
            DeckbuilderInput::SetRule0Toggle { toggle, enabled } => {
                self.apply_rule0_mutation(toggle.as_str(), |editor| {
                    editor.overrides.set_toggle(toggle, enabled);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0AddUnbanned { card_name } => {
                self.apply_rule0_mutation("add_unbanned_card", |editor| {
                    editor.overrides.add_unbanned_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0RemoveUnbanned { card_name } => {
                self.apply_rule0_mutation("remove_unbanned_card", |editor| {
                    editor.overrides.remove_unbanned_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0AddHouseBanned { card_name } => {
                self.apply_rule0_mutation("add_house_banned_card", |editor| {
                    editor.overrides.add_house_banned_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0RemoveHouseBanned { card_name } => {
                self.apply_rule0_mutation("remove_house_banned_card", |editor| {
                    editor.overrides.remove_house_banned_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0AddHouseRestricted { card_name } => {
                self.apply_rule0_mutation("add_house_restricted_card", |editor| {
                    editor.overrides.add_house_restricted_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0RemoveHouseRestricted { card_name } => self
                .apply_rule0_mutation("remove_house_restricted_card", |editor| {
                    editor.overrides.remove_house_restricted_card(&card_name);
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                }),
            DeckbuilderInput::Rule0SetCopyLimit { limit } => {
                self.apply_rule0_mutation("set_copy_limit", |editor| {
                    editor.overrides.copy_limit = limit;
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0SetDeckSize { min, max } => {
                self.apply_rule0_mutation("set_deck_size", |editor| {
                    editor.overrides.min_deck_size = min;
                    editor.overrides.max_deck_size = max;
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0SetStartingLife { life } => {
                self.apply_rule0_mutation("set_starting_life", |editor| {
                    editor.overrides.starting_life = life;
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::Rule0SetMaxManaValue { max_mv } => {
                self.apply_rule0_mutation("set_max_mana_value", |editor| {
                    editor.overrides.max_mana_value = max_mv;
                    editor.active_preset = None;
                    editor.has_uncommitted_changes = true;
                })
            }
            DeckbuilderInput::ApplyRule0Preset { preset } => {
                if !self.rule0_editor.is_lobby_admin() {
                    return vec![reject_non_admin("apply_rule0_preset")];
                }
                let next_format = self.rule0_editor.apply_preset(preset, self.format);
                self.format = next_format;
                self.annotations = FormatBanlistAnnotations::default_for(next_format);
                self.recompute_derived();
                let override_digest = self.rule0_editor.overrides.digest();
                vec![
                    DeckbuilderAction::FormatChanged {
                        format: next_format,
                    },
                    DeckbuilderAction::Rule0DraftUpdated {
                        override_digest,
                        preset: Some(preset),
                    },
                    self.deck_updated_action(),
                ]
            }
            DeckbuilderInput::CommitRule0Override => {
                if !self.rule0_editor.is_lobby_admin() {
                    return vec![reject_non_admin("commit_rule0_override")];
                }
                let cmd = self.rule0_editor.commit(self.format);
                vec![DeckbuilderAction::EmitLobbyCommand(cmd)]
            }
        }
    }

    /// Exports the active deck into an `ef-mtg-deckbuilder` [`DeckList`].
    #[must_use]
    pub fn to_decklist(&self) -> DeckList {
        let mut deck = DeckList::new();
        deck.name = Some(self.deck_name.clone());
        if let Some(cmd) = &self.commander {
            deck.commander.push(cmd.clone());
        }
        if let Some(partner) = &self.partner_commander {
            deck.commander.push(partner.clone());
        }
        deck.deck = self.mainboard.clone();
        deck.sideboard = self.sideboard.clone();
        deck
    }

    /// Exports the active deck as canonical MTGA/Commander plain text.
    #[must_use]
    pub fn export_mtga_text(&self) -> String {
        export_decklist(&self.to_decklist())
    }

    /// Auto-detects the internet decklist format of `text`.
    #[must_use]
    pub fn detect_import_format(text: &str) -> FormatDetection {
        detect_universal_format(text)
    }

    /// Projects the active deck into the canonical `ef-decklist-import` [`ImportedDecklist`] IR.
    #[must_use]
    pub fn to_imported_decklist(&self) -> ImportedDecklist {
        let mut imported = ImportedDecklist::new(self.export_format, 100);
        let trimmed_name = self.deck_name.trim();
        if !trimmed_name.is_empty() {
            imported.deck_name = Some(trimmed_name.to_owned());
        }
        let map_entry = |entry: &DeckEntry| {
            let mut out = ImportDeckEntry::new(entry.quantity, entry.name.clone());
            out.set_code.clone_from(&entry.set_code);
            out.collector_number.clone_from(&entry.collector_number);
            out
        };
        for cmd in self.commander.iter().chain(self.partner_commander.iter()) {
            imported.push_entry(ImportDeckSection::Commander, map_entry(cmd));
        }
        for entry in &self.mainboard {
            imported.push_entry(ImportDeckSection::Mainboard, map_entry(entry));
        }
        for entry in &self.sideboard {
            imported.push_entry(ImportDeckSection::Sideboard, map_entry(entry));
        }
        imported.recompute_digest();
        imported
    }

    /// Exports the active deck into any of the 13 supported internet decklist formats.
    #[must_use]
    pub fn export_decklist(&self, format: DecklistFormat) -> String {
        export_universal_decklist(&self.to_imported_decklist(), format)
    }

    /// Exports the active deck using [`Self::export_format`].
    #[must_use]
    pub fn export_current_format(&self) -> String {
        self.export_decklist(self.export_format)
    }

    /// Builds a read-only [`DeckbuilderView`] snapshot including import/export metadata.
    #[must_use]
    pub fn view(&self) -> DeckbuilderView {
        DeckbuilderView {
            active_deck: self.active_deck_view(),
            analytics: self.analytics.clone(),
            legality: self.legality.clone(),
            detected_import_format: self.detected_import_format,
            import_warnings: self.import_warnings.clone(),
            export_format: self.export_format,
        }
    }

    /// Returns the filtered and deterministically sorted collection browser rows.
    #[must_use]
    pub fn collection_rows(&self) -> Vec<CollectionRowView> {
        let copies_map = self.count_all_copies_in_deck();
        let search = self.filter.search_text.trim().to_ascii_lowercase();
        let type_needle = self
            .filter
            .type_filter
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();

        let mut matched: Vec<&CatalogCardEntry> = self
            .catalog
            .cards()
            .iter()
            .filter(|card| {
                if !search.is_empty() {
                    let in_name = card.name.to_ascii_lowercase().contains(&search);
                    let in_oracle = card.oracle_text.to_ascii_lowercase().contains(&search);
                    if !in_name && !in_oracle {
                        return false;
                    }
                }
                if !self.filter.color_pips.matches(card.color_identity) {
                    return false;
                }
                if let Some(min_mv) = self.filter.min_mv
                    && card.mana_value < min_mv
                {
                    return false;
                }
                if let Some(max_mv) = self.filter.max_mv
                    && card.mana_value > max_mv
                {
                    return false;
                }
                if !type_needle.is_empty()
                    && !card.type_line.to_ascii_lowercase().contains(&type_needle)
                {
                    return false;
                }
                let can_cmd = self.is_commander_eligible(card);
                if self.filter.commander_only && !can_cmd {
                    return false;
                }
                let badge = self.evaluate_collection_card_badge(card);
                match self.filter.legality {
                    LegalityFilter::All => true,
                    LegalityFilter::LegalOnly => {
                        matches!(
                            badge,
                            CardLegalityBadge::Legal | CardLegalityBadge::Rule0Allowed
                        )
                    }
                    LegalityFilter::BannedOrIllegal => {
                        badge.is_illegal() || badge == CardLegalityBadge::Restricted
                    }
                    LegalityFilter::Rule0Unbanned => badge == CardLegalityBadge::Rule0Allowed,
                }
            })
            .collect();

        matched.sort_by(|a, b| compare_cards(a, b, self.filter.sort_by));

        matched
            .into_iter()
            .map(|card| {
                let badge = self.evaluate_collection_card_badge(card);
                let copies_in_deck = copies_map
                    .get(&normalize_card_key(&card.name))
                    .copied()
                    .unwrap_or(0);
                CollectionRowView {
                    name: card.name.clone(),
                    set_code: card.set_code.clone(),
                    mana_value: card.mana_value,
                    color_identity: card.color_identity,
                    color_identity_label: card.color_identity.to_string(),
                    rarity: card.rarity,
                    type_line: card.type_line.clone(),
                    copies_in_deck,
                    can_be_commander: self.is_commander_eligible(card),
                    badge,
                    badge_tone: badge.tone(),
                }
            })
            .collect()
    }

    /// Projects the active deck pane with badges and the `current/target` count indicator.
    #[must_use]
    pub fn active_deck_view(&self) -> ActiveDeckView {
        let map_row = |entry: &DeckEntry| {
            let meta = self.catalog.find_by_name(&entry.name);
            let badge = self.legality.badge_for(&entry.name);
            DeckRowView {
                name: entry.name.clone(),
                quantity: entry.quantity,
                mana_value: meta.map_or(0, |c| c.mana_value),
                type_line: meta.map(|c| c.type_line.clone()).unwrap_or_default(),
                badge,
                badge_tone: badge.tone(),
            }
        };

        let mut mainboard: Vec<DeckRowView> = self.mainboard.iter().map(map_row).collect();
        mainboard.sort_by(|a, b| {
            a.mana_value
                .cmp(&b.mana_value)
                .then_with(|| a.name.cmp(&b.name))
        });

        let mut sideboard: Vec<DeckRowView> = self.sideboard.iter().map(map_row).collect();
        sideboard.sort_by(|a, b| {
            a.mana_value
                .cmp(&b.mana_value)
                .then_with(|| a.name.cmp(&b.name))
        });

        ActiveDeckView {
            deck_name: self.deck_name.clone(),
            commander: self.commander.as_ref().map(map_row),
            partner_commander: self.partner_commander.as_ref().map(map_row),
            mainboard,
            sideboard,
            count_indicator: self.count_indicator(),
        }
    }

    /// Computes the live `current/target` deck size indicator (e.g., `"100/100"`).
    #[must_use]
    pub fn count_indicator(&self) -> DeckCountIndicator {
        let commanders = u32::from(self.commander.is_some())
            .saturating_add(u32::from(self.partner_commander.is_some()));
        let mainboard: u32 = self
            .mainboard
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.quantity));
        let sideboard: u32 = self
            .sideboard
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.quantity));
        let current = if self.format.uses_commander_zone() {
            commanders.saturating_add(mainboard)
        } else {
            mainboard
        };
        let target_min = self.rule0_editor.overrides.min_deck_size;
        let target_max = self.rule0_editor.overrides.max_deck_size;
        let label = match target_max {
            Some(max) if max == target_min => format!("{current}/{max}"),
            Some(max) => format!("{current}/{target_min}-{max}"),
            None => format!("{current}/{target_min}+"),
        };
        DeckCountIndicator {
            current,
            target_min,
            target_max,
            commanders,
            mainboard,
            sideboard,
            label,
        }
    }

    /// Deterministic 64-bit FNV-1a digest of the entire deckbuilder state.
    #[must_use]
    pub fn digest(&self) -> u64 {
        json_digest(&(
            self.format,
            &self.deck_name,
            &self.commander,
            &self.partner_commander,
            &self.mainboard,
            &self.sideboard,
            &self.filter,
            &self.rule0_editor.overrides,
            &self.saved_decks,
            &self.analytics,
            &self.legality,
        ))
    }

    fn apply_rule0_mutation<F>(&mut self, action_label: &str, mutate: F) -> Vec<DeckbuilderAction>
    where
        F: FnOnce(&mut Rule0EditorState),
    {
        if !self.rule0_editor.is_lobby_admin() {
            return vec![reject_non_admin(action_label)];
        }
        mutate(&mut self.rule0_editor);
        self.recompute_derived();
        let override_digest = self.rule0_editor.overrides.digest();
        vec![
            DeckbuilderAction::Rule0DraftUpdated {
                override_digest,
                preset: self.rule0_editor.active_preset,
            },
            self.deck_updated_action(),
        ]
    }

    fn handle_diagnostic_click(&mut self, issue_id: usize) -> Vec<DeckbuilderAction> {
        let Some(issue) = self
            .legality
            .issues
            .iter()
            .find(|i| i.id == issue_id)
            .cloned()
        else {
            return vec![self.fail_op(format!("Diagnostic issue #{issue_id} not found."))];
        };

        match &issue.jump_target {
            DiagnosticJumpTarget::Card { card_name, section } => {
                self.filter.reset();
                self.filter.search_text = card_name.clone();
                self.focused_card = Some(card_name.clone());
                if let Some(sec) = section {
                    self.active_section = *sec;
                }
            }
            DiagnosticJumpTarget::FilterLegality { filter } => {
                self.filter.legality = *filter;
                self.filter.search_text.clear();
            }
            DiagnosticJumpTarget::CommanderSlot => {
                self.active_section = DeckPaneSection::Commander;
                self.filter.commander_only = true;
                self.filter.search_text.clear();
            }
            DiagnosticJumpTarget::DeckSize => {
                self.active_section = DeckPaneSection::Mainboard;
            }
        }

        vec![DeckbuilderAction::JumpedToDiagnostic {
            issue_id: issue.id,
            card_name: issue.card_name,
            target: issue.jump_target,
        }]
    }

    fn handle_mtga_import(&mut self, text: &str) -> Vec<DeckbuilderAction> {
        let parsed = match parse_decklist(text) {
            Ok(deck) => deck,
            Err(err) => {
                let line_number = match &err {
                    ef_mtg_deckbuilder::DeckParseError::InvalidLine { line_number, .. }
                    | ef_mtg_deckbuilder::DeckParseError::ZeroQuantity { line_number, .. } => {
                        Some(*line_number)
                    }
                };
                let message = sanitize_ascii_diag(
                    &format!("Could not import decklist: {err}"),
                    MAX_DECKBUILDER_DIAG_BYTES,
                );
                self.last_error = Some(message.clone());
                return vec![DeckbuilderAction::ImportFailed {
                    line_number,
                    message,
                }];
            }
        };

        let mut commanders = parsed.commander.into_iter();
        self.commander = commanders.next();
        self.partner_commander = commanders.next();
        self.mainboard = parsed.deck;
        self.sideboard = parsed.sideboard;
        if let Some(name) = parsed.name {
            self.deck_name = name;
        }
        self.detected_import_format = Some(DecklistFormat::MtgaText);
        self.import_warnings.clear();
        self.last_error = None;
        self.recompute_derived();

        let commander_count =
            usize::from(self.commander.is_some()) + usize::from(self.partner_commander.is_some());
        vec![
            DeckbuilderAction::DeckImported {
                name: self.deck_name.clone(),
                commander_count,
                mainboard_count: (self.analytics.total_cards as usize)
                    .saturating_sub(commander_count),
                sideboard_count: self.analytics.sideboard_cards as usize,
            },
            self.deck_updated_action(),
        ]
    }

    fn handle_universal_import(
        &mut self,
        text: &str,
        format_hint: Option<DecklistFormat>,
    ) -> Vec<DeckbuilderAction> {
        let imported = match import_universal_decklist(text, format_hint) {
            Ok(deck) => deck,
            Err(err) => {
                let message = sanitize_ascii_diag(
                    &format!("Could not import decklist: {err}"),
                    MAX_DECKBUILDER_DIAG_BYTES,
                );
                self.detected_import_format = None;
                self.import_warnings.clear();
                self.last_error = Some(message.clone());
                return vec![DeckbuilderAction::ImportFailed {
                    line_number: None,
                    message,
                }];
            }
        };

        let to_deck_entry = |entry: &ImportDeckEntry| {
            let name = if entry.normalized_name.trim().is_empty() {
                entry.raw_name.clone()
            } else {
                entry.normalized_name.clone()
            };
            DeckEntry::with_printing(
                entry.quantity,
                name,
                entry.set_code.clone(),
                entry.collector_number.clone(),
            )
        };

        let mut commanders = imported.commanders.iter().map(to_deck_entry);
        self.commander = commanders.next();
        self.partner_commander = commanders.next();

        let mut mainboard = Vec::new();
        for entry in &imported.mainboard {
            let mapped = to_deck_entry(entry);
            if let Some(existing) = mainboard
                .iter_mut()
                .find(|e: &&mut DeckEntry| e.name.eq_ignore_ascii_case(&mapped.name))
            {
                existing.quantity = existing.quantity.saturating_add(mapped.quantity);
            } else {
                mainboard.push(mapped);
            }
        }
        let mut sideboard = Vec::new();
        for entry in &imported.sideboard {
            let mapped = to_deck_entry(entry);
            if let Some(existing) = sideboard
                .iter_mut()
                .find(|e: &&mut DeckEntry| e.name.eq_ignore_ascii_case(&mapped.name))
            {
                existing.quantity = existing.quantity.saturating_add(mapped.quantity);
            } else {
                sideboard.push(mapped);
            }
        }

        self.mainboard = mainboard;
        self.sideboard = sideboard;
        if let Some(name) = imported
            .deck_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.deck_name = name.to_owned();
        }
        self.detected_import_format = Some(imported.source_format);
        self.import_warnings = imported
            .warnings
            .iter()
            .take(MAX_IMPORT_WARNINGS)
            .map(|w| {
                let raw = match w.line_number {
                    Some(line) => format!("Line {line}: {}", w.message),
                    None => w.message.clone(),
                };
                sanitize_ascii_diag(&raw, MAX_DECKBUILDER_DIAG_BYTES)
            })
            .collect();
        self.last_error = None;
        self.recompute_derived();

        let commander_count =
            usize::from(self.commander.is_some()) + usize::from(self.partner_commander.is_some());
        vec![
            DeckbuilderAction::DeckImported {
                name: self.deck_name.clone(),
                commander_count,
                mainboard_count: (self.analytics.total_cards as usize)
                    .saturating_sub(commander_count),
                sideboard_count: self.analytics.sideboard_cards as usize,
            },
            self.deck_updated_action(),
        ]
    }

    fn save_deck_inner(&mut self, existing_id: Option<&str>, name: &str) -> Vec<DeckbuilderAction> {
        let deck = self.to_decklist();
        let rule0_snapshot = Some(self.rule0_editor.overrides.clone());
        match self
            .saved_decks
            .upsert(existing_id, name, self.format, deck, rule0_snapshot)
        {
            Ok(record) => {
                self.active_saved_deck_id = Some(record.id.clone());
                self.deck_name = record.name.clone();
                self.last_error = None;
                vec![DeckbuilderAction::SavedDeckUpdated {
                    deck_id: record.id,
                    name: record.name,
                    digest: record.digest,
                }]
            }
            Err(err) => vec![self.fail_op(err.to_string())],
        }
    }

    fn load_saved_deck(&mut self, deck_id: &str) -> Vec<DeckbuilderAction> {
        let Some(record) = self.saved_decks.get(deck_id).cloned() else {
            return vec![self.fail_op(format!("Saved deck `{deck_id}` was not found."))];
        };
        self.format = record.format;
        self.annotations = FormatBanlistAnnotations::default_for(record.format);
        self.deck_name = record.name.clone();
        self.active_saved_deck_id = Some(record.id.clone());
        let mut commanders = record.deck.commander.into_iter();
        self.commander = commanders.next();
        self.partner_commander = commanders.next();
        self.mainboard = record.deck.deck;
        self.sideboard = record.deck.sideboard;
        self.rule0_editor.overrides = record
            .rule0_snapshot
            .unwrap_or_else(|| Rule0OverridePayload::from_format_defaults(record.format));
        self.rule0_editor.active_preset = None;
        self.rule0_editor.has_uncommitted_changes = false;
        self.detected_import_format = None;
        self.import_warnings.clear();
        self.last_error = None;
        self.recompute_derived();
        vec![
            DeckbuilderAction::SavedDeckLoaded {
                deck_id: record.id,
                name: record.name,
            },
            self.deck_updated_action(),
        ]
    }

    fn fail_op(&mut self, message: impl Into<String>) -> DeckbuilderAction {
        let msg = sanitize_ascii_diag(&message.into(), MAX_DECKBUILDER_DIAG_BYTES);
        self.last_error = Some(msg.clone());
        DeckbuilderAction::OperationFailed { message: msg }
    }

    fn deck_updated_action(&self) -> DeckbuilderAction {
        DeckbuilderAction::DeckUpdated {
            total_cards: self.count_indicator().current,
            is_legal: self.legality.is_legal,
        }
    }

    fn is_commander_eligible(&self, card: &CatalogCardEntry) -> bool {
        if card.can_be_commander() {
            return true;
        }
        let type_lower = card.type_line.to_ascii_lowercase();
        if self.rule0_editor.overrides.allow_planeswalker_commander()
            && type_lower.contains("planeswalker")
        {
            return true;
        }
        if self.rule0_editor.overrides.allow_any_creature_commander()
            && type_lower.contains("creature")
        {
            return true;
        }
        false
    }

    fn combined_commander_identity(&self) -> ColorIdentity {
        let mut identity = ColorIdentity::EMPTY;
        for entry in self.commander.iter().chain(self.partner_commander.iter()) {
            if let Some(card) = self.catalog.find_by_name(&entry.name) {
                identity = identity.union(card.color_identity);
            }
        }
        identity
    }

    fn evaluate_collection_card_badge(&self, card: &CatalogCardEntry) -> CardLegalityBadge {
        let ov = &self.rule0_editor.overrides;
        if ov.is_house_banned(&card.name) {
            return CardLegalityBadge::HouseBanned;
        }
        let mut badge = CardLegalityBadge::Legal;
        if self.annotations.is_banned(&card.name) {
            if ov.disable_banlist() || ov.is_unbanned(&card.name) {
                badge = CardLegalityBadge::Rule0Allowed;
            } else {
                return CardLegalityBadge::Banned;
            }
        }
        if ov.enforce_color_identity() && self.format.uses_commander_zone() {
            let has_commander = self.commander.is_some() || self.partner_commander.is_some();
            if has_commander {
                let cmd_id = self.combined_commander_identity();
                if !card.color_identity.is_subset_of(cmd_id) {
                    return CardLegalityBadge::ColorIdentityViolation;
                }
            }
        }
        if let Some(max_mv) = ov.max_mana_value
            && !card.is_land()
            && card.mana_value > max_mv
        {
            return CardLegalityBadge::Banned;
        }
        if ov.is_house_restricted(&card.name) || self.annotations.is_restricted(&card.name) {
            return CardLegalityBadge::Restricted;
        }
        if ov.is_unbanned(&card.name) {
            return CardLegalityBadge::Rule0Allowed;
        }
        badge
    }

    fn count_all_copies_in_deck(&self) -> BTreeMap<String, u32> {
        let mut counts = BTreeMap::new();
        for entry in self
            .commander
            .iter()
            .chain(self.partner_commander.iter())
            .chain(self.mainboard.iter())
            .chain(self.sideboard.iter())
        {
            let slot: &mut u32 = counts.entry(normalize_card_key(&entry.name)).or_insert(0);
            *slot = slot.saturating_add(entry.quantity);
        }
        counts
    }

    fn recompute_derived(&mut self) {
        self.analytics = self.compute_analytics_view();
        self.legality = self.compute_legality_view();
    }

    fn compute_analytics_view(&self) -> DeckAnalyticsView {
        let mut total_cards = 0u32;
        let mut nonland_cards = 0u32;
        let mut land_cards = 0u32;
        let mut mana_curve = [0u32; 8];
        let mut mv_sum = 0u64;
        let mut color_pips = ColorPipCounts::default();
        let mut type_counts = CardTypeCounts::default();

        for entry in self
            .commander
            .iter()
            .chain(self.partner_commander.iter())
            .chain(self.mainboard.iter())
        {
            let qty = entry.quantity;
            total_cards = total_cards.saturating_add(qty);

            let Some(card) = self.catalog.find_by_name(&entry.name) else {
                continue;
            };
            classify_card_type(&mut type_counts, &card.type_line, qty);

            if card.is_land() {
                land_cards = land_cards.saturating_add(qty);
            } else {
                nonland_cards = nonland_cards.saturating_add(qty);
                let bucket = (card.mana_value as usize).min(7);
                mana_curve[bucket] = mana_curve[bucket].saturating_add(qty);
                mv_sum = mv_sum.saturating_add(u64::from(card.mana_value) * u64::from(qty));
                for (&color, &pip_count) in &card.color_pips {
                    color_pips.add(color, pip_count.saturating_mul(qty));
                }
            }
        }

        let sideboard_cards = self
            .sideboard
            .iter()
            .fold(0u32, |acc, e| acc.saturating_add(e.quantity));

        // Pure integer rounded half-up fixed-point mean (scale 100) - zero floats.
        let avg_mv_x100 = if nonland_cards == 0 {
            0
        } else {
            let n = u64::from(nonland_cards);
            ((mv_sum.saturating_mul(100)).saturating_add(n / 2) / n) as u32
        };

        DeckAnalyticsView {
            total_cards,
            nonland_cards,
            land_cards,
            sideboard_cards,
            mana_curve,
            color_pips,
            type_counts,
            avg_mv_x100,
        }
    }

    fn compute_legality_view(&self) -> LegalitySummaryView {
        let ov = &self.rule0_editor.overrides;
        let cmd_id = if ov.enforce_color_identity() {
            self.combined_commander_identity()
        } else {
            ColorIdentity::EMPTY
        };

        let mut card_badges: BTreeMap<String, CardLegalityBadge> = BTreeMap::new();
        let mut issues: Vec<LegalityDiagnosticItem> = Vec::new();
        let mut next_id = 1usize;

        let mut push_issue = |severity: DiagnosticSeverity,
                              badge: CardLegalityBadge,
                              card_name: Option<String>,
                              section: Option<DeckPaneSection>,
                              message: String,
                              jump_target: DiagnosticJumpTarget| {
            issues.push(LegalityDiagnosticItem {
                id: next_id,
                severity,
                badge,
                card_name,
                section,
                message,
                jump_target,
            });
            next_id = next_id.saturating_add(1);
        };

        // 1. Commander requirement & eligibility.
        if self.format.uses_commander_zone() && self.format.default_rules().requires_commander {
            if self.commander.is_none() && self.partner_commander.is_none() {
                push_issue(
                    DiagnosticSeverity::Error,
                    CardLegalityBadge::MissingCommander,
                    None,
                    Some(DeckPaneSection::Commander),
                    format!(
                        "{} requires a designated commander.",
                        self.format.display_name()
                    ),
                    DiagnosticJumpTarget::CommanderSlot,
                );
            }
            for entry in self.commander.iter().chain(self.partner_commander.iter()) {
                if let Some(card) = self.catalog.find_by_name(&entry.name)
                    && !self.is_commander_eligible(card)
                {
                    push_issue(
                        DiagnosticSeverity::Error,
                        CardLegalityBadge::InvalidCommander,
                        Some(entry.name.clone()),
                        Some(DeckPaneSection::Commander),
                        format!("{} is not eligible to be a commander.", entry.name),
                        DiagnosticJumpTarget::Card {
                            card_name: entry.name.clone(),
                            section: Some(DeckPaneSection::Commander),
                        },
                    );
                }
            }
            if let (Some(first), Some(second)) = (&self.commander, &self.partner_commander)
                && let (Some(c1), Some(c2)) = (
                    self.catalog.find_by_name(&first.name),
                    self.catalog.find_by_name(&second.name),
                )
            {
                let both_partners = c1.commander_legality == CommanderLegality::Partner
                    && c2.commander_legality == CommanderLegality::Partner;
                if !both_partners && self.format.allows_partner() {
                    push_issue(
                        DiagnosticSeverity::Error,
                        CardLegalityBadge::InvalidCommander,
                        Some(second.name.clone()),
                        Some(DeckPaneSection::Commander),
                        format!(
                            "{} and {} cannot be paired as partner commanders.",
                            first.name, second.name
                        ),
                        DiagnosticJumpTarget::Card {
                            card_name: second.name.clone(),
                            section: Some(DeckPaneSection::Commander),
                        },
                    );
                }
            }
        }

        // 2. Deck size bounds.
        let count = self.count_indicator();
        if count.current < count.target_min {
            push_issue(
                DiagnosticSeverity::Error,
                CardLegalityBadge::DeckSizeViolation,
                None,
                Some(DeckPaneSection::Mainboard),
                format!(
                    "Deck has {} cards; {} requires at least {}.",
                    count.current,
                    self.format.display_name(),
                    count.target_min
                ),
                DiagnosticJumpTarget::DeckSize,
            );
        }
        if let Some(max) = count.target_max
            && count.current > max
        {
            push_issue(
                DiagnosticSeverity::Error,
                CardLegalityBadge::DeckSizeViolation,
                None,
                Some(DeckPaneSection::Mainboard),
                format!(
                    "Deck has {} cards; {} allows at most {}.",
                    count.current,
                    self.format.display_name(),
                    max
                ),
                DiagnosticJumpTarget::DeckSize,
            );
        }

        // 3. Per-card checks (banlist, house-ban, Rule-0 rescue, color identity, MV cap, restricted, copy limit).
        let mut combined_copies: BTreeMap<String, (String, DeckPaneSection, u32)> = BTreeMap::new();
        let sectioned = self
            .commander
            .iter()
            .map(|e| (DeckPaneSection::Commander, e))
            .chain(
                self.partner_commander
                    .iter()
                    .map(|e| (DeckPaneSection::Commander, e)),
            )
            .chain(
                self.mainboard
                    .iter()
                    .map(|e| (DeckPaneSection::Mainboard, e)),
            )
            .chain(
                self.sideboard
                    .iter()
                    .map(|e| (DeckPaneSection::Sideboard, e)),
            );

        for (section, entry) in sectioned {
            let key = normalize_card_key(&entry.name);
            let slot = combined_copies
                .entry(key)
                .or_insert_with(|| (entry.name.clone(), section, 0));
            slot.2 = slot.2.saturating_add(entry.quantity);
        }

        for (key, (display_name, section, total_qty)) in combined_copies {
            let meta = self.catalog.find_by_name(&display_name);
            let mut badge = CardLegalityBadge::Legal;

            if ov.is_house_banned(&display_name) {
                badge = CardLegalityBadge::HouseBanned;
                push_issue(
                    DiagnosticSeverity::Error,
                    badge,
                    Some(display_name.clone()),
                    Some(section),
                    format!("{display_name} is house-banned by the lobby admin."),
                    DiagnosticJumpTarget::Card {
                        card_name: display_name.clone(),
                        section: Some(section),
                    },
                );
            } else if self.annotations.is_banned(&display_name) {
                if ov.disable_banlist() || ov.is_unbanned(&display_name) {
                    badge = CardLegalityBadge::Rule0Allowed;
                    push_issue(
                        DiagnosticSeverity::Notice,
                        badge,
                        Some(display_name.clone()),
                        Some(section),
                        format!("{display_name} is allowed via Rule-0 override."),
                        DiagnosticJumpTarget::FilterLegality {
                            filter: LegalityFilter::Rule0Unbanned,
                        },
                    );
                } else {
                    badge = CardLegalityBadge::Banned;
                    push_issue(
                        DiagnosticSeverity::Error,
                        badge,
                        Some(display_name.clone()),
                        Some(section),
                        format!(
                            "{display_name} is banned in {}.",
                            self.format.display_name()
                        ),
                        DiagnosticJumpTarget::Card {
                            card_name: display_name.clone(),
                            section: Some(section),
                        },
                    );
                }
            }

            if let Some(card) = meta {
                let has_commander = self.commander.is_some() || self.partner_commander.is_some();
                if ov.enforce_color_identity()
                    && self.format.uses_commander_zone()
                    && has_commander
                    && !card.color_identity.is_subset_of(cmd_id)
                {
                    badge = CardLegalityBadge::ColorIdentityViolation;
                    push_issue(
                        DiagnosticSeverity::Error,
                        CardLegalityBadge::ColorIdentityViolation,
                        Some(display_name.clone()),
                        Some(section),
                        format!(
                            "{display_name} ({}) is outside commander color identity ({}).",
                            card.color_identity, cmd_id
                        ),
                        DiagnosticJumpTarget::Card {
                            card_name: display_name.clone(),
                            section: Some(section),
                        },
                    );
                }

                if let Some(max_mv) = ov.max_mana_value
                    && !card.is_land()
                    && card.mana_value > max_mv
                {
                    if badge == CardLegalityBadge::Legal {
                        badge = CardLegalityBadge::Banned;
                    }
                    push_issue(
                        DiagnosticSeverity::Error,
                        CardLegalityBadge::Banned,
                        Some(display_name.clone()),
                        Some(section),
                        format!(
                            "{display_name} has mana value {} (max allowed is {}).",
                            card.mana_value, max_mv
                        ),
                        DiagnosticJumpTarget::Card {
                            card_name: display_name.clone(),
                            section: Some(section),
                        },
                    );
                }
            }

            let is_basic = meta.is_some_and(CatalogCardEntry::is_basic_land)
                || is_basic_land_name(&display_name);
            let is_restricted = ov.is_house_restricted(&display_name)
                || self.annotations.is_restricted(&display_name);
            if !is_basic && is_restricted {
                if total_qty > 1 {
                    if !badge.is_illegal() {
                        badge = CardLegalityBadge::Restricted;
                    }
                    push_issue(
                        DiagnosticSeverity::Error,
                        CardLegalityBadge::Restricted,
                        Some(display_name.clone()),
                        Some(section),
                        format!("{display_name} is restricted to 1 copy (found {total_qty})."),
                        DiagnosticJumpTarget::Card {
                            card_name: display_name.clone(),
                            section: Some(section),
                        },
                    );
                } else if badge == CardLegalityBadge::Legal {
                    badge = CardLegalityBadge::Restricted;
                }
            } else if !is_basic
                && let Some(limit) = ov.copy_limit
                && total_qty > limit
            {
                if !badge.is_illegal() {
                    badge = CardLegalityBadge::Restricted;
                }
                push_issue(
                    DiagnosticSeverity::Error,
                    CardLegalityBadge::Restricted,
                    Some(display_name.clone()),
                    Some(section),
                    format!("{display_name} exceeds copy limit {limit} (found {total_qty})."),
                    DiagnosticJumpTarget::Card {
                        card_name: display_name.clone(),
                        section: Some(section),
                    },
                );
            }

            card_badges.insert(key, badge);
        }

        let error_count = issues
            .iter()
            .filter(|i| i.severity == DiagnosticSeverity::Error)
            .count();
        let notice_count = issues.len().saturating_sub(error_count);

        LegalitySummaryView {
            is_legal: error_count == 0,
            error_count,
            notice_count,
            commander_identity: cmd_id,
            card_badges,
            issues,
        }
    }
}

fn add_entry(entries: &mut Vec<DeckEntry>, card_name: &str, quantity: u32) {
    if let Some(existing) = entries
        .iter_mut()
        .find(|e| e.name.eq_ignore_ascii_case(card_name))
    {
        existing.quantity = existing.quantity.saturating_add(quantity);
    } else {
        entries.push(DeckEntry::new(quantity, card_name));
    }
}

fn decrement_entry(entries: &mut Vec<DeckEntry>, card_name: &str, quantity: u32) -> Option<String> {
    let idx = entries
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(card_name.trim()))?;
    let name = entries[idx].name.clone();
    if entries[idx].quantity <= quantity {
        entries.remove(idx);
    } else {
        entries[idx].quantity -= quantity;
    }
    Some(name)
}

fn remove_entry(entries: &mut Vec<DeckEntry>, card_name: &str) {
    entries.retain(|e| !e.name.eq_ignore_ascii_case(card_name.trim()));
}

fn reject_non_admin(attempted_action: &str) -> DeckbuilderAction {
    DeckbuilderAction::RejectedNonAdmin {
        attempted_action: attempted_action.to_owned(),
        message: format!(
            "Only the lobby admin may modify Rule-0 settings (denied `{attempted_action}`)."
        ),
    }
}

fn compare_cards(
    a: &CatalogCardEntry,
    b: &CatalogCardEntry,
    primary: CollectionSort,
) -> std::cmp::Ordering {
    match primary {
        CollectionSort::ManaValue => a
            .mana_value
            .cmp(&b.mana_value)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| rarity_rank(a.rarity).cmp(&rarity_rank(b.rarity)))
            .then_with(|| a.color_identity.bits().cmp(&b.color_identity.bits())),
        CollectionSort::Name => a
            .name
            .cmp(&b.name)
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| rarity_rank(a.rarity).cmp(&rarity_rank(b.rarity)))
            .then_with(|| a.color_identity.bits().cmp(&b.color_identity.bits())),
        CollectionSort::Rarity => rarity_rank(a.rarity)
            .cmp(&rarity_rank(b.rarity))
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.color_identity.bits().cmp(&b.color_identity.bits())),
        CollectionSort::Color => a
            .color_identity
            .bits()
            .cmp(&b.color_identity.bits())
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| rarity_rank(a.rarity).cmp(&rarity_rank(b.rarity))),
    }
}

const fn rarity_rank(rarity: Rarity) -> u8 {
    match rarity {
        Rarity::Common => 0,
        Rarity::Uncommon => 1,
        Rarity::Rare => 2,
        Rarity::Mythic => 3,
    }
}

fn classify_card_type(counts: &mut CardTypeCounts, type_line: &str, qty: u32) {
    let left = type_line
        .split(['\u{2014}', '\u{2013}', '-'])
        .next()
        .unwrap_or(type_line);
    let has = |word: &str| {
        left.split_whitespace()
            .any(|tok| tok.eq_ignore_ascii_case(word))
    };
    if has("Land") {
        counts.land = counts.land.saturating_add(qty);
    } else if has("Creature") {
        counts.creature = counts.creature.saturating_add(qty);
    } else if has("Planeswalker") {
        counts.planeswalker = counts.planeswalker.saturating_add(qty);
    } else if has("Instant") {
        counts.instant = counts.instant.saturating_add(qty);
    } else if has("Sorcery") {
        counts.sorcery = counts.sorcery.saturating_add(qty);
    } else if has("Artifact") {
        counts.artifact = counts.artifact.saturating_add(qty);
    } else if has("Enchantment") {
        counts.enchantment = counts.enchantment.saturating_add(qty);
    } else {
        counts.other = counts.other.saturating_add(qty);
    }
}
