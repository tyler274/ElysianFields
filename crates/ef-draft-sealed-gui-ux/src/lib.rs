//! Desktop and WASM Arena-style **8-Player Booster Draft Pod & 6-Pack Sealed Pool Builder**
//! UI controller (`LimitedArenaController`).
//!
//! Features:
//! - 3-round x 15-card Booster Draft passing Left-Right-Left (`P1L`, `P2R`, `P3L`)
//! - 1 human seat + 7 tactical color-reading bots
//! - Pick timer countdown with auto-pick highest-rated card on timeout
//! - Pod seating ring visualizer with queued pack counts and pass neighbor wiring
//! - Pack-pick color-signal hints (`"Open colors: Blue/White"`)
//! - Card hover and reserve soft-selection before locking pick
//! - Strict seat redaction (`view_for_seat(seat)`) hiding other seats' packs and pools until complete
//! - 6-pack 90-card Sealed Pool builder with multi-criteria filtering, click-to-move,
//!   proportional W/U/B/R/G basic-land auto-suggester (`suggest_basic_lands(40)`),
//!   live 40-card Limited legality status, mana curve histogram, and `DeckList` export.
//!
//! Pure, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

#![forbid(unsafe_code)]

pub mod controller;
pub mod deckbuilder_ui;
pub mod digest;
pub mod draft_pick_timer_and_pack_bounds;
pub mod draft_ui;
pub mod error;
pub mod showcase;

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    DraftSealedBevyPlugin, DraftSealedSystemSet, LimitedArenaCommandEvent, LimitedArenaResource,
    LimitedDeckbuilderPanel, LimitedHeaderText, LimitedLegalityBadge, LimitedPodRingPanel,
    LimitedScreenState, LimitedSignalHintBanner, LimitedUiRoot,
};

pub use controller::{LimitedArenaController, LimitedArenaSnapshot, standard_pod_seat_count};
pub use deckbuilder_ui::{
    CardZone, ColorFilterMode, LimitedCardFilter, LimitedDeckbuilderState, LimitedLegalityStatus,
    LimitedMode, ManaCurveBucket, standard_sealed_pack_count,
};
pub use digest::{fnv1a_64, json_digest};
pub use draft_pick_timer_and_pack_bounds::{
    DEFAULT_PICK_WINDOW_MS, DRAFT_PICK_BOUNDS_KANI_HARNESS_COUNT, DraftBoundsError,
    DraftPackBalance, MAX_DRAFT_PACK_SIZE, MAX_PICK_WINDOW_MS, MIN_PICK_WINDOW_MS,
    STANDARD_DRAFT_PACK_SIZE, clamp_pack_size_pure, clamp_pick_window_ms_pure,
    clamp_remaining_ms_pure, new_pack_balance_pure, next_pass_seat_bounded_pure, record_pick_pure,
    resolve_autopick_index_pure, tick_pick_countdown_pure,
};
pub use draft_ui::{
    BoosterDraftUiState, CardDraftPreview, ColorSignalHint, PodSeatNode, PodSeatingRingView,
    SeatRole, color_display_name, format_pass_code, pass_target_seat, passing_from_seat,
};
pub use ef_draft_sealed_engine::{
    BasicLandSuggestion, BotStrategy, CardPool, ColorMask, DraftCardInstance, DraftCardTemplate,
    DraftColor, DraftConfig, DraftPhase, DraftSummary, PackSlot, PassDirection, PickRecord,
    SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT, SEALED_POOL_SIZE, SealedDeckBuild, SealedPool,
};
pub use error::LimitedUiError;
pub use showcase::{
    LimitedGuiShowcaseReport, SHOWCASE_GUI_SEED, canonical_pass_directions,
    showcase_draft_sealed_gui_ux, showcase_draft_sealed_gui_ux_json,
    try_showcase_draft_sealed_gui_ux,
};
