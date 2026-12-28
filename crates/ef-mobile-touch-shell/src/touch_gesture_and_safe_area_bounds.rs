//! Pure-integer Android/iOS notch safe-area clamping, minimum 44 px tap-target
//! hitbox enforcement, and drag-to-cast deadzone hysteresis with swipe velocity
//! bounds.
//!
//! Reuses [`SafeAreaInsets`], [`ScreenRect`], [`MIN_THUMB_TARGET_PX`], and
//! [`fnv1a_64`]. Zero Bevy, zero floats, zero unordered maps, zero wall-clock
//! calls, zero RNG, and `wasm32-unknown-unknown`-clean.

use serde::{Deserialize, Serialize};

use crate::arena_mobile_gestures::MIN_THUMB_TARGET_PX;
use crate::digest::fnv1a_64;
use crate::layout::{SafeAreaInsets, ScreenRect};

/// Number of unconditional zero-escape Kani harnesses defined in this module.
pub const TOUCH_SAFE_AREA_BOUNDS_KANI_HARNESS_COUNT: usize = 2;

/// Default upward drag threshold (px) required to enter `Dragging` from `Idle`.
pub const DEFAULT_DRAG_ENGAGE_PX: u32 = 24;

/// Default downward release threshold (px) below which `Dragging` cancels to `Idle`.
///
/// The band `[DEFAULT_DRAG_CANCEL_PX, DEFAULT_DRAG_ENGAGE_PX)` forms the
/// Schmitt-trigger hysteresis deadzone preventing flicker on micro-jitter.
pub const DEFAULT_DRAG_CANCEL_PX: u32 = 12;

/// Default upward drag distance (px) required to arm a spell cast.
pub const DEFAULT_CAST_COMMIT_PX: u32 = 96;

/// Default minimum swipe velocity (px/s) accepted to commit a cast on release.
pub const MIN_SWIPE_VELOCITY_PX_PER_SEC: u32 = 250;

/// Default maximum clamped swipe velocity (px/s).
pub const MAX_SWIPE_VELOCITY_PX_PER_SEC: u32 = 8_000;

/// Maximum viewport coordinate edge clamped into signed `i32` pixel space.
const MAX_VIEWPORT_EDGE_PX: u32 = i32::MAX as u32;

/// Clamps Android/iOS notch, rounded-corner, and home-indicator safe-area
/// insets to `(width_px, height_px)` and returns `(clamped_insets, safe_rect)`.
///
/// Guarantees:
/// - `clamped.left_px + clamped.right_px <= min(width_px, i32::MAX)`
/// - `clamped.top_px + clamped.bottom_px <= min(height_px, i32::MAX)`
/// - `safe_rect` has non-negative origin and lies inside `(0, 0, vw, vh)`.
#[must_use]
pub fn clamp_safe_area_and_viewport_pure(
    width_px: u32,
    height_px: u32,
    insets: SafeAreaInsets,
) -> (SafeAreaInsets, ScreenRect) {
    let vw = width_px.min(MAX_VIEWPORT_EDGE_PX);
    let vh = height_px.min(MAX_VIEWPORT_EDGE_PX);
    let clamped = insets.clamped_to(vw, vh);
    let used_w = clamped.left_px.saturating_add(clamped.right_px);
    let used_h = clamped.top_px.saturating_add(clamped.bottom_px);
    let safe = ScreenRect {
        x_px: clamped.left_px as i32,
        y_px: clamped.top_px as i32,
        width_px: vw.saturating_sub(used_w),
        height_px: vh.saturating_sub(used_h),
    };
    (clamped, safe)
}

/// Clamps `rect` so its size and position lie completely inside `safe`.
#[must_use]
pub fn clamp_rect_into_safe_area_pure(rect: ScreenRect, safe: ScreenRect) -> ScreenRect {
    let w = rect.width_px.min(safe.width_px);
    let h = rect.height_px.min(safe.height_px);
    let max_x = safe
        .x_px
        .saturating_add(i32::try_from(safe.width_px - w).unwrap_or(i32::MAX));
    let max_y = safe
        .y_px
        .saturating_add(i32::try_from(safe.height_px - h).unwrap_or(i32::MAX));
    ScreenRect {
        x_px: rect.x_px.clamp(safe.x_px, max_x),
        y_px: rect.y_px.clamp(safe.y_px, max_y),
        width_px: w,
        height_px: h,
    }
}

/// Enforces the `44 px` minimum ergonomic tap-target hitbox (`MIN_THUMB_TARGET_PX`),
/// expanding around the center of `rect` and clamping strictly inside `safe`.
///
/// If `safe` itself is smaller than `MIN_THUMB_TARGET_PX` along an axis, the
/// hitbox saturates to the full safe extent along that axis.
#[must_use]
pub fn enforce_min_tap_target_pure(rect: ScreenRect, safe: ScreenRect) -> ScreenRect {
    let min_w = MIN_THUMB_TARGET_PX.min(safe.width_px);
    let min_h = MIN_THUMB_TARGET_PX.min(safe.height_px);
    let target_w = rect.width_px.max(min_w).min(safe.width_px);
    let target_h = rect.height_px.max(min_h).min(safe.height_px);

    let grow_w = target_w.saturating_sub(rect.width_px) / 2;
    let grow_h = target_h.saturating_sub(rect.height_px) / 2;
    let expanded = ScreenRect {
        x_px: rect
            .x_px
            .saturating_sub(i32::try_from(grow_w).unwrap_or(i32::MAX)),
        y_px: rect
            .y_px
            .saturating_sub(i32::try_from(grow_h).unwrap_or(i32::MAX)),
        width_px: target_w,
        height_px: target_h,
    };
    clamp_rect_into_safe_area_pure(expanded, safe)
}

/// Checks whether `rect` satisfies the minimum tap-target size and lies wholly
/// inside `safe`.
#[must_use]
pub fn is_valid_tap_target_pure(rect: ScreenRect, safe: ScreenRect) -> bool {
    let min_w = MIN_THUMB_TARGET_PX.min(safe.width_px);
    let min_h = MIN_THUMB_TARGET_PX.min(safe.height_px);
    if rect.width_px < min_w || rect.height_px < min_h {
        return false;
    }
    if rect.x_px < safe.x_px || rect.y_px < safe.y_px {
        return false;
    }
    let rect_right = i64::from(rect.x_px) + i64::from(rect.width_px);
    let rect_bottom = i64::from(rect.y_px) + i64::from(rect.height_px);
    let safe_right = i64::from(safe.x_px) + i64::from(safe.width_px);
    let safe_bottom = i64::from(safe.y_px) + i64::from(safe.height_px);
    rect_right <= safe_right && rect_bottom <= safe_bottom
}

/// Deterministic 64-bit FNV-1a digest over clamped safe-area insets and rect.
#[must_use]
pub fn safe_area_bounds_digest(insets: SafeAreaInsets, safe: ScreenRect) -> u64 {
    let mut buf = [0_u8; 32];
    buf[0..4].copy_from_slice(&insets.top_px.to_le_bytes());
    buf[4..8].copy_from_slice(&insets.right_px.to_le_bytes());
    buf[8..12].copy_from_slice(&insets.bottom_px.to_le_bytes());
    buf[12..16].copy_from_slice(&insets.left_px.to_le_bytes());
    buf[16..20].copy_from_slice(&safe.x_px.to_le_bytes());
    buf[20..24].copy_from_slice(&safe.y_px.to_le_bytes());
    buf[24..28].copy_from_slice(&safe.width_px.to_le_bytes());
    buf[28..32].copy_from_slice(&safe.height_px.to_le_bytes());
    fnv1a_64(&buf)
}

/// State of the drag-to-cast deadzone hysteresis guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DragCastPhase {
    /// No drag active.
    #[default]
    Idle,
    /// Pointer exceeded `engage_px`; inside drag mode until below `cancel_px`.
    Dragging,
    /// Pointer reached `cast_commit_px`; release commits if velocity is valid.
    CastArmed,
}

/// Decision emitted by one step of [`step_drag_cast_hysteresis_pure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DragCastDecision {
    /// Remained idle below the engage threshold.
    StayIdle,
    /// Crossed `engage_px` and began dragging.
    BeginDrag,
    /// Remained engaged inside the hysteresis deadzone.
    HoldHysteresis,
    /// Dropped below `cancel_px` or released before arming.
    CancelToIdle,
    /// Reached or stayed above `cast_commit_px`.
    ArmCast,
    /// Released from `CastArmed` with bounded valid swipe velocity.
    CommitCast,
    /// Released from `CastArmed` with zero `dt_ms` or insufficient velocity.
    RejectVelocity,
}

/// Threshold configuration for drag-to-cast deadzone hysteresis and velocity bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DragCastHysteresisConfig {
    /// Upward drag (px) needed to leave `Idle` into `Dragging`.
    pub engage_px: u32,
    /// Upward drag (px) below which `Dragging` cancels back to `Idle`.
    pub cancel_px: u32,
    /// Upward drag (px) needed to arm a cast.
    pub cast_commit_px: u32,
    /// Minimum swipe velocity (px/s) required to commit on release.
    pub min_swipe_velocity_px_per_sec: u32,
    /// Maximum clamped swipe velocity (px/s).
    pub max_swipe_velocity_px_per_sec: u32,
}

impl Default for DragCastHysteresisConfig {
    fn default() -> Self {
        Self {
            engage_px: DEFAULT_DRAG_ENGAGE_PX,
            cancel_px: DEFAULT_DRAG_CANCEL_PX,
            cast_commit_px: DEFAULT_CAST_COMMIT_PX,
            min_swipe_velocity_px_per_sec: MIN_SWIPE_VELOCITY_PX_PER_SEC,
            max_swipe_velocity_px_per_sec: MAX_SWIPE_VELOCITY_PX_PER_SEC,
        }
    }
}

impl DragCastHysteresisConfig {
    /// Returns normalized thresholds satisfying `cancel_px <= engage_px <= cast_commit_px`
    /// and `min_swipe_velocity_px_per_sec <= max_swipe_velocity_px_per_sec`.
    #[must_use]
    pub const fn normalized(self) -> Self {
        let cancel_px = if self.cancel_px > self.engage_px {
            self.engage_px
        } else {
            self.cancel_px
        };
        let cast_commit_px = if self.cast_commit_px < self.engage_px {
            self.engage_px
        } else {
            self.cast_commit_px
        };
        let min_vel = if self.min_swipe_velocity_px_per_sec > self.max_swipe_velocity_px_per_sec {
            self.max_swipe_velocity_px_per_sec
        } else {
            self.min_swipe_velocity_px_per_sec
        };
        Self {
            engage_px: self.engage_px,
            cancel_px,
            cast_commit_px,
            min_swipe_velocity_px_per_sec: min_vel,
            max_swipe_velocity_px_per_sec: self.max_swipe_velocity_px_per_sec,
        }
    }
}

/// Computes integer swipe velocity in `px/s`, clamped to `0..=max_velocity`.
///
/// Returns `0` when `dt_ms == 0` (fail-closed zero-duration guard).
#[must_use]
pub const fn clamp_swipe_velocity_pure(distance_px: u32, dt_ms: u64, max_velocity: u32) -> u32 {
    if dt_ms == 0 || max_velocity == 0 {
        return 0;
    }
    let numerator = (distance_px as u128).saturating_mul(1_000_u128);
    let raw = numerator / (dt_ms as u128);
    let cap = max_velocity as u128;
    if raw > cap { max_velocity } else { raw as u32 }
}

/// Pure Schmitt-trigger transition for drag-to-cast deadzone hysteresis and
/// release velocity validation.
#[must_use]
pub const fn step_drag_cast_hysteresis_pure(
    phase: DragCastPhase,
    drag_up_px: i32,
    dt_ms: u64,
    released: bool,
    cfg: DragCastHysteresisConfig,
) -> (DragCastPhase, DragCastDecision) {
    let norm = cfg.normalized();
    let up = if drag_up_px < 0 { 0 } else { drag_up_px as u32 };

    match phase {
        DragCastPhase::Idle => {
            if released {
                return (DragCastPhase::Idle, DragCastDecision::StayIdle);
            }
            if up >= norm.cast_commit_px {
                (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
            } else if up >= norm.engage_px {
                (DragCastPhase::Dragging, DragCastDecision::BeginDrag)
            } else {
                (DragCastPhase::Idle, DragCastDecision::StayIdle)
            }
        }
        DragCastPhase::Dragging => {
            if released || up < norm.cancel_px {
                (DragCastPhase::Idle, DragCastDecision::CancelToIdle)
            } else if up >= norm.cast_commit_px {
                (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
            } else {
                (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
            }
        }
        DragCastPhase::CastArmed => {
            if released {
                let vel = clamp_swipe_velocity_pure(up, dt_ms, norm.max_swipe_velocity_px_per_sec);
                if dt_ms > 0 && vel >= norm.min_swipe_velocity_px_per_sec {
                    (DragCastPhase::Idle, DragCastDecision::CommitCast)
                } else {
                    (DragCastPhase::Idle, DragCastDecision::RejectVelocity)
                }
            } else if up < norm.cancel_px {
                (DragCastPhase::Idle, DragCastDecision::CancelToIdle)
            } else if up < norm.engage_px {
                (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
            } else {
                (DragCastPhase::CastArmed, DragCastDecision::ArmCast)
            }
        }
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    #[kani::proof]
    fn prove_safe_area_and_tap_target_contained() {
        let width_px = kani::any::<u32>();
        let height_px = kani::any::<u32>();
        let insets = SafeAreaInsets {
            top_px: kani::any::<u32>(),
            right_px: kani::any::<u32>(),
            bottom_px: kani::any::<u32>(),
            left_px: kani::any::<u32>(),
        };
        let (clamped, safe) = clamp_safe_area_and_viewport_pure(width_px, height_px, insets);
        let vw = width_px.min(MAX_VIEWPORT_EDGE_PX);
        let vh = height_px.min(MAX_VIEWPORT_EDGE_PX);

        assert!(u64::from(clamped.left_px) + u64::from(clamped.right_px) <= u64::from(vw));
        assert!(u64::from(clamped.top_px) + u64::from(clamped.bottom_px) <= u64::from(vh));
        assert!(safe.x_px >= 0 && safe.y_px >= 0);
        assert!(u64::from(safe.x_px as u32) + u64::from(safe.width_px) <= u64::from(vw));
        assert!(u64::from(safe.y_px as u32) + u64::from(safe.height_px) <= u64::from(vh));

        let raw_target = ScreenRect {
            x_px: kani::any::<i32>(),
            y_px: kani::any::<i32>(),
            width_px: kani::any::<u32>(),
            height_px: kani::any::<u32>(),
        };
        let fixed = enforce_min_tap_target_pure(raw_target, safe);
        assert!(is_valid_tap_target_pure(fixed, safe));
    }

    #[kani::proof]
    fn prove_drag_hysteresis_and_swipe_velocity_bounded() {
        let dist = kani::any::<u32>();
        let dt_ms = kani::any::<u64>();
        let min_vel = kani::any::<u32>();
        let max_vel = kani::any::<u32>();

        let vel = clamp_swipe_velocity_pure(dist, dt_ms, max_vel);
        assert!(vel <= max_vel);
        if dt_ms == 0 {
            assert_eq!(vel, 0);
        }

        let cfg = DragCastHysteresisConfig {
            engage_px: kani::any::<u32>(),
            cancel_px: kani::any::<u32>(),
            cast_commit_px: kani::any::<u32>(),
            min_swipe_velocity_px_per_sec: min_vel,
            max_swipe_velocity_px_per_sec: max_vel,
        };
        let norm = cfg.normalized();
        let drag_up_px = kani::any::<i32>();
        let up = if drag_up_px < 0 { 0 } else { drag_up_px as u32 };

        if up >= norm.cancel_px && up < norm.engage_px {
            assert_eq!(
                step_drag_cast_hysteresis_pure(DragCastPhase::Idle, drag_up_px, dt_ms, false, cfg),
                (DragCastPhase::Idle, DragCastDecision::StayIdle)
            );
            assert_eq!(
                step_drag_cast_hysteresis_pure(
                    DragCastPhase::Dragging,
                    drag_up_px,
                    dt_ms,
                    false,
                    cfg
                ),
                (DragCastPhase::Dragging, DragCastDecision::HoldHysteresis)
            );
        }

        if dt_ms == 0 {
            let (_next, decision) =
                step_drag_cast_hysteresis_pure(DragCastPhase::CastArmed, drag_up_px, 0, true, cfg);
            assert_eq!(decision, DragCastDecision::RejectVelocity);
        }
    }
}
