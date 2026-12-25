//! Bevy 0.20.1 and Avian 0.8.0 3D tabletop physics, card slab colliders,
//! hand fan layout, targeting arcs, and tutorial highlight pulses.

pub mod components;
pub mod constants;
pub mod layout;
pub mod plugin;

pub use components::{CardPoseState, TabletopCard, TutorialHighlightPulse, spawn_card_slab};
pub use constants::{
    CARD_HEIGHT, CARD_INTERPOLATION_SPEED, CARD_THICKNESS, CARD_WIDTH, HAND_FAN_ELEVATION,
    HAND_FAN_RADIUS, HAND_FAN_SPACING, HAND_FAN_Z_STEP, MAX_INTERPOLATION_DT,
    TUTORIAL_PULSE_SPEED_RAD_PER_SEC,
};
pub use layout::{compute_hand_fan_transforms, sample_targeting_arc, tap_rotation};
pub use plugin::{
    Tabletop3dPlugin, advance_tutorial_pulses, build_headless_tabletop_app,
    interpolate_card_transforms,
};
