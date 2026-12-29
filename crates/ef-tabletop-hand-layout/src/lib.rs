//! MTG Arena-grade arc hand-fan layout, hover lift with neighbor separation,
//! drag-to-cast trajectory, targeting arrow aiming, and pre-cast auto-tap mana
//! preview engine using pure deterministic integer basis-point math (`0..=10000`).

#![forbid(unsafe_code)]

pub mod arena_fan_polish;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod controller;
pub mod digest;
pub mod drag;
pub mod error;
pub mod hand_fan_overlap_and_hit_bounds;
pub mod layout;
pub mod mana;
pub mod showcase;

pub use arena_fan_polish::{
    AUTOPASS_DIM_BPS, ArenaFanCardInput, ArenaFanCardSlot, ArenaFanLayout, AutoPassDimmingMode,
    FanArcConfig, FanViewportPreset, INTERRUPT_UNPLAYABLE_DIM_BPS, MAX_POLISH_FAN_CARDS,
    PlayableHaloKind, REST_SCALE_BPS, compute_arena_fan_layout, compute_clamped_spacing_bps,
    eval_quad_bezier_clamped, resolve_card_dim_bps, resolve_dimming_mode,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    CARD_SLAB_HEIGHT, CARD_SLAB_THICKNESS, CARD_SLAB_WIDTH, HandCardEntity, HandCardSpringLift,
    HandLayoutSyncEvent, TabletopHandLayoutBevyPlugin, TabletopHandLayoutResource,
    spawn_hand_card_slab,
};
pub use controller::HandFanController;
pub use digest::{fnv1a_64, json_digest};
pub use drag::{
    CancelReason, DragActionKind, DragCastState, DragOutcome, PlayZoneBounds, SnapTarget,
    compute_bezier_control,
};
pub use error::HandLayoutError;
pub use hand_fan_overlap_and_hit_bounds::{
    BASE_Z_ORDER_START, DEFAULT_HOVER_LIFT_PX, DESKTOP_1318X768_HEIGHT_PX,
    DESKTOP_1318X768_WIDTH_PX, FanCardHitBounds, FanLayoutBoundsError,
    HAND_FAN_BOUNDS_KANI_HARNESS_COUNT, HOVER_Z_LIFT_ORDER, HandFanViewport, MAX_FAN_CARD_COUNT,
    MIN_FAN_CARD_COUNT, MIN_HITBOX_STRIP_PX, MOBILE_390X844_HEIGHT_PX, MOBILE_390X844_WIDTH_PX,
    compute_card_slot_pure, compute_hand_fan_bounds, fan_layout_bounds_digest, hit_test_fan_bounds,
    solve_fan_horizontal_pure,
};
pub use layout::{
    BASE_SCALE_BPS, COMMAND_ZONE_SCALE_BPS, CardKind, CardRole, CastTiming, HOVER_SCALE_BPS,
    HandCardInput, HandCardLayout, HandFanConfig, HandFanLayout, HandOrCommandZone, MAX_HAND_CARDS,
    PlayabilityGlow, TargetingRequirement, TimingWindow, TurnContext, UnplayableReason,
    VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, ViewportPoint, classify_card_playability, compute_hand_fan,
};
pub use mana::{
    AutoTapPreview, ManaColor, ManaCost, ManaSource, ManaSourceKind, ManaSourceStatus,
    SourceUtilityFlag, TappedSourceAssignment, preview_auto_tap,
};
pub use showcase::{
    TabletopHandLayoutShowcase, showcase_tabletop_hand_layout, showcase_tabletop_hand_layout_json,
};
