//! Deterministic pure-integer mobile touch shell providing:
//! - Touch gesture FSM (`TapInspect`, `LongPressZoom`, `SwipeUpCast`,
//!   `DoubleTapTapLand`, `TwoFingerPinchZoom`) with smooth clamped zoom
//! - One-thumb bottom Phase Ring radial layout & hit-testing (left/right-handed)
//! - Safe-area inset responsive layout breakpoints (`PhonePortrait`,
//!   `PhoneLandscape`, `Tablet`, `FoldableUnfolded`)
//! - Thermal/battery adaptive Frame Pacer (`BatterySaver30`, `Balanced60`,
//!   `Performance120`) with hysteresis recovery
//! - Lossless JSON round-trip, FNV-1a 64-bit digest, and showcase output

#![forbid(unsafe_code)]

pub mod arena_mobile_gestures;
pub mod arena_touch_controls;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod camera;
pub mod digest;
pub mod error;
pub mod frame_pacer;
pub mod gesture;
pub mod layout;
pub mod phase_ring;
pub mod shell;
pub mod showcase;
pub mod touch_gesture_and_safe_area_bounds;
pub mod trig;

pub use arena_mobile_gestures::{
    ARENA_MOBILE_GESTURES_KANI_HARNESS_COUNT, ArenaMobileGesturesSnapshot,
    CompactStackDrawerLayout, CompactStackDrawerState, DEFAULT_INSPECT_DRAG_SLOP_PX,
    DEFAULT_INSPECT_LONG_PRESS_MS, MIN_THUMB_TARGET_PX, MobileInspectConfig, MobileInspectEvent,
    MobileInspectFsm, MobileInspectState, MobileInspectTransition, SAFE_CAM_MAX_ZOOM_BPS,
    SAFE_CAM_MIN_ZOOM_BPS, SAFE_CAM_NEUTRAL_ZOOM_BPS, SWIPE_ARC_SAMPLE_COUNT,
    SafeAreaBattlefieldCamera, SafeAreaCameraBounds, StackDrawerDetent, StackDrawerEntry,
    SwipeCastArcConfig, SwipeCastArcController, SwipeCastArcPhase, SwipeCastArcSample,
    ThumbAutoPassGeometry, ThumbReachZone, arena_mobile_gestures_digest,
    compute_compact_stack_drawer_layout, compute_safe_area_camera_bounds,
    compute_thumb_auto_pass_geometry,
};
pub use arena_touch_controls::{
    ArenaAutoPassToggleState, ArenaThumbRingHit, ArenaThumbRingLayout, AutoPassTogglePill,
    CastDragConfig, CastDragController, CastDragState, DEFAULT_FULL_CONTROL_LONG_PRESS_MS,
    ExplainerDrawerController, ExplainerDrawerInput, ExplainerDrawerLayout, ExplainerDrawerState,
    MAX_DRAWER_ZOOM_BPS, MAX_NESTED_EXPLAINER_DEPTH, MIN_DRAWER_ZOOM_BPS,
    MOBILE_4GB_CRITICAL_VRAM_MIB, MOBILE_4GB_MAX_VRAM_MIB, MOBILE_4GB_THROTTLED_VRAM_MIB,
    MobileSocBudgetProfile, SocPowerSample, TargetAnchor, TouchAutoPassMode,
    compute_explainer_drawer_layout, compute_mobile_4gb_soc_budget, compute_safe_rect,
};
#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    MobileHandednessCommand, MobileLayoutBreakpointState, MobilePowerUpdateCommand,
    MobileResizeCommand, MobileSafeAreaResource, MobileTouchActionQueue,
    MobileTouchShellBevyPlugin, MobileTouchShellResource, MobileTouchShellSystemSet,
    bevy_touch_to_shell_event,
};

pub use camera::{
    DEFAULT_MAX_CAMERA_ZOOM_BPS, DEFAULT_MAX_PAN_PX, DEFAULT_MIN_CAMERA_ZOOM_BPS,
    DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS, PinchZoomCameraState,
};
pub use digest::{fnv1a_64, json_digest};
pub use error::MobileShellError;
pub use frame_pacer::{
    FramePacerConfig, FramePacerMode, PacerTransition, PowerInput, ThermalFramePacer, ThermalState,
};
pub use gesture::{
    GestureConfig, GesturePhase, GestureRecognizer, PendingTap, RecognizedGesture, TouchEvent,
    ZoomLayer, ZoomState,
};
pub use layout::{
    LayoutBreakpoint, ResponsiveLayout, SafeAreaInsets, ScreenRect, ViewportMetrics,
    classify_breakpoint, compute_responsive_layout,
};
pub use phase_ring::{
    Handedness, PhaseRingConfig, PhaseRingHit, PhaseRingLayout, PhaseRingZone, TurnPhaseSlot,
};
pub use shell::{MobileTouchShell, MobileTouchShellSnapshot, ShellAction};
pub use showcase::{
    MobileTouchShellShowcase, showcase_mobile_touch_shell, showcase_mobile_touch_shell_json,
};
pub use touch_gesture_and_safe_area_bounds::{
    DEFAULT_CAST_COMMIT_PX, DEFAULT_DRAG_CANCEL_PX, DEFAULT_DRAG_ENGAGE_PX, DragCastDecision,
    DragCastHysteresisConfig, DragCastPhase, MAX_SWIPE_VELOCITY_PX_PER_SEC,
    MIN_SWIPE_VELOCITY_PX_PER_SEC, TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT,
    clamp_rect_into_safe_area_pure, clamp_safe_area_and_viewport_pure, clamp_swipe_velocity_pure,
    enforce_min_tap_target_pure, is_valid_tap_target_pure, safe_area_bounds_digest,
    step_drag_cast_hysteresis_pure,
};
