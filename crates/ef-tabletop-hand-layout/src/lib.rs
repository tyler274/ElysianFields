//! MTG Arena-grade arc hand-fan layout, hover lift with neighbor separation,
//! drag-to-cast trajectory, targeting arrow aiming, and pre-cast auto-tap mana
//! preview engine using pure deterministic integer basis-point math (`0..=10000`).

#![forbid(unsafe_code)]

pub mod controller;
pub mod digest;
pub mod drag;
pub mod error;
pub mod layout;
pub mod mana;
pub mod showcase;

pub use controller::HandFanController;
pub use digest::{fnv1a_64, json_digest};
pub use drag::{
    CancelReason, DragActionKind, DragCastState, DragOutcome, PlayZoneBounds, SnapTarget,
    compute_bezier_control,
};
pub use error::HandLayoutError;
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
