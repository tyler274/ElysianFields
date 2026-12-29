//! Deterministic integer-math touch gesture state machine supporting
//! `TapInspect`, `LongPressZoom`, `SwipeUpCast`, `DoubleTapTapLand`, and
//! `TwoFingerPinchZoom` with smooth clamped zoom for battlefield and stack layers.

use serde::{Deserialize, Serialize};

use crate::error::MobileShellError;
use crate::trig::{BPS_ONE, distance_px};

/// Target layer eligible for zoom magnification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ZoomLayer {
    Battlefield,
    Stack,
}

impl ZoomLayer {
    /// ASCII-only HUD label for the target zoom layer.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::Battlefield => "BATTLEFIELD",
            Self::Stack => "STACK",
        }
    }
}

/// Persisted clamped zoom state (basis points: `10_000 == 1.0x`) for each layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoomState {
    pub battlefield_bps: u32,
    pub stack_bps: u32,
}

impl Default for ZoomState {
    fn default() -> Self {
        Self {
            battlefield_bps: BPS_ONE as u32,
            stack_bps: BPS_ONE as u32,
        }
    }
}

impl ZoomState {
    /// Returns the current zoom scale in basis points for `layer`.
    #[must_use]
    pub const fn get(self, layer: ZoomLayer) -> u32 {
        match layer {
            ZoomLayer::Battlefield => self.battlefield_bps,
            ZoomLayer::Stack => self.stack_bps,
        }
    }

    /// Sets the zoom scale in basis points for `layer`.
    pub const fn set(&mut self, layer: ZoomLayer, value_bps: u32) {
        match layer {
            ZoomLayer::Battlefield => self.battlefield_bps = value_bps,
            ZoomLayer::Stack => self.stack_bps = value_bps,
        }
    }
}

/// Validation-checked timing and distance thresholds for gesture recognition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GestureConfig {
    /// Minimum hold duration in milliseconds to trigger `LongPressZoom`.
    pub long_press_ms: u64,
    /// Maximum time between two taps to trigger `DoubleTapTapLand`.
    pub double_tap_window_ms: u64,
    /// Maximum distance between tap 1 and tap 2 to count as a double-tap.
    pub double_tap_slop_px: u32,
    /// Maximum finger drift from touchdown to still count as a tap or long press.
    pub tap_slop_px: u32,
    /// Minimum upward vertical displacement (`start_y - current_y`) to trigger `SwipeUpCast`.
    pub swipe_up_min_px: u32,
    /// Maximum horizontal-to-vertical ratio in bps for an upward swipe (`7_000` == 0.70x).
    pub swipe_up_max_horiz_ratio_bps: u32,
    /// Minimum allowed pinch zoom scale in basis points (`7_500` == 0.75x).
    pub min_zoom_bps: u32,
    /// Maximum allowed pinch zoom scale in basis points (`25_000` == 2.50x).
    pub max_zoom_bps: u32,
    /// Smoothing factor in bps for pinch zoom updates (`1..=10_000`, lower = smoother damping).
    pub pinch_smoothing_bps: u32,
    /// Target magnification in bps emitted by `LongPressZoom`.
    pub long_press_zoom_bps: u32,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            long_press_ms: 450,
            double_tap_window_ms: 300,
            double_tap_slop_px: 48,
            tap_slop_px: 20,
            swipe_up_min_px: 96,
            swipe_up_max_horiz_ratio_bps: 7_000,
            min_zoom_bps: 7_500,
            max_zoom_bps: 25_000,
            pinch_smoothing_bps: 5_000,
            long_press_zoom_bps: 18_000,
        }
    }
}

impl GestureConfig {
    /// Validates gesture thresholds and zoom bounds.
    pub fn validate(self) -> Result<Self, MobileShellError> {
        if self.long_press_ms == 0 {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: "long_press_ms must be > 0".to_owned(),
            });
        }
        if self.double_tap_window_ms == 0 {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: "double_tap_window_ms must be > 0".to_owned(),
            });
        }
        if self.swipe_up_min_px == 0 {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: "swipe_up_min_px must be > 0".to_owned(),
            });
        }
        if self.min_zoom_bps == 0 || self.min_zoom_bps > self.max_zoom_bps {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: format!(
                    "invalid zoom range {}..={}",
                    self.min_zoom_bps, self.max_zoom_bps
                ),
            });
        }
        if self.pinch_smoothing_bps == 0 || self.pinch_smoothing_bps > BPS_ONE as u32 {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: format!(
                    "pinch_smoothing_bps {} must be in 1..=10000",
                    self.pinch_smoothing_bps
                ),
            });
        }
        if self.long_press_zoom_bps < self.min_zoom_bps
            || self.long_press_zoom_bps > self.max_zoom_bps
        {
            return Err(MobileShellError::InvalidGestureConfig {
                reason: format!(
                    "long_press_zoom_bps {} outside zoom range {}..={}",
                    self.long_press_zoom_bps, self.min_zoom_bps, self.max_zoom_bps
                ),
            });
        }
        Ok(self)
    }
}

/// Incoming pointer contact event with integer pixel coordinates and millisecond clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TouchEvent {
    Down {
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
        target_id: String,
        layer: ZoomLayer,
    },
    Move {
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
    },
    Up {
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
    },
    Cancel {
        pointer_id: u32,
        timestamp_ms: u64,
    },
    /// Timer tick driving `LongPressZoom` detection without requiring movement.
    Tick {
        now_ms: u64,
    },
}

/// Semantic gesture emitted by [`GestureRecognizer`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecognizedGesture {
    TapInspect {
        target_id: String,
        x_px: i32,
        y_px: i32,
    },
    LongPressZoom {
        target_id: String,
        layer: ZoomLayer,
        scale_bps: u32,
    },
    SwipeUpCast {
        target_id: String,
        delta_y_px: i32,
        velocity_px_per_sec: i64,
    },
    DoubleTapTapLand {
        target_id: String,
    },
    TwoFingerPinchZoom {
        layer: ZoomLayer,
        scale_bps: u32,
        delta_bps: i32,
        focal_x_px: i32,
        focal_y_px: i32,
    },
}

impl RecognizedGesture {
    /// ASCII-only HUD label summarizing the recognized gesture.
    #[must_use]
    pub const fn hud_label(&self) -> &'static str {
        match self {
            Self::TapInspect { .. } => "TAP INSPECT",
            Self::LongPressZoom { .. } => "LONG PRESS ZOOM",
            Self::SwipeUpCast { .. } => "SWIPE CAST",
            Self::DoubleTapTapLand { .. } => "DOUBLE TAP LAND",
            Self::TwoFingerPinchZoom { .. } => "PINCH ZOOM",
        }
    }
}

/// Previous completed tap retained for double-tap detection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingTap {
    pub target_id: String,
    pub x_px: i32,
    pub y_px: i32,
    pub release_ms: u64,
}

/// Active state of the touch gesture finite-state machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GesturePhase {
    Idle,
    SingleDown {
        pointer_id: u32,
        target_id: String,
        layer: ZoomLayer,
        start_x_px: i32,
        start_y_px: i32,
        last_x_px: i32,
        last_y_px: i32,
        down_ms: u64,
    },
    LongPressActive {
        pointer_id: u32,
        target_id: String,
        layer: ZoomLayer,
        hold_x_px: i32,
        hold_y_px: i32,
        down_ms: u64,
        triggered_ms: u64,
        prior_scale_bps: u32,
    },
    Dragging {
        pointer_id: u32,
        target_id: String,
        layer: ZoomLayer,
        start_x_px: i32,
        start_y_px: i32,
        last_x_px: i32,
        last_y_px: i32,
        down_ms: u64,
        last_ms: u64,
    },
    Pinching {
        primary_id: u32,
        secondary_id: u32,
        layer: ZoomLayer,
        primary_x_px: i32,
        primary_y_px: i32,
        secondary_x_px: i32,
        secondary_y_px: i32,
        initial_dist_px: u32,
        base_scale_bps: u32,
    },
}

/// Deterministic touch gesture recognizer backed by pure integer math.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GestureRecognizer {
    pub config: GestureConfig,
    pub phase: GesturePhase,
    pub last_tap: Option<PendingTap>,
    pub zoom: ZoomState,
    pub recognized_count: u64,
}

impl GestureRecognizer {
    /// Creates a new recognizer initialized to `Idle` with default `1.0x` zoom.
    pub fn new(config: GestureConfig) -> Result<Self, MobileShellError> {
        let config = config.validate()?;
        Ok(Self {
            config,
            phase: GesturePhase::Idle,
            last_tap: None,
            zoom: ZoomState::default(),
            recognized_count: 0,
        })
    }

    /// Feeds one [`TouchEvent`] into the state machine and returns any recognized gesture.
    pub fn handle_event(&mut self, event: TouchEvent) -> Option<RecognizedGesture> {
        let emitted = match event {
            TouchEvent::Tick { now_ms } => self.handle_tick(now_ms),
            TouchEvent::Down {
                pointer_id,
                x_px,
                y_px,
                timestamp_ms,
                target_id,
                layer,
            } => self.handle_down(pointer_id, x_px, y_px, timestamp_ms, target_id, layer),
            TouchEvent::Move {
                pointer_id,
                x_px,
                y_px,
                timestamp_ms,
            } => self.handle_move(pointer_id, x_px, y_px, timestamp_ms),
            TouchEvent::Up {
                pointer_id,
                x_px,
                y_px,
                timestamp_ms,
            } => self.handle_up(pointer_id, x_px, y_px, timestamp_ms),
            TouchEvent::Cancel {
                pointer_id,
                timestamp_ms: _,
            } => {
                self.handle_cancel(pointer_id);
                None
            }
        };
        if emitted.is_some() {
            self.recognized_count = self.recognized_count.saturating_add(1);
        }
        emitted
    }

    fn safe_zoom_bounds(&self) -> (u32, u32) {
        let min_z = self.config.min_zoom_bps.max(1);
        let max_z = self.config.max_zoom_bps.max(min_z);
        (min_z, max_z)
    }

    /// Smoothly clamps and updates zoom for `layer` directly (e.g. reset button).
    pub fn set_zoom_bps(&mut self, layer: ZoomLayer, target_bps: u32) -> u32 {
        let (min_z, max_z) = self.safe_zoom_bounds();
        let clamped = target_bps.clamp(min_z, max_z);
        self.zoom.set(layer, clamped);
        clamped
    }

    /// Resets transient contact state to `Idle` while retaining layer zoom levels.
    pub fn reset_contacts(&mut self) {
        self.phase = GesturePhase::Idle;
        self.last_tap = None;
    }

    fn handle_tick(&mut self, now_ms: u64) -> Option<RecognizedGesture> {
        // Expire stale double-tap candidate deterministically.
        if let Some(ref prev) = self.last_tap
            && now_ms.saturating_sub(prev.release_ms) > self.config.double_tap_window_ms
        {
            self.last_tap = None;
        }

        match self.phase.clone() {
            GesturePhase::SingleDown {
                pointer_id,
                target_id,
                layer,
                start_x_px,
                start_y_px,
                down_ms,
                ..
            } if now_ms.saturating_sub(down_ms) >= self.config.long_press_ms => {
                let (min_z, max_z) = self.safe_zoom_bounds();
                let prior_scale_bps = self.zoom.get(layer);
                let scale_bps = self.config.long_press_zoom_bps.clamp(min_z, max_z);
                self.zoom.set(layer, scale_bps);
                self.last_tap = None;
                self.phase = GesturePhase::LongPressActive {
                    pointer_id,
                    target_id: target_id.clone(),
                    layer,
                    hold_x_px: start_x_px,
                    hold_y_px: start_y_px,
                    down_ms,
                    triggered_ms: now_ms,
                    prior_scale_bps,
                };
                Some(RecognizedGesture::LongPressZoom {
                    target_id,
                    layer,
                    scale_bps,
                })
            }
            _ => None,
        }
    }

    fn handle_down(
        &mut self,
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
        target_id: String,
        layer: ZoomLayer,
    ) -> Option<RecognizedGesture> {
        match self.phase.clone() {
            GesturePhase::Idle => {
                self.phase = GesturePhase::SingleDown {
                    pointer_id,
                    target_id,
                    layer,
                    start_x_px: x_px,
                    start_y_px: y_px,
                    last_x_px: x_px,
                    last_y_px: y_px,
                    down_ms: timestamp_ms,
                };
                None
            }
            // Second finger promotes SingleDown / Dragging / LongPressActive into TwoFingerPinchZoom.
            GesturePhase::SingleDown {
                pointer_id: primary_id,
                last_x_px,
                last_y_px,
                layer: primary_layer,
                ..
            }
            | GesturePhase::Dragging {
                pointer_id: primary_id,
                last_x_px,
                last_y_px,
                layer: primary_layer,
                ..
            }
            | GesturePhase::LongPressActive {
                pointer_id: primary_id,
                hold_x_px: last_x_px,
                hold_y_px: last_y_px,
                layer: primary_layer,
                ..
            } if pointer_id != primary_id => {
                let dist = distance_px(last_x_px, last_y_px, x_px, y_px).max(1);
                let base_scale_bps = self.zoom.get(primary_layer);
                self.last_tap = None;
                self.phase = GesturePhase::Pinching {
                    primary_id,
                    secondary_id: pointer_id,
                    layer: primary_layer,
                    primary_x_px: last_x_px,
                    primary_y_px: last_y_px,
                    secondary_x_px: x_px,
                    secondary_y_px: y_px,
                    initial_dist_px: dist,
                    base_scale_bps,
                };
                None
            }
            _ => None,
        }
    }

    fn handle_move(
        &mut self,
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
    ) -> Option<RecognizedGesture> {
        match self.phase.clone() {
            GesturePhase::SingleDown {
                pointer_id: pid,
                target_id,
                layer,
                start_x_px,
                start_y_px,
                down_ms,
                ..
            } if pid == pointer_id => {
                let drift = distance_px(start_x_px, start_y_px, x_px, y_px);
                if drift > self.config.tap_slop_px {
                    self.last_tap = None;
                    self.phase = GesturePhase::Dragging {
                        pointer_id: pid,
                        target_id,
                        layer,
                        start_x_px,
                        start_y_px,
                        last_x_px: x_px,
                        last_y_px: y_px,
                        down_ms,
                        last_ms: timestamp_ms,
                    };
                } else {
                    self.phase = GesturePhase::SingleDown {
                        pointer_id: pid,
                        target_id,
                        layer,
                        start_x_px,
                        start_y_px,
                        last_x_px: x_px,
                        last_y_px: y_px,
                        down_ms,
                    };
                }
                None
            }
            GesturePhase::Dragging {
                pointer_id: pid,
                target_id,
                layer,
                start_x_px,
                start_y_px,
                down_ms,
                ..
            } if pid == pointer_id => {
                self.phase = GesturePhase::Dragging {
                    pointer_id: pid,
                    target_id,
                    layer,
                    start_x_px,
                    start_y_px,
                    last_x_px: x_px,
                    last_y_px: y_px,
                    down_ms,
                    last_ms: timestamp_ms,
                };
                None
            }
            GesturePhase::Pinching {
                primary_id,
                secondary_id,
                layer,
                mut primary_x_px,
                mut primary_y_px,
                mut secondary_x_px,
                mut secondary_y_px,
                initial_dist_px,
                base_scale_bps,
            } if pointer_id == primary_id || pointer_id == secondary_id => {
                if pointer_id == primary_id {
                    primary_x_px = x_px;
                    primary_y_px = y_px;
                } else {
                    secondary_x_px = x_px;
                    secondary_y_px = y_px;
                }

                let (min_z, max_z) = self.safe_zoom_bounds();
                let cur_dist =
                    distance_px(primary_x_px, primary_y_px, secondary_x_px, secondary_y_px).max(1);
                let raw_scale = u64::from(base_scale_bps).saturating_mul(u64::from(cur_dist))
                    / u64::from(initial_dist_px.max(1));
                let raw_clamped = raw_scale.clamp(u64::from(min_z), u64::from(max_z)) as i64;
                let current_bps = i64::from(self.zoom.get(layer));
                let smoothing_bps =
                    i64::from(self.config.pinch_smoothing_bps.clamp(1, BPS_ONE as u32));
                let smoothed =
                    current_bps + (raw_clamped - current_bps) * smoothing_bps / i64::from(BPS_ONE);
                let next_scale_bps = smoothed.clamp(i64::from(min_z), i64::from(max_z)) as u32;
                let delta_bps = (i64::from(next_scale_bps) - current_bps)
                    .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                    as i32;
                self.zoom.set(layer, next_scale_bps);

                let focal_x_px = (i64::from(primary_x_px) + i64::from(secondary_x_px)) / 2;
                let focal_y_px = (i64::from(primary_y_px) + i64::from(secondary_y_px)) / 2;

                self.phase = GesturePhase::Pinching {
                    primary_id,
                    secondary_id,
                    layer,
                    primary_x_px,
                    primary_y_px,
                    secondary_x_px,
                    secondary_y_px,
                    initial_dist_px,
                    base_scale_bps,
                };

                Some(RecognizedGesture::TwoFingerPinchZoom {
                    layer,
                    scale_bps: next_scale_bps,
                    delta_bps,
                    focal_x_px: focal_x_px as i32,
                    focal_y_px: focal_y_px as i32,
                })
            }
            _ => None,
        }
    }

    fn handle_up(
        &mut self,
        pointer_id: u32,
        x_px: i32,
        y_px: i32,
        timestamp_ms: u64,
    ) -> Option<RecognizedGesture> {
        match self.phase.clone() {
            GesturePhase::SingleDown {
                pointer_id: pid,
                target_id,
                layer,
                start_x_px,
                start_y_px,
                down_ms,
                ..
            } if pid == pointer_id => {
                self.phase = GesturePhase::Idle;
                let drift = distance_px(start_x_px, start_y_px, x_px, y_px);

                // Quick upward release before long press can still classify as SwipeUpCast.
                if drift > self.config.tap_slop_px {
                    return self.try_classify_swipe_up(
                        &target_id,
                        start_x_px,
                        start_y_px,
                        x_px,
                        y_px,
                        down_ms,
                        timestamp_ms,
                    );
                }

                // A release past long_press_ms without a preceding Tick triggers LongPressZoom.
                if timestamp_ms.saturating_sub(down_ms) >= self.config.long_press_ms {
                    let (min_z, max_z) = self.safe_zoom_bounds();
                    let scale_bps = self.config.long_press_zoom_bps.clamp(min_z, max_z);
                    self.zoom.set(layer, scale_bps);
                    self.last_tap = None;
                    return Some(RecognizedGesture::LongPressZoom {
                        target_id,
                        layer,
                        scale_bps,
                    });
                }

                // Check double-tap window against prior tap on same target and proximity.
                if let Some(prev) = self.last_tap.take() {
                    let dt = timestamp_ms.saturating_sub(prev.release_ms);
                    let dd = distance_px(prev.x_px, prev.y_px, x_px, y_px);
                    if prev.target_id == target_id
                        && dt <= self.config.double_tap_window_ms
                        && dd <= self.config.double_tap_slop_px
                    {
                        return Some(RecognizedGesture::DoubleTapTapLand { target_id });
                    }
                }

                self.last_tap = Some(PendingTap {
                    target_id: target_id.clone(),
                    x_px,
                    y_px,
                    release_ms: timestamp_ms,
                });
                Some(RecognizedGesture::TapInspect {
                    target_id,
                    x_px,
                    y_px,
                })
            }
            GesturePhase::LongPressActive {
                pointer_id: pid,
                layer,
                prior_scale_bps,
                ..
            } if pid == pointer_id => {
                // Restore prior zoom level once the long-press inspect finger lifts.
                self.zoom.set(layer, prior_scale_bps);
                self.phase = GesturePhase::Idle;
                None
            }
            GesturePhase::Dragging {
                pointer_id: pid,
                target_id,
                start_x_px,
                start_y_px,
                down_ms,
                ..
            } if pid == pointer_id => {
                self.phase = GesturePhase::Idle;
                self.try_classify_swipe_up(
                    &target_id,
                    start_x_px,
                    start_y_px,
                    x_px,
                    y_px,
                    down_ms,
                    timestamp_ms,
                )
            }
            GesturePhase::Pinching {
                primary_id,
                secondary_id,
                ..
            } if pointer_id == primary_id || pointer_id == secondary_id => {
                // Cleanly end pinch session when either finger lifts.
                self.phase = GesturePhase::Idle;
                None
            }
            _ => None,
        }
    }

    fn handle_cancel(&mut self, pointer_id: u32) {
        match &self.phase {
            GesturePhase::SingleDown {
                pointer_id: pid, ..
            }
            | GesturePhase::Dragging {
                pointer_id: pid, ..
            } if *pid == pointer_id => {
                self.phase = GesturePhase::Idle;
            }
            GesturePhase::LongPressActive {
                pointer_id: pid,
                layer,
                prior_scale_bps,
                ..
            } if *pid == pointer_id => {
                self.zoom.set(*layer, *prior_scale_bps);
                self.phase = GesturePhase::Idle;
            }
            GesturePhase::Pinching {
                primary_id,
                secondary_id,
                ..
            } if *primary_id == pointer_id || *secondary_id == pointer_id => {
                self.phase = GesturePhase::Idle;
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn try_classify_swipe_up(
        &self,
        target_id: &str,
        start_x_px: i32,
        start_y_px: i32,
        end_x_px: i32,
        end_y_px: i32,
        down_ms: u64,
        up_ms: u64,
    ) -> Option<RecognizedGesture> {
        let upward_dy = i64::from(start_y_px) - i64::from(end_y_px);
        if upward_dy < i64::from(self.config.swipe_up_min_px) {
            return None;
        }
        let abs_dx = (i64::from(end_x_px) - i64::from(start_x_px)).unsigned_abs();
        let max_dx = u64::try_from(upward_dy)
            .unwrap_or(0)
            .saturating_mul(u64::from(self.config.swipe_up_max_horiz_ratio_bps))
            / (BPS_ONE as u64);
        if abs_dx > max_dx {
            return None;
        }
        let dt_ms = i64::try_from(up_ms.saturating_sub(down_ms).max(1)).unwrap_or(i64::MAX);
        let velocity_px_per_sec = upward_dy.saturating_mul(1_000) / dt_ms;
        Some(RecognizedGesture::SwipeUpCast {
            target_id: target_id.to_owned(),
            delta_y_px: i32::try_from(upward_dy).unwrap_or(i32::MAX),
            velocity_px_per_sec,
        })
    }
}
