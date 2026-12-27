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

pub mod arena_touch_controls;
pub mod digest;
pub mod error;
pub mod frame_pacer;
pub mod gesture;
pub mod layout;
pub mod phase_ring;
pub mod shell;
pub mod showcase;
pub mod trig;

pub use arena_touch_controls::{
    ArenaAutoPassToggleState, ArenaThumbRingHit, ArenaThumbRingLayout, AutoPassTogglePill,
    CastDragConfig, CastDragController, CastDragState, DEFAULT_FULL_CONTROL_LONG_PRESS_MS,
    ExplainerDrawerController, ExplainerDrawerInput, ExplainerDrawerLayout, ExplainerDrawerState,
    MAX_DRAWER_ZOOM_BPS, MAX_NESTED_EXPLAINER_DEPTH, MIN_DRAWER_ZOOM_BPS,
    MOBILE_4GB_CRITICAL_VRAM_MIB, MOBILE_4GB_MAX_VRAM_MIB, MOBILE_4GB_THROTTLED_VRAM_MIB,
    MobileSocBudgetProfile, SocPowerSample, TargetAnchor, TouchAutoPassMode,
    compute_explainer_drawer_layout, compute_mobile_4gb_soc_budget, compute_safe_rect,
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
