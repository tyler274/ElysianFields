#![forbid(unsafe_code)]
//! Bevy 0.20.1 and Avian 0.8.0 3D tabletop physics, card slab colliders,
//! hand fan layout, targeting arcs, and tutorial highlight pulses.

pub mod components;
pub mod constants;
pub mod layout;
pub mod playmat_and_zoom_bounds;
pub mod plugin;

pub use components::{CardPoseState, TabletopCard, TutorialHighlightPulse, spawn_card_slab};
pub use constants::{
    CARD_HEIGHT, CARD_INTERPOLATION_SPEED, CARD_THICKNESS, CARD_WIDTH, HAND_FAN_ELEVATION,
    HAND_FAN_RADIUS, HAND_FAN_SPACING, HAND_FAN_Z_STEP, MAX_INTERPOLATION_DT,
    TUTORIAL_PULSE_SPEED_RAD_PER_SEC,
};
pub use layout::{compute_hand_fan_transforms, sample_targeting_arc, tap_rotation};
pub use playmat_and_zoom_bounds::{
    CARD_HEIGHT_MM, CARD_WIDTH_MM, DEFAULT_PERMANENT_SLOT_CAPACITY, DEFAULT_PLAYMAT_DEPTH_MM,
    DEFAULT_PLAYMAT_WIDTH_MM, DEFAULT_ZOOM_MM, MAX_PERMANENT_SLOT_CAPACITY, MAX_PLAYMAT_DEPTH_MM,
    MAX_PLAYMAT_WIDTH_MM, MAX_ZOOM_MM, MIN_PERMANENT_SLOT_CAPACITY, MIN_PLAYMAT_DEPTH_MM,
    MIN_PLAYMAT_WIDTH_MM, MIN_ZOOM_MM, PlaymatBoundsMm, TABLETOP_3D_BOUNDS_KANI_HARNESS_COUNT,
    TabletopBoundsError, TabletopCameraZoomMm, clamp_permanent_slot_capacity_pure,
    clamp_permanent_slot_index_pure, clamp_playmat_bounds_pure, clamp_playmat_depth_mm_pure,
    clamp_playmat_width_mm_pure, clamp_zoom_mm_pure, validate_permanent_slot_index,
    validate_playmat_bounds, validate_zoom_mm,
};
pub use plugin::{
    Tabletop3dPlugin, advance_tutorial_pulses, build_headless_tabletop_app,
    interpolate_card_transforms,
};
