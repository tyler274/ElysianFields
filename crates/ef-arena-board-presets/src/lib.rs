//! Deterministic Arena camera and zone layout presets, seat-redacted
//! graveyard/exile/command-zone browser, token-stack grouping, and
//! multi-counter badge formatting.

#![forbid(unsafe_code)]

pub mod digest;
pub mod engine;
pub mod error;
pub mod layout;
pub mod showcase;
pub mod tokens;
pub mod zones;

pub use digest::{fnv1a_64, json_digest};
pub use engine::BoardPresetsEngine;
pub use error::BoardPresetsError;
pub use layout::{
    BoardLayoutPlan, CameraPreset, CameraRigBps, GlobalRegionKind, GlobalRegionRect,
    NormalizedRect, SeatLayout, SeatZoneRect, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, ZoneSlotKind,
    compute_layout_plan,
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
