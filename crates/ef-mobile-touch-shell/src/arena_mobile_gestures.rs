//! Mobile MTG Arena touch gesture state machines, swipe-up-to-cast arc with
//! cancel-zone hysteresis, safe-area-clamped pinch/pan battlefield camera,
//! compact collapsible LIFO stack drawer, and ergonomic thumb-reach auto-pass
//! toggle geometry.
//!
//! Strictly pure-integer, zero-Bevy, `wasm32`-clean, and deterministic.

use serde::{Deserialize, Serialize};

use crate::arena_touch_controls::{MAX_NESTED_EXPLAINER_DEPTH, compute_safe_rect};
use crate::digest::json_digest;
use crate::layout::{LayoutBreakpoint, ScreenRect, ViewportMetrics, classify_breakpoint};
use crate::phase_ring::Handedness;
use crate::trig::BPS_ONE;

/// Number of unconditional zero-escape `#[cfg(kani)]` harnesses in this module.
pub const ARENA_MOBILE_GESTURES_KANI_HARNESS_COUNT: usize = 2;

/// Minimum ergonomic touch target edge length in physical pixels (44 px floor).
pub const MIN_THUMB_TARGET_PX: u32 = 44;

/// Default long-press threshold (ms) to enter card zoom inspection.
pub const DEFAULT_INSPECT_LONG_PRESS_MS: u64 = 280;

/// Default finger drag slop (px) before a long-press is cancelled.
pub const DEFAULT_INSPECT_DRAG_SLOP_PX: u32 = 16;

/// Default minimum battlefield camera zoom (`8_000` == 0.80x).
pub const SAFE_CAM_MIN_ZOOM_BPS: u32 = 8_000;

/// Default maximum battlefield camera zoom (`24_000` == 2.40x).
pub const SAFE_CAM_MAX_ZOOM_BPS: u32 = 24_000;

/// Neutral battlefield camera zoom (`10_000` == 1.00x).
pub const SAFE_CAM_NEUTRAL_ZOOM_BPS: u32 = BPS_ONE as u32;

/// Default number of quadratic Bezier arc samples emitted for swipe-to-cast.
pub const SWIPE_ARC_SAMPLE_COUNT: usize = 9;

// ---------------------------------------------------------------------------
// 1. Long-press card zoom & nested-keyword inspection state machine
// ---------------------------------------------------------------------------

/// High-level phase of the long-press card zoom and nested-keyword inspector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileInspectState {
    /// No card inspection active.
    #[default]
    Idle,
    /// Finger held down on a card, waiting for `long_press_ms`.
    Pressing,
    /// Full zoomed card anatomy view open with zero nested keyword sheets.
    CardZoomed,
    /// Zoomed card anatomy plus `1..=MAX_NESTED_EXPLAINER_DEPTH` nested keyword sheets.
    KeywordStack,
}

/// Configuration for the long-press card zoom and nested-keyword FSM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileInspectConfig {
    /// Hold duration (ms) required to transition from `Pressing` to `CardZoomed`.
    pub long_press_ms: u64,
    /// Maximum Manhattan/Chebyshev drift (px) tolerated before cancelling a pending hold.
    pub drag_slop_px: u32,
    /// Maximum nested keyword depth (`1..=MAX_NESTED_EXPLAINER_DEPTH`).
    pub max_keyword_depth: u8,
}

impl Default for MobileInspectConfig {
    fn default() -> Self {
        Self {
            long_press_ms: DEFAULT_INSPECT_LONG_PRESS_MS,
            drag_slop_px: DEFAULT_INSPECT_DRAG_SLOP_PX,
            max_keyword_depth: MAX_NESTED_EXPLAINER_DEPTH,
        }
    }
}

/// Input events driving [`MobileInspectFsm`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobileInspectEvent {
    /// Finger touched down on `card_id`.
    PointerDown {
        card_id: u64,
        x_px: i32,
        y_px: i32,
        now_ms: u64,
    },
    /// Finger moved while pressing or inspecting.
    PointerMove { x_px: i32, y_px: i32, now_ms: u64 },
    /// Clock tick checking whether `long_press_ms` has elapsed.
    Tick { now_ms: u64 },
    /// User tapped a keyword chip while inspecting a card or nested keyword.
    OpenNestedKeyword { keyword_id: u32 },
    /// User tapped back or swiped away the top keyword card.
    PopNestedKeyword,
    /// Finger lifted.
    PointerUp,
    /// Explicit dismiss (tap backdrop or back gesture).
    Dismiss,
}

/// Output transition emitted by [`MobileInspectFsm::step`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MobileInspectTransition {
    /// No visible state change.
    None,
    /// Long-press started monitoring a card.
    PressStarted { card_id: u64 },
    /// Pending press aborted due to drag slop or early lift.
    PressCancelled,
    /// Card zoom preview opened.
    ZoomOpened { card_id: u64 },
    /// Nested keyword explainer pushed onto the stack.
    KeywordOpened { keyword_id: u32, depth: u8 },
    /// Top nested keyword explainer popped (returning to parent card or keyword).
    KeywordPopped { remaining_depth: u8 },
    /// Inspector dismissed back to `Idle`.
    Closed,
}

/// Deterministic FSM for long-press card zoom and bounded nested-keyword inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileInspectFsm {
    /// Current FSM phase.
    pub state: MobileInspectState,
    /// Currently pressed or inspected card identifier.
    pub active_card_id: Option<u64>,
    /// Press anchor X coordinate in pixels.
    pub anchor_x_px: i32,
    /// Press anchor Y coordinate in pixels.
    pub anchor_y_px: i32,
    /// Press start timestamp in milliseconds.
    pub press_start_ms: u64,
    /// Ordered stack of nested keyword IDs (`len <= max_keyword_depth`).
    pub keyword_stack: Vec<u32>,
}

impl Default for MobileInspectFsm {
    fn default() -> Self {
        Self::new()
    }
}

impl MobileInspectFsm {
    /// Initializes an idle inspection FSM.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: MobileInspectState::Idle,
            active_card_id: None,
            anchor_x_px: 0,
            anchor_y_px: 0,
            press_start_ms: 0,
            keyword_stack: Vec::new(),
        }
    }

    /// Current nested keyword depth (`0..=max_keyword_depth`).
    #[must_use]
    pub fn keyword_depth(&self) -> u8 {
        u8::try_from(self.keyword_stack.len()).unwrap_or(u8::MAX)
    }

    /// Advances the FSM deterministically by a single input event.
    pub fn step(
        &mut self,
        event: MobileInspectEvent,
        cfg: &MobileInspectConfig,
    ) -> MobileInspectTransition {
        let max_depth = usize::from(cfg.max_keyword_depth.clamp(1, MAX_NESTED_EXPLAINER_DEPTH));
        match event {
            MobileInspectEvent::PointerDown {
                card_id,
                x_px,
                y_px,
                now_ms,
            } => {
                self.state = MobileInspectState::Pressing;
                self.active_card_id = Some(card_id);
                self.anchor_x_px = x_px;
                self.anchor_y_px = y_px;
                self.press_start_ms = now_ms;
                self.keyword_stack.clear();
                MobileInspectTransition::PressStarted { card_id }
            }
            MobileInspectEvent::PointerMove { x_px, y_px, now_ms } => {
                if self.state != MobileInspectState::Pressing {
                    return MobileInspectTransition::None;
                }
                let dx = x_px.abs_diff(self.anchor_x_px);
                let dy = y_px.abs_diff(self.anchor_y_px);
                if dx.max(dy) > cfg.drag_slop_px {
                    self.reset();
                    return MobileInspectTransition::PressCancelled;
                }
                self.maybe_promote_long_press(now_ms, cfg.long_press_ms)
            }
            MobileInspectEvent::Tick { now_ms } => {
                if self.state == MobileInspectState::Pressing {
                    self.maybe_promote_long_press(now_ms, cfg.long_press_ms)
                } else {
                    MobileInspectTransition::None
                }
            }
            MobileInspectEvent::OpenNestedKeyword { keyword_id } => {
                if !matches!(
                    self.state,
                    MobileInspectState::CardZoomed | MobileInspectState::KeywordStack
                ) {
                    return MobileInspectTransition::None;
                }
                if self.keyword_stack.len() >= max_depth {
                    return MobileInspectTransition::None;
                }
                self.keyword_stack.push(keyword_id);
                self.state = MobileInspectState::KeywordStack;
                MobileInspectTransition::KeywordOpened {
                    keyword_id,
                    depth: self.keyword_depth(),
                }
            }
            MobileInspectEvent::PopNestedKeyword => {
                if self.keyword_stack.pop().is_none() {
                    if self.state == MobileInspectState::CardZoomed {
                        self.reset();
                        return MobileInspectTransition::Closed;
                    }
                    return MobileInspectTransition::None;
                }
                let remaining = self.keyword_depth();
                self.state = if remaining == 0 {
                    MobileInspectState::CardZoomed
                } else {
                    MobileInspectState::KeywordStack
                };
                MobileInspectTransition::KeywordPopped {
                    remaining_depth: remaining,
                }
            }
            MobileInspectEvent::PointerUp => {
                if self.state == MobileInspectState::Pressing {
                    self.reset();
                    MobileInspectTransition::PressCancelled
                } else {
                    MobileInspectTransition::None
                }
            }
            MobileInspectEvent::Dismiss => {
                if self.state == MobileInspectState::Idle {
                    MobileInspectTransition::None
                } else {
                    self.reset();
                    MobileInspectTransition::Closed
                }
            }
        }
    }

    fn maybe_promote_long_press(
        &mut self,
        now_ms: u64,
        long_press_ms: u64,
    ) -> MobileInspectTransition {
        if now_ms.saturating_sub(self.press_start_ms) >= long_press_ms
            && let Some(card_id) = self.active_card_id
        {
            self.state = MobileInspectState::CardZoomed;
            return MobileInspectTransition::ZoomOpened { card_id };
        }
        MobileInspectTransition::None
    }

    fn reset(&mut self) {
        self.state = MobileInspectState::Idle;
        self.active_card_id = None;
        self.keyword_stack.clear();
    }
}

// ---------------------------------------------------------------------------
// 2. Swipe-up-to-cast arc with cancel-zone hysteresis
// ---------------------------------------------------------------------------

/// Phase of a swipe-up-to-cast gesture with cancel-zone hysteresis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwipeCastArcPhase {
    /// No active swipe gesture.
    #[default]
    Idle,
    /// Pointer is above the cast threshold and releasing will commit once.
    Armed,
    /// Pointer drifted back inside the hysteresis cancel zone; releasing cancels.
    CancelZone,
    /// Cast committed exactly once (latched until `reset` / new gesture start).
    Committed,
    /// Gesture cancelled explicitly or released inside the cancel zone.
    Cancelled,
}

/// Pure-integer point on the rendered swipe-to-cast quadratic Bezier arc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwipeCastArcSample {
    /// Screen X coordinate in physical pixels.
    pub x_px: i32,
    /// Screen Y coordinate in physical pixels.
    pub y_px: i32,
    /// Curve parameter in basis points (`0..=10_000`).
    pub t_bps: u32,
}

/// Hysteresis thresholds for swipe-up-to-cast (smaller Y is higher on screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwipeCastArcConfig {
    /// Minimum upward displacement (`start_y - ptr_y`) to arm a cast.
    pub arm_distance_px: i32,
    /// Displacement at or below which an armed cast enters `CancelZone`.
    /// Always enforced `<= arm_distance_px` to preserve hysteresis separation.
    pub cancel_enter_px: i32,
    /// Displacement at or above which a `CancelZone` gesture re-arms.
    /// Always enforced `>= cancel_enter_px`.
    pub cancel_exit_px: i32,
    /// Vertical loft subtracted from the midpoint control point (px).
    pub arc_loft_px: i32,
}

impl Default for SwipeCastArcConfig {
    fn default() -> Self {
        Self {
            arm_distance_px: 120,
            cancel_enter_px: 84,
            cancel_exit_px: 112,
            arc_loft_px: 64,
        }
    }
}

impl SwipeCastArcConfig {
    /// Returns a sanitized config guaranteeing `0 <= cancel_enter <= cancel_exit <= arm_distance`.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let arm = self.arm_distance_px.clamp(16, 2_000);
        let enter = self.cancel_enter_px.clamp(0, arm);
        let exit = self.cancel_exit_px.clamp(enter, arm);
        let loft = self.arc_loft_px.clamp(0, 1_000);
        Self {
            arm_distance_px: arm,
            cancel_enter_px: enter,
            cancel_exit_px: exit,
            arc_loft_px: loft,
        }
    }
}

/// Pure-integer swipe-up-to-cast controller preventing jitter oscillation and double casts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SwipeCastArcController {
    /// Current phase of the swipe gesture.
    pub phase: SwipeCastArcPhase,
    /// Card currently attached to this swipe gesture.
    pub card_id: Option<u64>,
    /// Gesture start anchor X (px).
    pub start_x_px: i32,
    /// Gesture start anchor Y (px).
    pub start_y_px: i32,
    /// Current pointer X (px).
    pub pointer_x_px: i32,
    /// Current pointer Y (px).
    pub pointer_y_px: i32,
    /// Latch guaranteeing at most one cast emission per gesture lifecycle.
    pub cast_dispatched: bool,
    /// Total number of cast commits emitted by this controller lifecycle (`0` or `1` per swipe).
    pub commit_count: u32,
}

impl SwipeCastArcController {
    /// Initializes an idle swipe-cast controller.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            phase: SwipeCastArcPhase::Idle,
            card_id: None,
            start_x_px: 0,
            start_y_px: 0,
            pointer_x_px: 0,
            pointer_y_px: 0,
            cast_dispatched: false,
            commit_count: 0,
        }
    }

    /// Starts a new swipe gesture from `(x_px, y_px)` on `card_id`.
    pub fn begin(&mut self, card_id: u64, x_px: i32, y_px: i32) {
        self.phase = SwipeCastArcPhase::CancelZone;
        self.card_id = Some(card_id);
        self.start_x_px = x_px;
        self.start_y_px = y_px;
        self.pointer_x_px = x_px;
        self.pointer_y_px = y_px;
        self.cast_dispatched = false;
    }

    /// Updates pointer coordinates and applies cancel-zone hysteresis.
    pub fn drag(&mut self, x_px: i32, y_px: i32, cfg: SwipeCastArcConfig) {
        if self.cast_dispatched
            || matches!(
                self.phase,
                SwipeCastArcPhase::Idle
                    | SwipeCastArcPhase::Committed
                    | SwipeCastArcPhase::Cancelled
            )
        {
            return;
        }
        let c = cfg.sanitized();
        self.pointer_x_px = x_px;
        self.pointer_y_px = y_px;
        let lift = self.start_y_px.saturating_sub(y_px);
        match self.phase {
            SwipeCastArcPhase::Armed => {
                if lift <= c.cancel_enter_px {
                    self.phase = SwipeCastArcPhase::CancelZone;
                }
            }
            SwipeCastArcPhase::CancelZone => {
                if lift >= c.cancel_exit_px {
                    self.phase = SwipeCastArcPhase::Armed;
                }
            }
            SwipeCastArcPhase::Idle
            | SwipeCastArcPhase::Committed
            | SwipeCastArcPhase::Cancelled => {}
        }
    }

    /// Releases the pointer. Returns `Some(card_id)` at most once and only when `Armed`.
    pub fn release(&mut self, cfg: SwipeCastArcConfig) -> Option<u64> {
        if self.cast_dispatched {
            return None;
        }
        let c = cfg.sanitized();
        let lift = self.start_y_px.saturating_sub(self.pointer_y_px);
        if self.phase == SwipeCastArcPhase::Armed && lift > c.cancel_enter_px {
            self.phase = SwipeCastArcPhase::Committed;
            self.cast_dispatched = true;
            self.commit_count = self.commit_count.saturating_add(1);
            return self.card_id;
        }
        if matches!(
            self.phase,
            SwipeCastArcPhase::Armed | SwipeCastArcPhase::CancelZone
        ) {
            self.phase = SwipeCastArcPhase::Cancelled;
        }
        None
    }

    /// Explicitly cancels any in-flight swipe gesture without committing.
    pub fn cancel(&mut self) {
        if !self.cast_dispatched {
            self.phase = SwipeCastArcPhase::Cancelled;
        }
    }

    /// Samples a pure-integer quadratic Bezier arc from the card anchor to the pointer.
    #[must_use]
    pub fn sample_arc(&self, cfg: SwipeCastArcConfig, count: usize) -> Vec<SwipeCastArcSample> {
        let n = count.clamp(2, 32);
        let c = cfg.sanitized();
        let p0x = i64::from(self.start_x_px);
        let p0y = i64::from(self.start_y_px);
        let p2x = i64::from(self.pointer_x_px);
        let p2y = i64::from(self.pointer_y_px);
        let p1x = (p0x + p2x) / 2;
        let p1y = p0y.min(p2y).saturating_sub(i64::from(c.arc_loft_px));
        let denom = i64::try_from(n - 1).unwrap_or(1);
        let bps_one = i64::from(BPS_ONE);
        let denom_bps = bps_one * bps_one;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let idx = i64::try_from(i).unwrap_or(0);
            let t = (idx * bps_one) / denom;
            let inv = bps_one - t;
            let w0 = inv * inv;
            let w1 = 2 * inv * t;
            let w2 = t * t;
            let x = (w0 * p0x + w1 * p1x + w2 * p2x) / denom_bps;
            let y = (w0 * p0y + w1 * p1y + w2 * p2y) / denom_bps;
            out.push(SwipeCastArcSample {
                x_px: i32::try_from(x.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0),
                y_px: i32::try_from(y.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0),
                t_bps: u32::try_from(t.clamp(0, bps_one)).unwrap_or(0),
            });
        }
        out
    }
}

// ---------------------------------------------------------------------------
// 3. Bounded pinch/pan battlefield camera clamped to safe area insets
// ---------------------------------------------------------------------------

/// Pan bounds derived purely from the viewport safe rectangle and active zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeAreaCameraBounds {
    /// Hardware-safe viewport rectangle.
    pub safe_rect: ScreenRect,
    /// Minimum allowed zoom in basis points.
    pub min_zoom_bps: u32,
    /// Maximum allowed zoom in basis points.
    pub max_zoom_bps: u32,
    /// Symmetric horizontal pan bound in physical pixels (`>= 0`).
    pub max_pan_x_px: i32,
    /// Symmetric vertical pan bound in physical pixels (`>= 0`).
    pub max_pan_y_px: i32,
}

/// Computes pure-integer safe-area camera pan limits for a given viewport and zoom.
#[must_use]
pub fn compute_safe_area_camera_bounds(
    viewport: ViewportMetrics,
    zoom_bps: u32,
    min_zoom_bps: u32,
    max_zoom_bps: u32,
) -> SafeAreaCameraBounds {
    let min_z = min_zoom_bps.clamp(1_000, 100_000);
    let max_z = max_zoom_bps.max(min_z).clamp(min_z, 100_000);
    let clamped_z = zoom_bps.clamp(min_z, max_z);
    let safe_rect = compute_safe_rect(viewport);
    let extra_bps = i64::from(clamped_z.saturating_sub(SAFE_CAM_NEUTRAL_ZOOM_BPS));
    let bps_one = i64::from(BPS_ONE);
    // When zoomed in past 1.0x, allow panning up to half the expanded safe-area dimension.
    let pan_x_i64 = (i64::from(safe_rect.width_px) * extra_bps) / (2 * bps_one);
    let pan_y_i64 = (i64::from(safe_rect.height_px) * extra_bps) / (2 * bps_one);
    let max_pan_x_px = i32::try_from(pan_x_i64.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
    let max_pan_y_px = i32::try_from(pan_y_i64.clamp(0, i64::from(i32::MAX))).unwrap_or(0);
    SafeAreaCameraBounds {
        safe_rect,
        min_zoom_bps: min_z,
        max_zoom_bps: max_z,
        max_pan_x_px,
        max_pan_y_px,
    }
}

/// Battlefield camera storing zoom/pan strictly clamped to safe-area inset bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeAreaBattlefieldCamera {
    /// Current zoom scale in basis points.
    pub zoom_bps: u32,
    /// Minimum zoom scale in basis points.
    pub min_zoom_bps: u32,
    /// Maximum zoom scale in basis points.
    pub max_zoom_bps: u32,
    /// Current horizontal pan offset in physical pixels.
    pub pan_x_px: i32,
    /// Current vertical pan offset in physical pixels.
    pub pan_y_px: i32,
}

impl Default for SafeAreaBattlefieldCamera {
    fn default() -> Self {
        Self {
            zoom_bps: SAFE_CAM_NEUTRAL_ZOOM_BPS,
            min_zoom_bps: SAFE_CAM_MIN_ZOOM_BPS,
            max_zoom_bps: SAFE_CAM_MAX_ZOOM_BPS,
            pan_x_px: 0,
            pan_y_px: 0,
        }
    }
}

impl SafeAreaBattlefieldCamera {
    /// Applies a pinch magnification ratio (BPS, `10_000` == 1.0x) and pan delta,
    /// strictly clamping both zoom and pan inside `viewport`'s safe-area bounds.
    pub fn apply_pinch_and_pan(
        &mut self,
        viewport: ViewportMetrics,
        pinch_ratio_bps: u32,
        pan_dx_px: i32,
        pan_dy_px: i32,
    ) -> SafeAreaCameraBounds {
        let min_z = self.min_zoom_bps.clamp(1_000, 100_000);
        let max_z = self.max_zoom_bps.max(min_z).clamp(min_z, 100_000);
        self.min_zoom_bps = min_z;
        self.max_zoom_bps = max_z;
        let scaled = u128::from(self.zoom_bps).saturating_mul(u128::from(pinch_ratio_bps))
            / u128::from(BPS_ONE as u32);
        let next_zoom =
            u32::try_from(scaled.clamp(u128::from(min_z), u128::from(max_z))).unwrap_or(max_z);
        self.zoom_bps = next_zoom;
        let bounds = compute_safe_area_camera_bounds(viewport, next_zoom, min_z, max_z);
        self.pan_x_px = self
            .pan_x_px
            .saturating_add(pan_dx_px)
            .clamp(-bounds.max_pan_x_px, bounds.max_pan_x_px);
        self.pan_y_px = self
            .pan_y_px
            .saturating_add(pan_dy_px)
            .clamp(-bounds.max_pan_y_px, bounds.max_pan_y_px);
        bounds
    }

    /// Resets zoom to neutral `1.0x` and pan to `(0, 0)`.
    pub fn reset(&mut self) {
        self.zoom_bps = SAFE_CAM_NEUTRAL_ZOOM_BPS.clamp(self.min_zoom_bps, self.max_zoom_bps);
        self.pan_x_px = 0;
        self.pan_y_px = 0;
    }
}

// ---------------------------------------------------------------------------
// 4. Compact collapsible LIFO stack drawer
// ---------------------------------------------------------------------------

/// Expansion detent for the compact collapsible LIFO stack drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackDrawerDetent {
    /// Collapsed to a compact count badge so the battlefield stays clear.
    #[default]
    Collapsed,
    /// Shows the top-of-stack item preview plus total remaining count badge.
    Peek,
    /// Expanded scrollable LIFO list anchored inside safe-area bounds.
    Expanded,
}

/// Summary row for a single spell or ability on the LIFO stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackDrawerEntry {
    /// Unique stack object identifier.
    pub object_id: u64,
    /// Short display label.
    pub label: String,
    /// Whether this object is a triggered ability (`true`) or spell (`false`).
    pub is_trigger: bool,
}

/// Computed safe-area-bounded layout for the collapsible LIFO stack drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompactStackDrawerLayout {
    /// Safe viewport rectangle.
    pub safe_rect: ScreenRect,
    /// Drawer container rect strictly inside `safe_rect`.
    pub drawer_rect: ScreenRect,
    /// Ordered visible entry slots in LIFO order (index 0 = top of stack).
    pub visible_slot_rects: Vec<ScreenRect>,
    /// Number of stack objects hidden beyond the visible slice.
    pub overflow_count: usize,
    /// Active detent after clamping to empty/non-empty stack rules.
    pub detent: StackDrawerDetent,
}

/// State container for the compact collapsible LIFO stack drawer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CompactStackDrawerState {
    /// Active expansion detent.
    pub detent: StackDrawerDetent,
    /// Entries stored bottom-to-top internally (`last()` resolves first).
    pub entries: Vec<StackDrawerEntry>,
}

impl CompactStackDrawerState {
    /// Initializes an empty collapsed stack drawer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            detent: StackDrawerDetent::Collapsed,
            entries: Vec::new(),
        }
    }

    /// Pushes a spell or ability onto the top of the LIFO stack.
    pub fn push(&mut self, entry: StackDrawerEntry) {
        self.entries.push(entry);
    }

    /// Pops the top-of-stack entry (resolving last-in, first-out).
    pub fn pop_top(&mut self) -> Option<StackDrawerEntry> {
        let out = self.entries.pop();
        if self.entries.is_empty() {
            self.detent = StackDrawerDetent::Collapsed;
        }
        out
    }

    /// Returns entries ordered strictly top-of-stack first (LIFO).
    #[must_use]
    pub fn lifo_view(&self) -> Vec<&StackDrawerEntry> {
        self.entries.iter().rev().collect()
    }

    /// Toggles between `Collapsed -> Peek -> Expanded -> Collapsed`.
    pub fn cycle_detent(&mut self) {
        if self.entries.is_empty() {
            self.detent = StackDrawerDetent::Collapsed;
            return;
        }
        self.detent = match self.detent {
            StackDrawerDetent::Collapsed => StackDrawerDetent::Peek,
            StackDrawerDetent::Peek => StackDrawerDetent::Expanded,
            StackDrawerDetent::Expanded => StackDrawerDetent::Collapsed,
        };
    }
}

/// Computes pure-integer safe-area layout for [`CompactStackDrawerState`].
#[must_use]
pub fn compute_compact_stack_drawer_layout(
    viewport: ViewportMetrics,
    handedness: Handedness,
    state: &CompactStackDrawerState,
) -> CompactStackDrawerLayout {
    let safe_rect = compute_safe_rect(viewport);
    let bp = classify_breakpoint(viewport);
    let detent = if state.entries.is_empty() {
        StackDrawerDetent::Collapsed
    } else {
        state.detent
    };
    let margin = 10_u32
        .min(safe_rect.width_px / 8)
        .min(safe_rect.height_px / 8);
    let avail_w = safe_rect.width_px.saturating_sub(margin.saturating_mul(2));
    let avail_h = safe_rect.height_px.saturating_sub(margin.saturating_mul(2));
    let drawer_w = match detent {
        StackDrawerDetent::Collapsed => 64.min(avail_w),
        StackDrawerDetent::Peek => match bp {
            LayoutBreakpoint::PhonePortrait => {
                (avail_w * 58 / 100).clamp(120.min(avail_w), avail_w)
            }
            LayoutBreakpoint::PhoneLandscape
            | LayoutBreakpoint::Tablet
            | LayoutBreakpoint::FoldableUnfolded => {
                (avail_w * 34 / 100).clamp(140.min(avail_w), avail_w)
            }
        },
        StackDrawerDetent::Expanded => match bp {
            LayoutBreakpoint::PhonePortrait => {
                (avail_w * 72 / 100).clamp(160.min(avail_w), avail_w)
            }
            LayoutBreakpoint::PhoneLandscape
            | LayoutBreakpoint::Tablet
            | LayoutBreakpoint::FoldableUnfolded => {
                (avail_w * 40 / 100).clamp(180.min(avail_w), avail_w)
            }
        },
    };
    let row_h = 40_u32.min(avail_h.max(1));
    let row_gap = 6_u32;
    let max_rows = match detent {
        StackDrawerDetent::Collapsed => 0,
        StackDrawerDetent::Peek => 1,
        StackDrawerDetent::Expanded => 5,
    };
    let visible_count = state.entries.len().min(max_rows);
    let drawer_h = match detent {
        StackDrawerDetent::Collapsed => 48.min(avail_h),
        StackDrawerDetent::Peek => 56.min(avail_h),
        StackDrawerDetent::Expanded => {
            let rows_u32 = u32::try_from(visible_count.max(1)).unwrap_or(1);
            rows_u32
                .saturating_mul(row_h)
                .saturating_add(rows_u32.saturating_sub(1).saturating_mul(row_gap))
                .saturating_add(16)
                .min(avail_h)
        }
    };
    // Place on the opposite side of the dominant thumb to avoid blocking auto-pass.
    let drawer_x = match handedness {
        Handedness::RightHanded => safe_rect
            .x_px
            .saturating_add(i32::try_from(margin).unwrap_or(0)),
        Handedness::LeftHanded => safe_rect
            .right_px()
            .saturating_sub(i32::try_from(margin.saturating_add(drawer_w)).unwrap_or(0)),
    };
    let drawer_y = safe_rect
        .y_px
        .saturating_add(i32::try_from(margin).unwrap_or(0));
    let drawer_rect = ScreenRect {
        x_px: drawer_x,
        y_px: drawer_y,
        width_px: drawer_w,
        height_px: drawer_h,
    };

    let mut visible_slot_rects = Vec::with_capacity(visible_count);
    let inner_pad = 6_u32.min(drawer_w / 6).min(drawer_h / 6);
    let slot_w = drawer_w.saturating_sub(inner_pad.saturating_mul(2));
    let mut cur_y = drawer_rect
        .y_px
        .saturating_add(i32::try_from(inner_pad).unwrap_or(0));
    for _ in 0..visible_count {
        let remaining_h = drawer_rect.bottom_px().saturating_sub(cur_y);
        if remaining_h <= 0 {
            break;
        }
        let clamped_h = row_h.min(u32::try_from(remaining_h).unwrap_or(0));
        if clamped_h == 0 {
            break;
        }
        visible_slot_rects.push(ScreenRect {
            x_px: drawer_rect
                .x_px
                .saturating_add(i32::try_from(inner_pad).unwrap_or(0)),
            y_px: cur_y,
            width_px: slot_w,
            height_px: clamped_h,
        });
        cur_y = cur_y.saturating_add(i32::try_from(clamped_h.saturating_add(row_gap)).unwrap_or(0));
    }
    let overflow_count = state.entries.len().saturating_sub(visible_slot_rects.len());
    CompactStackDrawerLayout {
        safe_rect,
        drawer_rect,
        visible_slot_rects,
        overflow_count,
        detent,
    }
}

// ---------------------------------------------------------------------------
// 5. Thumb-reach auto-pass toggle geometry
// ---------------------------------------------------------------------------

/// Ergonomic corner anchor for the one-thumb auto-pass toggle button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThumbReachZone {
    /// Bottom-right safe corner (default for right-handed players).
    BottomRight,
    /// Bottom-left safe corner (default for left-handed players).
    BottomLeft,
}

/// Pure-integer safe-area geometry for the thumb-reach auto-pass toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbAutoPassGeometry {
    /// Classified device breakpoint.
    pub breakpoint: LayoutBreakpoint,
    /// Selected ergonomic reach corner.
    pub reach_zone: ThumbReachZone,
    /// Safe viewport rectangle.
    pub safe_rect: ScreenRect,
    /// Outer tap target rectangle (clamped to `safe_rect`).
    pub button_rect: ScreenRect,
    /// Guaranteed minimum tap target side used before tiny-viewport clamping.
    pub ergonomic_min_px: u32,
}

impl ThumbAutoPassGeometry {
    /// Hit-tests a touch point against the auto-pass toggle target.
    #[must_use]
    pub fn hit_test(self, x_px: i32, y_px: i32) -> bool {
        self.button_rect.contains(x_px, y_px)
    }
}

/// Computes thumb-reach auto-pass toggle geometry for portrait/landscape phones and tablets.
#[must_use]
pub fn compute_thumb_auto_pass_geometry(
    viewport: ViewportMetrics,
    handedness: Handedness,
) -> ThumbAutoPassGeometry {
    let safe_rect = compute_safe_rect(viewport);
    let breakpoint = classify_breakpoint(viewport);
    let reach_zone = match handedness {
        Handedness::RightHanded => ThumbReachZone::BottomRight,
        Handedness::LeftHanded => ThumbReachZone::BottomLeft,
    };
    let (target_w, target_h) = match breakpoint {
        LayoutBreakpoint::PhonePortrait => (124, 56),
        LayoutBreakpoint::PhoneLandscape => (116, 52),
        LayoutBreakpoint::Tablet | LayoutBreakpoint::FoldableUnfolded => (148, 60),
    };
    let margin = 12_u32
        .min(safe_rect.width_px / 8)
        .min(safe_rect.height_px / 8);
    let avail_w = safe_rect.width_px.saturating_sub(margin.saturating_mul(2));
    let avail_h = safe_rect.height_px.saturating_sub(margin.saturating_mul(2));
    let width_px = target_w.max(MIN_THUMB_TARGET_PX).min(avail_w);
    let height_px = target_h.max(MIN_THUMB_TARGET_PX).min(avail_h);
    let x_px = match reach_zone {
        ThumbReachZone::BottomRight => safe_rect
            .right_px()
            .saturating_sub(i32::try_from(margin.saturating_add(width_px)).unwrap_or(0)),
        ThumbReachZone::BottomLeft => safe_rect
            .x_px
            .saturating_add(i32::try_from(margin).unwrap_or(0)),
    };
    let y_px = safe_rect
        .bottom_px()
        .saturating_sub(i32::try_from(margin.saturating_add(height_px)).unwrap_or(0));
    ThumbAutoPassGeometry {
        breakpoint,
        reach_zone,
        safe_rect,
        button_rect: ScreenRect {
            x_px,
            y_px,
            width_px,
            height_px,
        },
        ergonomic_min_px: MIN_THUMB_TARGET_PX,
    }
}

/// Snapshot combining all five mobile gesture subsystems for deterministic hashing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaMobileGesturesSnapshot {
    /// Card zoom / nested-keyword inspection state.
    pub inspect: MobileInspectFsm,
    /// Swipe-to-cast arc controller state.
    pub swipe_cast: SwipeCastArcController,
    /// Safe-area-bounded battlefield camera.
    pub camera: SafeAreaBattlefieldCamera,
    /// Collapsible LIFO stack drawer state.
    pub stack_drawer: CompactStackDrawerState,
    /// Computed thumb-reach auto-pass toggle geometry.
    pub auto_pass_geom: ThumbAutoPassGeometry,
}

/// Computes a deterministic 16-hex-char FNV-1a 64-bit digest over the combined snapshot.
#[must_use]
pub fn arena_mobile_gestures_digest(snapshot: &ArenaMobileGesturesSnapshot) -> String {
    json_digest(snapshot)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;
    use crate::layout::SafeAreaInsets;

    /// Zero-escape proof: safe-area camera zoom and pan remain strictly bounded for all inputs.
    #[kani::proof]
    fn proof_safe_area_camera_zoom_and_pan_always_bounded() {
        let w: u32 = kani::any();
        let h: u32 = kani::any();
        let top: u32 = kani::any();
        let bottom: u32 = kani::any();
        let left: u32 = kani::any();
        let right: u32 = kani::any();
        let ratio_bps: u32 = kani::any();
        let dx: i32 = kani::any();
        let dy: i32 = kani::any();
        let viewport = ViewportMetrics {
            width_px: w,
            height_px: h,
            dpi_scale_bps: 20_000,
            hinge_width_px: 0,
            insets: SafeAreaInsets {
                top_px: top,
                right_px: right,
                bottom_px: bottom,
                left_px: left,
            },
        };
        let mut cam = SafeAreaBattlefieldCamera::default();
        let bounds = cam.apply_pinch_and_pan(viewport, ratio_bps, dx, dy);
        assert!(cam.zoom_bps >= bounds.min_zoom_bps);
        assert!(cam.zoom_bps <= bounds.max_zoom_bps);
        assert!(cam.pan_x_px >= -bounds.max_pan_x_px);
        assert!(cam.pan_x_px <= bounds.max_pan_x_px);
        assert!(cam.pan_y_px >= -bounds.max_pan_y_px);
        assert!(cam.pan_y_px <= bounds.max_pan_y_px);
    }

    /// Zero-escape proof: swipe-cast cancel hysteresis never double-fires a cast.
    #[kani::proof]
    fn proof_swipe_cast_cancel_hysteresis_never_double_fires() {
        let card_id: u64 = kani::any();
        let sx: i32 = kani::any();
        let sy: i32 = kani::any();
        let mx1: i32 = kani::any();
        let my1: i32 = kani::any();
        let mx2: i32 = kani::any();
        let my2: i32 = kani::any();
        let arm: i32 = kani::any();
        let enter: i32 = kani::any();
        let exit: i32 = kani::any();
        let cfg = SwipeCastArcConfig {
            arm_distance_px: arm,
            cancel_enter_px: enter,
            cancel_exit_px: exit,
            arc_loft_px: 64,
        };
        let mut ctrl = SwipeCastArcController::new();
        ctrl.begin(card_id, sx, sy);
        ctrl.drag(mx1, my1, cfg);
        ctrl.drag(mx2, my2, cfg);
        let first = ctrl.release(cfg);
        let second = ctrl.release(cfg);
        assert!(second.is_none());
        if first.is_some() {
            assert!(ctrl.cast_dispatched);
            assert_eq!(ctrl.commit_count, 1);
            assert_eq!(ctrl.phase, SwipeCastArcPhase::Committed);
        } else {
            assert_eq!(ctrl.commit_count, 0);
        }
    }
}
