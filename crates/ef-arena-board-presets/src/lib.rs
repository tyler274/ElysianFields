//! Deterministic Arena camera and zone layout presets, seat-redacted
//! graveyard/exile/command-zone browser, token-stack grouping, and
//! multi-counter badge formatting.

#![forbid(unsafe_code)]

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod commander_weather_and_escrow;
pub mod digest;
pub mod engine;
pub mod error;
pub mod layout;
pub mod preset_budget_and_theme_bounds;
pub mod showcase;
pub mod tokens;
pub mod zones;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    ArenaBoardCameraRig, ArenaTokenStackNode, ArenaZoneAnchor, BoardPresetMaterialPalette,
    BoardPresetsBevyPlugin, BoardPresetsState, BoardPresetsSystemSet, RotateBoardViewerEvent,
    SetBoardPresetEvent, camera_rig_to_transform, rect_to_world_pos,
};

pub use commander_weather_and_escrow::{
    COMMANDER_SEAT_COUNT, CommanderEscrowRects, CommanderWeatherEscrowBundle,
    DEFAULT_MAX_INSTANCES_PER_BATCH, DEFAULT_MAX_TOKEN_DRAW_CALLS, EscrowTrayStatus,
    HARD_MAX_INSTANCES_PER_BATCH, HARD_MAX_TOKEN_DRAW_CALLS, MAX_BPS, MIN_TOKEN_DRAW_CALLS,
    RaidSatchelStatus, RgbTint8, SeatEscrowRects, SeatEscrowStatus, TokenBatchConfig,
    TokenBatchPlan, TokenSwarmBatch, WeatherPresetKind, WeatherTabletopPreset,
    build_commander_weather_escrow_bundle, build_four_seat_escrow_rects, clamp_bps, clamp_u16,
    clamp_u32, model_capped_draw_calls, solve_token_swarm_batches, verify_escrow_rects,
};
pub use digest::{fnv1a_64, json_digest};
pub use engine::BoardPresetsEngine;
pub use error::BoardPresetsError;
pub use layout::{
    BoardLayoutPlan, CameraPreset, CameraRigBps, GlobalRegionKind, GlobalRegionRect,
    NormalizedRect, SeatLayout, SeatZoneRect, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, ZoneSlotKind,
    compute_layout_plan,
};
pub use preset_budget_and_theme_bounds::{
    BoardPresetBudgetSpec, DEFAULT_SLASH_WIPE_MS, KineticThemePaletteId, MotionAccessibilityPolicy,
    PRESET_BUDGET_THEME_KANI_HARNESS_COUNT, PresetBudgetError, RuntimeVramTier,
    apply_reduced_motion_pure, clamp_motion_bps, is_tier_compatible_pure, parse_palette_id_strict,
};
pub use showcase::{
    BoardPresetsShowcase, showcase_arena_board_presets, showcase_arena_board_presets_json,
};
pub use tokens::{
    BadgeTone, CounterBadge, CounterEntry, CounterKind, GroupedTokenStack, SummoningState,
    TapState, TokenCard, TokenGroupKey, TokenRenderEntry, format_counter_badges, group_tokens,
    render_token_entries,
};
pub use zones::{
    BrowsableZone, CardColor, ExileSubFilter, RedactedZoneCardView, SeatZoneSummary,
    VisibilityState, ZoneBrowserState, ZoneBrowserView, ZoneCardEntry, ZoneFilter, ZoneSortOrder,
};
