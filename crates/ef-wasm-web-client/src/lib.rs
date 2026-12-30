//! Browser WASM controller and self-contained web frontend backend for Elysian Fields.
//!
//! All core controller, deckbuilder, ruleset, and Commander session logic lives in
//! `#![forbid(unsafe_code)]` Rust modules (`controller`, `deck_ops`, `game_ops`, `protocol`).
//! When compiling for `wasm32-unknown-unknown`, [`wasm_ffi`] exposes a minimal,
//! bundler-free linear-memory JSON ABI consumable directly via
//! `WebAssembly.instantiateStreaming()`.

pub mod arena_features;
pub mod browser_live_hud_adapters;
pub mod card_ui;
pub mod controller;
pub mod deck_ops;
pub mod game_ops;
pub mod protocol;
pub mod tabletop_status_badges;
pub mod tactical_ante_hud;
pub mod ux_cinema;
pub mod web_runtime_polish;

#[cfg(target_arch = "wasm32")]
pub mod wasm_ffi;

pub use arena_features::{
    AutoTapperPreviewView, CardSearchHitView, CardSearchView, ChatEntryView, CosmeticsView,
    DeckVaultView, FacetPillView, GoldfishHandView, GoldfishStatsView, MAX_SMART_AUTO_PASSES,
    MulliganCoachBottomChoiceView, MulliganCoachView, OnboardingChallengeView, OnboardingView,
    PlaymatOptionView, PriorityControlsView, ProfilePanelView, ShareDiffPanelView,
    ShortcutsA11yPanelView, SleeveOptionView, StackTowerItemView, StackTowerView,
    StemChannelRowView, StemMixerPanelView, SynergyPanelView, TableChatPanelView,
    TargetingArrowBadgeView, TargetingOverlayView, VaultDeckOptionView, ZoneBrowserCardView,
    ZoneBrowserModalView, ZoneCountsView,
};
pub use browser_live_hud_adapters::{
    BrowserAutoPassChip, BrowserAutoPassState, BrowserCardArtResolution, BrowserCardArtStyle,
    BrowserListeningMode, BrowserLiveHudSnapshot, BrowserLiveSettingsAdapter,
    BrowserLiveSettingsUpdate, BrowserPrivacyLockIndicator, BrowserVramTier, DEFAULT_TRANSITION_MS,
    OpponentViewScope, VRAM_AMBER_CEILING_BPS, VRAM_SAFE_CEILING_BPS, apply_live_settings_pure,
    classify_browser_vram_tier,
};

pub use card_ui::{
    BrowserCoreKeywordId, BrowserKeywordEntry, BrowserKeywordInspectorView, CORE_KEYWORD_COUNT,
    ExplainCardResult, HandHoverPreview, InspectedCardView, RenderedCardView,
    classify_rejection_from_error, explain_error_message, extract_browser_core_keywords,
    format_mana_cost,
};
pub use controller::WasmArenaController;
pub use deck_ops::{
    all_deck_format_options, all_format_rule_options, parse_decklist_format, parse_format_id,
    sample_decklist_for,
};
pub use game_ops::{all_starter_deck_options, parse_deck_id};
pub use protocol::{
    DeckExportResult, DeckFormatOption, DeckbuilderSnapshot, FormatRuleOption,
    MultiplayerHookState, MultiplayerStatus, Rule0Summary, StarterDeckOption, TabletopView,
    ToastLevel, ToastMessage, WasmCommand, WasmError, WasmGameAction, WasmScreen, WasmSnapshot,
};
pub use tabletop_status_badges::{
    BattleCounterBadgeView, CrownIndicatorView, ExiledCounterBadgeView, ModalBadgeKind,
    ModalModeBadgeView, build_battle_badge, build_exiled_counter_badge, build_modal_mode_badge,
    build_seat_crown_indicator,
};
pub use tactical_ante_hud::{
    AnteGemCadSummaryView, HUD_BPS_SCALE, HUD_COMMANDER_LETHAL, HUD_LUCKY_TOPDECK_BPS,
    TacticalOddsHudInput, TacticalOddsHudView, TacticalStackBadge, build_ante_gemcad_summary,
    build_tactical_odds_hud, compute_hud_draw_out_bps,
};
pub use ux_cinema::{
    ActiveEmoteBubble, CombatBadgeView, CombatPreviewView, EmoteOptionView, EmoteWheelView,
    PhaseRailSlotSnapshot, PhaseRailView,
};
pub use web_runtime_polish::{
    DEFAULT_DEVICE_PIXEL_RATIO, GraphicsBackendChoice, MAX_DESKTOP_DEVICE_PIXEL_RATIO,
    MAX_MOBILE_DEVICE_PIXEL_RATIO, WebIsolationStatus, clamp_device_pixel_ratio,
    evaluate_isolation_status, normalize_subpath_base, normalize_ws_gateway_url,
    select_graphics_backend,
};
