//! Pure-Rust MTG Arena–style decklist builder ViewModel, analytics, legality diagnostics,
//! MTGA import/export, saved deck JSON store, and Lobby Admin Rule-0 editor panel.

#![forbid(unsafe_code)]

pub mod digest;
pub mod error;
pub mod format;
pub mod rule0;
pub mod showcase;
pub mod state;
pub mod view;

pub use digest::{fnv1a_64, json_digest};
pub use error::DeckbuilderUiError;
pub use format::{
    FormatBanlistAnnotations, FormatDefaults, FormatId, FormatStructure, normalize_card_key,
};
pub use rule0::{
    BanlistPolicy, ColorIdentityPolicy, CommanderTaxPolicy, CreatureCommanderPolicy,
    HybridManaPolicy, LobbyAdminCommand, LobbyRole, PlaneswalkerCommanderPolicy, Rule0EditorState,
    Rule0OverridePayload, Rule0Preset, Rule0Toggle,
};
pub use showcase::{
    DeckbuilderShowcaseReport, ShowcaseCheckStatus, run_arena_deckbuilder_ui_showcase,
    run_arena_deckbuilder_ui_showcase_json, sample_deckbuilder_catalog,
};
pub use state::{DeckbuilderAction, DeckbuilderInput, DeckbuilderState};
pub use view::{
    ActiveDeckView, BadgeTone, CardLegalityBadge, CardTypeCounts, CollectionFilter,
    CollectionRowView, CollectionSort, ColorPipCounts, ColorPipFilter, DeckAnalyticsView,
    DeckCountIndicator, DeckPaneSection, DeckRowView, DiagnosticJumpTarget, DiagnosticSeverity,
    LegalityDiagnosticItem, LegalityFilter, LegalitySummaryView, SavedDeckRecord, SavedDeckStore,
    rebuild_color_identity,
};
