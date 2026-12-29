//! Arena-grade tabletop board-clarity HUD, stack/priority visualizer, 1,000+ token
//! grouping badges, deterministic auto-tapper preview, and contextual beginner hints.

#![forbid(unsafe_code)]

pub mod autotapper;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod error;
pub mod grouping;
pub mod hud_layout_and_containment_bounds;
pub mod odds_overlay;
pub mod report;
pub mod stack_hints;

pub use autotapper::{
    AutoTapPlanner, AutoTapPreview, ManaSourceKind, ManaSourceState, TapAssignment,
    format_mana_cost,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    AutoTapPreviewBadge, ContextualHintBanner, GroupedStackBadge, HudActionErrorEvent,
    HudPreviewAutoTapEvent, HudSetGuidanceModeEvent, HudSyncPriorityEvent, HudUpdateGroupingEvent,
    PriorityMarkerBadge, TabletopHudHeaderText, TabletopHudRoot, TabletopHudUxBevyPlugin,
    TabletopHudUxState,
};
pub use error::TabletopHudError;
pub use grouping::{
    BoardGroupingResult, BoardSubBucket, CounterBucketSummary, GroupedPermanentStack,
    SubBucketState, group_board_permanents,
};
pub use hud_layout_and_containment_bounds::{
    BPS_SCALE, DEFAULT_HUD_SCALE_BPS, HUD_LAYOUT_BOUNDS_KANI_HARNESS_COUNT, HudLayoutBoundsError,
    MAX_HUD_SCALE_BPS, MAX_HUD_VIEWPORT_DIM, MIN_HUD_SCALE_BPS, MIN_HUD_VIEWPORT_DIM,
    SafeAreaInsets, clamp_hud_scale_bps_pure, clamp_hud_viewport_pure,
    clamp_panel_in_viewport_pure, compute_safe_area_rect_pure, scale_dimension_bps_pure,
    validate_hud_scale_bps_pure, validate_panel_in_viewport_pure,
};
pub use odds_overlay::{
    CategoryOddsBar, CollapsedPillView, DEFAULT_ASCII_BAR_WIDTH, FloodScrewRisk,
    FloodScrewRiskBadge, HudDockSide, MyDeckOddsView, OVERLAID_CATEGORIES, OddsOverlayLayout,
    OddsOverlayPanelRects, OddsOverlayRequest, OddsOverlayViewModel, OpponentPublicSeatState,
    OpponentSeatOddsView, OpponentSeenCardRow, OpponentSeenView, OverlayCardInput,
    OverlayDeckCardRow, OverlayMode, PixelRect, ReservedBoardRegions, VIEWPORT_1280X720,
    VIEWPORT_1318X768, VIEWPORT_1440X900, ViewportSize, build_collapsed_pill,
    build_my_deck_odds_view, build_opponent_seen_view, classify_flood_screw_risk,
    compute_odds_overlay_layout,
};
pub use report::{
    SHOWCASE_TOKEN_COUNT, TabletopHudUxReport, run_tabletop_hud_ux_showcase,
    run_tabletop_hud_ux_showcase_json,
};
pub use stack_hints::{
    ContextualHint, HintGuidanceMode, PriorityHudRequest, PriorityMarker, StackAndPriorityHud,
    StackVisualizerEntry, build_hud_from_interactive_session, build_stack_and_priority_hud,
};

/// Deterministic FNV-1a 64-bit hash over ordered string segments.
pub(crate) fn hash_digest(parts: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        // Segment delimiter prevents boundary collisions.
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
