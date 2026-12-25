//! Physical tabletop dimensions and layout constants in metric world units.

/// Standard MTG card width in world units (63 mm scaled to 0.63).
pub const CARD_WIDTH: f32 = 0.63;

/// Standard MTG card slab thickness in world units.
pub const CARD_THICKNESS: f32 = 0.01;

/// Standard MTG card height/length in world units (88 mm scaled to 0.88).
pub const CARD_HEIGHT: f32 = 0.88;

/// Radius of the curved hand fan arc in world units.
pub const HAND_FAN_RADIUS: f32 = 3.2;

/// Minimum center-to-center chord spacing between adjacent cards in a hand fan.
///
/// Kept strictly greater than [`CARD_WIDTH`] so adjacent cards never overlap.
pub const HAND_FAN_SPACING: f32 = 0.70;

/// Subtle vertical elevation arch across the hand fan curve.
pub const HAND_FAN_ELEVATION: f32 = 0.06;

/// Monotonic vertical Z-order offset between successive cards in a hand fan.
///
/// Kept strictly greater than [`CARD_THICKNESS`] to prevent z-fighting or slab overlap.
pub const HAND_FAN_Z_STEP: f32 = 0.012;

/// Exponential smoothing rate (per second) for card transform interpolation.
pub const CARD_INTERPOLATION_SPEED: f32 = 12.0;

/// Maximum per-tick delta time accepted by interpolation and pulse systems.
pub const MAX_INTERPOLATION_DT: f32 = 0.1;

/// Angular oscillation speed (radians per second) for tutorial highlight pulses.
pub const TUTORIAL_PULSE_SPEED_RAD_PER_SEC: f32 = 3.2;
