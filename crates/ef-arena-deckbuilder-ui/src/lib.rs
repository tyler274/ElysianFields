//! Pure-Rust MTG Arena-style decklist builder ViewModel, analytics, legality diagnostics,
//! universal 13-format decklist import/export, saved deck JSON store, and Lobby Admin Rule-0 editor panel.

#![forbid(unsafe_code)]

pub mod digest;
pub mod error;
pub mod format;
pub mod format_legality_explainer;
pub mod lapidary_upgrade;
pub mod rule0;
pub mod rule0_privacy_and_protection_badges;
pub mod showcase;
pub mod state;
pub mod view;

pub use digest::{fnv1a_64, json_digest};
pub use ef_decklist_import::{DecklistFormat, FormatDetection, ImportWarning, ImportedDecklist};
pub use error::DeckbuilderUiError;
pub use format::{
    FormatBanlistAnnotations, FormatDefaults, FormatId, FormatStructure, normalize_card_key,
};
pub use format_legality_explainer::{
    BanlistResolutionBadge, BanlistResolutionKind, CURVE_BUCKET_COUNT, ColorIdentityViolationCard,
    DEFAULT_OPENING_HAND_SIZE, LEGALITY_EXPLAINER_BPS_FULL, LEGALITY_EXPLAINER_KANI_HARNESS_COUNT,
    MAX_EXACT_DECK_SIZE, ManaCurveSummary, OpeningHandOddsSummary, WUBRG_ALL_MASK,
    build_mana_curve_and_odds, curve_bucket_index_pure, explain_wubrg_violation,
    hypergeometric_exact_bps, offending_wubrg_mask_pure, resolve_banlist_badge,
    resolve_banlist_kind_pure, wubrg_pips_from_mask,
};
pub use lapidary_upgrade::{
    BPS_DENOMINATOR, BanlistBadgeSummary, CardProvenance, DeckCardUpgradeSlot, DeckLapidarySummary,
    DestructiveCardAction, ESSEX_MAX_WINDOWING_PENALTY_BPS, ESSEX_MIN_COS_BPS, ESSEX_MIN_FIRE_BPS,
    ESSEX_MIN_ISO_BPS, FormatLegalityMode, GemCutQuality, IntaglioTier, LapidaryPickerView,
    LapidaryUpgradeError, LearnedDesignEntry, MAX_ROGUELIKE_BONUS_BPS, MaterialStorageZone,
    OpticalMetricsBps, RawMaterialLot, StarterDeckLockBadge, UpgradeSlotRequest,
    build_deck_lapidary_summary, check_destructive_action_allowed, compute_card_variant_bonus_bps,
    resolve_intaglio_tier, summarize_banlist_badges,
};
pub use rule0::{
    BanlistPolicy, ColorIdentityPolicy, CommanderTaxPolicy, CreatureCommanderPolicy,
    HybridManaPolicy, LobbyAdminCommand, LobbyRole, PlaneswalkerCommanderPolicy, Rule0EditorState,
    Rule0OverridePayload, Rule0Preset, Rule0Toggle,
};
pub use rule0_privacy_and_protection_badges::{
    CiFilterChip, ColorIdentityConflict, CustomBanlistBadgeKind, CustomBanlistOverrideBadge,
    DeckbuilderBadgesSnapshot, DesignRetentionBadge, MaterialRiskBadge, Rule0PrivacyBadge,
    StarterProtectionUxBadge, analyze_color_identity_conflicts, build_deckbuilder_badges_snapshot,
    build_design_and_material_badges, build_rule0_privacy_and_override_badges,
    evaluate_starter_deck_protection_badge, is_starter_protected_at_risk,
};
pub use showcase::{
    DeckbuilderShowcaseReport, ShowcaseCheckStatus, run_arena_deckbuilder_ui_showcase,
    run_arena_deckbuilder_ui_showcase_json, sample_deckbuilder_catalog,
};
pub use state::{DeckbuilderAction, DeckbuilderInput, DeckbuilderState};
pub use view::{
    ActiveDeckView, BadgeTone, CardLegalityBadge, CardTypeCounts, CollectionFilter,
    CollectionRowView, CollectionSort, ColorPipCounts, ColorPipFilter, DeckAnalyticsView,
    DeckCountIndicator, DeckPaneSection, DeckRowView, DeckbuilderView, DiagnosticJumpTarget,
    DiagnosticSeverity, LegalityDiagnosticItem, LegalityFilter, LegalitySummaryView,
    SavedDeckRecord, SavedDeckStore, rebuild_color_identity,
};
