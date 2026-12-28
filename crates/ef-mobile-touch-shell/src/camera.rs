//! Deterministic pure-integer pinch-zoom camera controller state.
//!
//! Translates semantic zoom gestures (`TwoFingerPinchZoom`, `LongPressZoom`) into
//! smoothly clamped zoom magnification and bounded pan offsets without floating-point drift.

use serde::{Deserialize, Serialize};

use crate::error::MobileShellError;
use crate::gesture::{RecognizedGesture, ZoomLayer};
use crate::trig::BPS_ONE;

/// Default minimum camera zoom in basis points (`7_500` == 0.75x).
pub const DEFAULT_MIN_CAMERA_ZOOM_BPS: u32 = 7_500;
/// Default maximum camera zoom in basis points (`25_000` == 2.50x).
pub const DEFAULT_MAX_CAMERA_ZOOM_BPS: u32 = 25_000;
/// Default neutral camera zoom in basis points (`10_000` == 1.00x).
pub const DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS: u32 = BPS_ONE as u32;
/// Default maximum horizontal/vertical pan offset in physical pixels.
pub const DEFAULT_MAX_PAN_PX: i32 = 480;

/// Deterministic camera zoom and pan controller state driven by touch gestures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinchZoomCameraState {
    /// Layer currently targeted by magnification (`Battlefield` or `Stack`).
    pub active_layer: ZoomLayer,
    /// Current rendered zoom scale in basis points (`10_000` == 1.0x).
    pub current_zoom_bps: u32,
    /// Target zoom scale in basis points (`10_000` == 1.0x).
    pub target_zoom_bps: u32,
    /// Minimum allowed zoom scale in basis points.
    pub min_zoom_bps: u32,
    /// Maximum allowed zoom scale in basis points.
    pub max_zoom_bps: u32,
    /// Current horizontal pan offset in physical pixels.
    pub pan_x_px: i32,
    /// Current vertical pan offset in physical pixels.
    pub pan_y_px: i32,
    /// Maximum magnitude of horizontal pan offset in physical pixels.
    pub max_pan_x_px: i32,
    /// Maximum magnitude of vertical pan offset in physical pixels.
    pub max_pan_y_px: i32,
    /// Last gesture focal X coordinate in physical pixels.
    pub focal_x_px: i32,
    /// Last gesture focal Y coordinate in physical pixels.
    pub focal_y_px: i32,
    /// Prior zoom level saved when `LongPressZoom` activates.
    long_press_prior_bps: Option<u32>,
}

impl Default for PinchZoomCameraState {
    fn default() -> Self {
        Self {
            active_layer: ZoomLayer::Battlefield,
            current_zoom_bps: DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS,
            target_zoom_bps: DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS,
            min_zoom_bps: DEFAULT_MIN_CAMERA_ZOOM_BPS,
            max_zoom_bps: DEFAULT_MAX_CAMERA_ZOOM_BPS,
            pan_x_px: 0,
            pan_y_px: 0,
            max_pan_x_px: DEFAULT_MAX_PAN_PX,
            max_pan_y_px: DEFAULT_MAX_PAN_PX,
            focal_x_px: 0,
            focal_y_px: 0,
            long_press_prior_bps: None,
        }
    }
}

impl PinchZoomCameraState {
    /// Creates a camera controller with validated zoom and pan bounds.
    pub fn with_bounds(
        min_zoom_bps: u32,
        max_zoom_bps: u32,
        max_pan_x_px: i32,
        max_pan_y_px: i32,
    ) -> Result<Self, MobileShellError> {
        if min_zoom_bps == 0 || min_zoom_bps > max_zoom_bps {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: format!("invalid camera zoom range {min_zoom_bps}..={max_zoom_bps}"),
            });
        }
        if max_pan_x_px < 0 || max_pan_y_px < 0 {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: "camera max pan bounds must be >= 0".to_owned(),
            });
        }
        let neutral = DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS.clamp(min_zoom_bps, max_zoom_bps);
        Ok(Self {
            active_layer: ZoomLayer::Battlefield,
            current_zoom_bps: neutral,
            target_zoom_bps: neutral,
            min_zoom_bps,
            max_zoom_bps,
            pan_x_px: 0,
            pan_y_px: 0,
            max_pan_x_px,
            max_pan_y_px,
            focal_x_px: 0,
            focal_y_px: 0,
            long_press_prior_bps: None,
        })
    }

    fn safe_zoom_bounds(&self) -> (u32, u32) {
        let min_z = self.min_zoom_bps.max(1);
        let max_z = self.max_zoom_bps.max(min_z);
        (min_z, max_z)
    }

    /// Applies a recognized touch gesture to camera zoom and focal state.
    ///
    /// Returns `true` when the camera target changed.
    pub fn apply_gesture(&mut self, gesture: &RecognizedGesture) -> bool {
        let (min_z, max_z) = self.safe_zoom_bounds();
        match *gesture {
            RecognizedGesture::TwoFingerPinchZoom {
                layer,
                scale_bps,
                delta_bps: _,
                focal_x_px,
                focal_y_px,
            } => {
                let clamped = scale_bps.clamp(min_z, max_z);
                self.active_layer = layer;
                self.target_zoom_bps = clamped;
                self.current_zoom_bps = clamped;
                self.focal_x_px = focal_x_px;
                self.focal_y_px = focal_y_px;
                self.long_press_prior_bps = None;
                true
            }
            RecognizedGesture::LongPressZoom {
                layer, scale_bps, ..
            } => {
                if self.long_press_prior_bps.is_none() {
                    self.long_press_prior_bps = Some(self.target_zoom_bps);
                }
                let clamped = scale_bps.clamp(min_z, max_z);
                self.active_layer = layer;
                self.target_zoom_bps = clamped;
                true
            }
            RecognizedGesture::TapInspect { x_px, y_px, .. } => {
                self.focal_x_px = x_px;
                self.focal_y_px = y_px;
                false
            }
            RecognizedGesture::SwipeUpCast { .. } | RecognizedGesture::DoubleTapTapLand { .. } => {
                false
            }
        }
    }

    /// Restores the zoom level active prior to `LongPressZoom`, if any.
    pub fn release_long_press_zoom(&mut self) -> bool {
        let (min_z, max_z) = self.safe_zoom_bounds();
        if let Some(prior) = self.long_press_prior_bps.take() {
            self.target_zoom_bps = prior.clamp(min_z, max_z);
            true
        } else {
            false
        }
    }

    /// Sets the target zoom clamped within `[min_zoom_bps, max_zoom_bps]`.
    pub fn set_target_zoom_bps(&mut self, zoom_bps: u32) -> u32 {
        let (min_z, max_z) = self.safe_zoom_bounds();
        let clamped = zoom_bps.clamp(min_z, max_z);
        self.target_zoom_bps = clamped;
        clamped
    }

    /// Smoothly advances `current_zoom_bps` toward `target_zoom_bps` using integer damping.
    pub fn step_towards_target(&mut self, smoothing_bps: u32) {
        let (min_z, max_z) = self.safe_zoom_bounds();
        let alpha = i64::from(smoothing_bps.clamp(1, BPS_ONE as u32));
        let cur = i64::from(self.current_zoom_bps);
        let tgt = i64::from(self.target_zoom_bps);
        let diff = tgt - cur;
        if diff == 0 {
            self.current_zoom_bps = self.current_zoom_bps.clamp(min_z, max_z);
            return;
        }
        let step = diff * alpha / i64::from(BPS_ONE);
        let next = if step == 0 {
            cur + diff.signum()
        } else {
            cur + step
        };
        self.current_zoom_bps = next.clamp(i64::from(min_z), i64::from(max_z)) as u32;
    }

    /// Clamps pan offsets symmetrically within `[-max_pan, +max_pan]`.
    pub fn set_pan_clamped(&mut self, pan_x_px: i32, pan_y_px: i32) {
        let max_x = self.max_pan_x_px.max(0);
        let max_y = self.max_pan_y_px.max(0);
        self.pan_x_px = pan_x_px.clamp(-max_x, max_x);
        self.pan_y_px = pan_y_px.clamp(-max_y, max_y);
    }

    /// Applies an incremental pan delta clamped inside configured bounds.
    pub fn pan_by(&mut self, dx_px: i32, dy_px: i32) {
        self.set_pan_clamped(
            self.pan_x_px.saturating_add(dx_px),
            self.pan_y_px.saturating_add(dy_px),
        );
    }

    /// Resets zoom to neutral (`1.0x` clamped to bounds) and centers pan offsets.
    pub fn reset(&mut self) {
        let (min_z, max_z) = self.safe_zoom_bounds();
        let neutral = DEFAULT_NEUTRAL_CAMERA_ZOOM_BPS.clamp(min_z, max_z);
        self.current_zoom_bps = neutral;
        self.target_zoom_bps = neutral;
        self.pan_x_px = 0;
        self.pan_y_px = 0;
        self.long_press_prior_bps = None;
    }

    /// Inverse zoom factor in basis points (`10_000` == default distance; smaller = closer).
    #[must_use]
    pub fn camera_distance_factor_bps(&self) -> u32 {
        let zoom = u64::from(self.current_zoom_bps.max(1));
        let numerator = (BPS_ONE as u64).saturating_mul(BPS_ONE as u64);
        u32::try_from(numerator / zoom).unwrap_or(u32::MAX)
    }

    /// ASCII-only HUD label identifying the active camera focus layer.
    #[must_use]
    pub const fn hud_label(&self) -> &'static str {
        match self.active_layer {
            ZoomLayer::Battlefield => "CAM BF",
            ZoomLayer::Stack => "CAM STK",
        }
    }

    /// Formats the active zoom scale as an ASCII-only HUD string (e.g. `"ZOOM 1.50x"`).
    #[must_use]
    pub fn format_zoom_hud(&self) -> String {
        let whole = self.current_zoom_bps / (BPS_ONE as u32);
        let frac = (self.current_zoom_bps % (BPS_ONE as u32)) / 100;
        format!("ZOOM {whole}.{frac:02}x")
    }
}
