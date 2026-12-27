//! Mobile MTG Arena touch controls, card-explainer drawer, auto-pass thumb ring,
//! swipe-to-cast / drag-to-target deadzone FSM, and 4 GB SoC adaptive thermal/VRAM profile.
//!
//! All geometry and pacing math is strictly pure integer and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::frame_pacer::{FramePacerMode, PowerInput, ThermalState};
use crate::layout::{LayoutBreakpoint, SafeAreaInsets, ScreenRect, ViewportMetrics};
use crate::phase_ring::{Handedness, PhaseRingHit, PhaseRingLayout};
use crate::trig::BPS_ONE;

/// Minimum pinch/inspection zoom inside the card-anatomy explainer drawer (1.0x).
pub const MIN_DRAWER_ZOOM_BPS: u32 = BPS_ONE as u32;

/// Maximum pinch/inspection zoom inside the card-anatomy explainer drawer (2.5x).
pub const MAX_DRAWER_ZOOM_BPS: u32 = 25_000;

/// Maximum nested mechanics-explainer card depth shown inside the drawer stack.
pub const MAX_NESTED_EXPLAINER_DEPTH: u8 = 3;

/// Hard VRAM ceiling (MiB) for the 4 GB Mobile SoC adaptive budget profile.
pub const MOBILE_4GB_MAX_VRAM_MIB: u32 = 1_848;

/// VRAM ceiling (MiB) enforced when throttling under `Serious` thermal or low battery.
pub const MOBILE_4GB_THROTTLED_VRAM_MIB: u32 = 1_280;

/// VRAM floor (MiB) enforced under `Critical` thermal pressure.
pub const MOBILE_4GB_CRITICAL_VRAM_MIB: u32 = 992;

/// Default tactile long-press duration (ms) to toggle `HoldFullControl` on the ActionHub.
pub const DEFAULT_FULL_CONTROL_LONG_PRESS_MS: u64 = 350;

/// Vertical expansion state for the responsive card-anatomy & mechanics-explainer drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplainerDrawerState {
    /// Drawer is dismissed; full battlefield/stack viewport is unobstructed.
    #[default]
    Closed,
    /// Compact preview showing card title, mana cost, and top keyword badge.
    Peek,
    /// Mid-height split showing full card anatomy plus primary mechanic chip.
    Half,
    /// Expanded view showing full zoomed card anatomy and nested mechanics stack.
    Expanded,
}

impl ExplainerDrawerState {
    /// Size fraction in basis points (`0..=10_000`) of the safe axis occupied by this state.
    #[must_use]
    pub const fn extent_bps(self, portrait: bool) -> u32 {
        if portrait {
            match self {
                Self::Closed => 0,
                Self::Peek => 2_200,
                Self::Half => 5_200,
                Self::Expanded => 8_600,
            }
        } else {
            match self {
                Self::Closed => 0,
                Self::Peek => 3_000,
                Self::Half => 4_400,
                Self::Expanded => 5_800,
            }
        }
    }

    /// Steps one tier toward `Expanded`.
    #[must_use]
    pub const fn expand_one(self) -> Self {
        match self {
            Self::Closed => Self::Peek,
            Self::Peek => Self::Half,
            Self::Half | Self::Expanded => Self::Expanded,
        }
    }

    /// Steps one tier toward `Closed`.
    #[must_use]
    pub const fn collapse_one(self) -> Self {
        match self {
            Self::Expanded => Self::Half,
            Self::Half => Self::Peek,
            Self::Peek | Self::Closed => Self::Closed,
        }
    }
}

/// Pure-integer responsive layout for the card-anatomy and nested mechanics-explainer drawer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainerDrawerLayout {
    /// Whether this layout uses bottom-sheet (portrait) or side-sheet (landscape) anchoring.
    pub is_portrait: bool,
    /// Active vertical/horizontal drawer detent.
    pub state: ExplainerDrawerState,
    /// Safe viewport rectangle inside all hardware insets.
    pub safe_rect: ScreenRect,
    /// Outer sheet bounds strictly contained inside `safe_rect`.
    pub drawer_rect: ScreenRect,
    /// Slot reserved for the zoomed card-anatomy preview.
    pub card_anatomy_rect: ScreenRect,
    /// Stacked rects for nested mechanics-explainer cards (bounded by `MAX_NESTED_EXPLAINER_DEPTH`).
    pub nested_explainer_rects: Vec<ScreenRect>,
    /// Clamped card-anatomy magnification in basis points (`10_000..=25_000`).
    pub zoom_bps: u32,
}

/// Computes the safe-area-clamped card-anatomy rectangle for any viewport and inset tuple.
///
/// This pure integer helper guarantees `drawer_rect` never escapes `safe_rect`, even on
/// zero-sized or heavily inset mobile displays.
#[must_use]
pub fn compute_safe_rect(viewport: ViewportMetrics) -> ScreenRect {
    let insets: SafeAreaInsets = viewport
        .insets
        .clamped_to(viewport.width_px, viewport.height_px);
    let safe_w = viewport
        .width_px
        .saturating_sub(insets.left_px)
        .saturating_sub(insets.right_px);
    let safe_h = viewport
        .height_px
        .saturating_sub(insets.top_px)
        .saturating_sub(insets.bottom_px);
    ScreenRect {
        x_px: i32::try_from(insets.left_px).unwrap_or(i32::MAX),
        y_px: i32::try_from(insets.top_px).unwrap_or(i32::MAX),
        width_px: safe_w,
        height_px: safe_h,
    }
}

/// Computes a pure-integer responsive layout for the card-anatomy and nested mechanics drawer.
///
/// - Portrait (`height_px >= width_px`): bottom-anchored sheet spanning full safe width.
/// - Landscape (`width_px > height_px`): right-anchored drawer preserving playable battlefield area.
#[must_use]
pub fn compute_explainer_drawer_layout(
    viewport: ViewportMetrics,
    state: ExplainerDrawerState,
    raw_zoom_bps: u32,
    requested_nested_count: u8,
) -> ExplainerDrawerLayout {
    let safe_rect = compute_safe_rect(viewport);
    let is_portrait = safe_rect.height_px >= safe_rect.width_px;
    let zoom_bps = raw_zoom_bps.clamp(MIN_DRAWER_ZOOM_BPS, MAX_DRAWER_ZOOM_BPS);
    let clamped_nested = requested_nested_count.min(MAX_NESTED_EXPLAINER_DEPTH);

    if state == ExplainerDrawerState::Closed || safe_rect.width_px == 0 || safe_rect.height_px == 0
    {
        let zero_rect = ScreenRect {
            x_px: safe_rect.x_px,
            y_px: safe_rect.bottom_px(),
            width_px: 0,
            height_px: 0,
        };
        return ExplainerDrawerLayout {
            is_portrait,
            state: if safe_rect.width_px == 0 || safe_rect.height_px == 0 {
                ExplainerDrawerState::Closed
            } else {
                state
            },
            safe_rect,
            drawer_rect: zero_rect,
            card_anatomy_rect: zero_rect,
            nested_explainer_rects: Vec::new(),
            zoom_bps,
        };
    }

    let extent_bps = u64::from(state.extent_bps(is_portrait));
    let drawer_rect = if is_portrait {
        let height_px = scale_bps(safe_rect.height_px, extent_bps).min(safe_rect.height_px);
        let top_offset = safe_rect.height_px.saturating_sub(height_px);
        ScreenRect {
            x_px: safe_rect.x_px,
            y_px: safe_rect
                .y_px
                .saturating_add(i32::try_from(top_offset).unwrap_or(i32::MAX)),
            width_px: safe_rect.width_px,
            height_px,
        }
    } else {
        let width_px = scale_bps(safe_rect.width_px, extent_bps).min(safe_rect.width_px);
        let left_offset = safe_rect.width_px.saturating_sub(width_px);
        ScreenRect {
            x_px: safe_rect
                .x_px
                .saturating_add(i32::try_from(left_offset).unwrap_or(i32::MAX)),
            y_px: safe_rect.y_px,
            width_px,
            height_px: safe_rect.height_px,
        }
    };

    let padding = (drawer_rect.width_px.min(drawer_rect.height_px) / 28).min(24);
    let inner_x = drawer_rect
        .x_px
        .saturating_add(i32::try_from(padding).unwrap_or(0));
    let inner_y = drawer_rect
        .y_px
        .saturating_add(i32::try_from(padding).unwrap_or(0));
    let inner_w = drawer_rect
        .width_px
        .saturating_sub(padding.saturating_mul(2));
    let inner_h = drawer_rect
        .height_px
        .saturating_sub(padding.saturating_mul(2));

    let anatomy_h = if clamped_nested == 0 {
        inner_h
    } else {
        scale_bps(inner_h, 5_600).min(inner_h)
    };
    let card_anatomy_rect = ScreenRect {
        x_px: inner_x,
        y_px: inner_y,
        width_px: inner_w,
        height_px: anatomy_h,
    };

    let mut nested_explainer_rects = Vec::with_capacity(usize::from(clamped_nested));
    if clamped_nested > 0 {
        let gap = (padding / 2).min(10);
        let avail_y_start = inner_y.saturating_add(i32::try_from(anatomy_h).unwrap_or(0));
        let remaining_h = inner_h.saturating_sub(anatomy_h);
        let total_gaps = gap.saturating_mul(u32::from(clamped_nested));
        let slot_space = remaining_h.saturating_sub(total_gaps);
        let slot_h = slot_space / u32::from(clamped_nested);
        let mut cursor_y = avail_y_start;
        for _ in 0..clamped_nested {
            cursor_y = cursor_y.saturating_add(i32::try_from(gap).unwrap_or(0));
            nested_explainer_rects.push(ScreenRect {
                x_px: inner_x,
                y_px: cursor_y,
                width_px: inner_w,
                height_px: slot_h,
            });
            cursor_y = cursor_y.saturating_add(i32::try_from(slot_h).unwrap_or(0));
        }
    }

    ExplainerDrawerLayout {
        is_portrait,
        state,
        safe_rect,
        drawer_rect,
        card_anatomy_rect,
        nested_explainer_rects,
        zoom_bps,
    }
}

/// Touch input events controlling the card-anatomy and mechanics-explainer drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplainerDrawerInput {
    /// Long-press on a card opens the drawer at `Half` height with its nested explainer count.
    LongPressCard { card_id: u64, nested_count: u8 },
    /// Two-finger pinch updates card-anatomy zoom inside `10_000..=25_000` bps.
    PinchZoom { scale_bps: u32 },
    /// Vertical drag expands (negative `delta_y_px`) or collapses (positive `delta_y_px`).
    VerticalDrag { delta_y_px: i32 },
    /// Taps the back control or dismisses the drawer completely.
    Dismiss,
}

/// Stateful controller managing the mobile card-anatomy bottom sheet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExplainerDrawerController {
    /// Current sheet detent.
    pub state: ExplainerDrawerState,
    /// Card currently inspected, if any.
    pub active_card_id: Option<u64>,
    /// Number of nested explainer cards currently shown (`0..=MAX_NESTED_EXPLAINER_DEPTH`).
    pub nested_count: u8,
    /// Current card-anatomy magnification (`MIN_DRAWER_ZOOM_BPS..=MAX_DRAWER_ZOOM_BPS`).
    pub zoom_bps: u32,
    /// Minimum vertical drag displacement (px) needed to shift between sheet detents.
    pub drag_detent_threshold_px: i32,
}

impl Default for ExplainerDrawerController {
    fn default() -> Self {
        Self {
            state: ExplainerDrawerState::Closed,
            active_card_id: None,
            nested_count: 0,
            zoom_bps: MIN_DRAWER_ZOOM_BPS,
            drag_detent_threshold_px: 48,
        }
    }
}

impl ExplainerDrawerController {
    /// Processes one drawer input event deterministically.
    pub fn apply(&mut self, input: ExplainerDrawerInput) {
        match input {
            ExplainerDrawerInput::LongPressCard {
                card_id,
                nested_count,
            } => {
                self.active_card_id = Some(card_id);
                self.nested_count = nested_count.min(MAX_NESTED_EXPLAINER_DEPTH);
                self.state = ExplainerDrawerState::Half;
                self.zoom_bps = MIN_DRAWER_ZOOM_BPS;
            }
            ExplainerDrawerInput::PinchZoom { scale_bps } => {
                if self.state != ExplainerDrawerState::Closed {
                    self.zoom_bps = scale_bps.clamp(MIN_DRAWER_ZOOM_BPS, MAX_DRAWER_ZOOM_BPS);
                    if self.zoom_bps >= 15_000 {
                        self.state = ExplainerDrawerState::Expanded;
                    }
                }
            }
            ExplainerDrawerInput::VerticalDrag { delta_y_px } => {
                if self.state == ExplainerDrawerState::Closed {
                    return;
                }
                if delta_y_px <= -self.drag_detent_threshold_px {
                    self.state = self.state.expand_one();
                } else if delta_y_px >= self.drag_detent_threshold_px {
                    self.state = self.state.collapse_one();
                    if self.state == ExplainerDrawerState::Closed {
                        self.active_card_id = None;
                        self.nested_count = 0;
                        self.zoom_bps = MIN_DRAWER_ZOOM_BPS;
                    }
                }
            }
            ExplainerDrawerInput::Dismiss => {
                self.state = ExplainerDrawerState::Closed;
                self.active_card_id = None;
                self.nested_count = 0;
                self.zoom_bps = MIN_DRAWER_ZOOM_BPS;
            }
        }
    }
}

/// Mobile tactile auto-pass policy mirroring `ef-commander-lobby`'s `AutoPassPolicy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TouchAutoPassMode {
    /// Arena default: auto-pass strictly when the seat has zero legal plays.
    #[default]
    SmartAutoPassNoLegalMoves,
    /// Yield priority until end of turn (interrupted by new stack items).
    YieldUntilEndOfTurn,
    /// Hold every priority window explicitly.
    HoldFullControl,
}

impl TouchAutoPassMode {
    /// Pure-ASCII tactile pill label.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::SmartAutoPassNoLegalMoves => "SMART PASS",
            Self::YieldUntilEndOfTurn => "YIELD TURN",
            Self::HoldFullControl => "FULL CTRL",
        }
    }

    /// Suggested haptic pulse duration (ms) when toggling into this mode.
    #[must_use]
    pub const fn haptic_pulse_ms(self) -> u16 {
        match self {
            Self::SmartAutoPassNoLegalMoves => 12,
            Self::YieldUntilEndOfTurn => 24,
            Self::HoldFullControl => 40,
        }
    }

    /// Canonical order of pills placed beside the bottom thumb phase ring.
    pub const ALL: [Self; 3] = [
        Self::SmartAutoPassNoLegalMoves,
        Self::YieldUntilEndOfTurn,
        Self::HoldFullControl,
    ];
}

/// Tactile auto-pass toggle pill positioned adjacent to the one-thumb bottom Phase Ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPassTogglePill {
    /// Policy mode activated when this pill is tapped.
    pub mode: TouchAutoPassMode,
    /// Hit rectangle strictly inside the viewport safe area.
    pub rect: ScreenRect,
    /// Whether this mode is currently selected.
    pub active: bool,
    /// Haptic feedback pulse length (ms) on activation.
    pub haptic_pulse_ms: u16,
}

/// Result of hit-testing the combined bottom Phase Ring and auto-pass toggle strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArenaThumbRingHit {
    /// Hit landed on the radial turn-phase ring or central ActionHub.
    PhaseRing(PhaseRingHit),
    /// Hit landed on one of the three tactile auto-pass toggle pills.
    AutoPassToggle(TouchAutoPassMode),
}

/// Combined one-thumb bottom Phase Ring paired with tactile auto-pass toggle pills.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaThumbRingLayout {
    /// Underlying radial turn-phase ring layout reused from `phase_ring.rs`.
    pub phase_ring: PhaseRingLayout,
    /// Active auto-pass mode highlighted in the toggle strip.
    pub active_mode: TouchAutoPassMode,
    /// Three tactile pills placed on the ergonomic thumb edge.
    pub toggle_pills: [AutoPassTogglePill; 3],
}

impl ArenaThumbRingLayout {
    /// Builds the combined layout inside `viewport`'s safe rectangle for the given `handedness`.
    #[must_use]
    pub fn build(
        viewport: ViewportMetrics,
        phase_ring: PhaseRingLayout,
        active_mode: TouchAutoPassMode,
    ) -> Self {
        let safe = compute_safe_rect(viewport);
        let pill_h = (safe.height_px / 18).clamp(36, 68).min(safe.height_px / 3);
        let pill_w = (safe.width_px / 4).clamp(84, 180).min(safe.width_px);
        let gap = (pill_h / 5).clamp(4, 12);
        let stack_h = pill_h
            .saturating_mul(3)
            .saturating_add(gap.saturating_mul(2));
        let top_y = safe
            .bottom_px()
            .saturating_sub(i32::try_from(stack_h).unwrap_or(i32::MAX))
            .max(safe.y_px);

        let pill_x = match phase_ring.handedness {
            Handedness::RightHanded => safe.x_px,
            Handedness::LeftHanded => safe
                .right_px()
                .saturating_sub(i32::try_from(pill_w).unwrap_or(0))
                .max(safe.x_px),
        };

        let make_pill = |idx: u32, mode: TouchAutoPassMode| {
            let y_offset = idx.saturating_mul(pill_h.saturating_add(gap));
            AutoPassTogglePill {
                mode,
                rect: ScreenRect {
                    x_px: pill_x,
                    y_px: top_y.saturating_add(i32::try_from(y_offset).unwrap_or(0)),
                    width_px: pill_w,
                    height_px: pill_h,
                },
                active: mode == active_mode,
                haptic_pulse_ms: mode.haptic_pulse_ms(),
            }
        };

        Self {
            phase_ring,
            active_mode,
            toggle_pills: [
                make_pill(0, TouchAutoPassMode::SmartAutoPassNoLegalMoves),
                make_pill(1, TouchAutoPassMode::YieldUntilEndOfTurn),
                make_pill(2, TouchAutoPassMode::HoldFullControl),
            ],
        }
    }

    /// Hit-tests a physical pixel coordinate against the auto-pass pills and radial ring.
    #[must_use]
    pub fn hit_test(&self, x_px: i32, y_px: i32) -> Option<ArenaThumbRingHit> {
        for pill in &self.toggle_pills {
            if pill.rect.contains(x_px, y_px) {
                return Some(ArenaThumbRingHit::AutoPassToggle(pill.mode));
            }
        }
        self.phase_ring
            .hit_test(x_px, y_px)
            .map(ArenaThumbRingHit::PhaseRing)
    }
}

/// Tactile state machine for toggling auto-pass modes on the mobile thumb ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaAutoPassToggleState {
    /// Currently selected auto-pass mode.
    pub mode: TouchAutoPassMode,
    /// Minimum press duration (ms) on the ActionHub to toggle `HoldFullControl`.
    pub full_control_long_press_ms: u64,
    /// Last emitted haptic pulse duration (ms).
    pub last_haptic_ms: u16,
    /// Timestamp (ms) when an ActionHub press started, if held.
    hub_press_start_ms: Option<u64>,
}

impl Default for ArenaAutoPassToggleState {
    fn default() -> Self {
        Self {
            mode: TouchAutoPassMode::SmartAutoPassNoLegalMoves,
            full_control_long_press_ms: DEFAULT_FULL_CONTROL_LONG_PRESS_MS,
            last_haptic_ms: 0,
            hub_press_start_ms: None,
        }
    }
}

impl ArenaAutoPassToggleState {
    /// Selects a mode directly via its tactile toggle pill.
    pub fn select_mode(&mut self, mode: TouchAutoPassMode) {
        self.mode = mode;
        self.last_haptic_ms = mode.haptic_pulse_ms();
    }

    /// Begins a tactile press on the central ActionHub.
    pub fn begin_hub_press(&mut self, now_ms: u64) {
        self.hub_press_start_ms = Some(now_ms);
    }

    /// Ends a tactile press on the central ActionHub.
    ///
    /// - A long-press (`>= full_control_long_press_ms`) toggles `HoldFullControl`.
    /// - A short tap clears `HoldFullControl` back to `SmartAutoPassNoLegalMoves` or cycles
    ///   `SmartAutoPassNoLegalMoves` <-> `YieldUntilEndOfTurn`.
    pub fn end_hub_press(&mut self, now_ms: u64) -> TouchAutoPassMode {
        let held_ms = self
            .hub_press_start_ms
            .take()
            .map_or(0, |start| now_ms.saturating_sub(start));
        let next = if held_ms >= self.full_control_long_press_ms {
            if self.mode == TouchAutoPassMode::HoldFullControl {
                TouchAutoPassMode::SmartAutoPassNoLegalMoves
            } else {
                TouchAutoPassMode::HoldFullControl
            }
        } else {
            match self.mode {
                TouchAutoPassMode::SmartAutoPassNoLegalMoves => {
                    TouchAutoPassMode::YieldUntilEndOfTurn
                }
                TouchAutoPassMode::YieldUntilEndOfTurn | TouchAutoPassMode::HoldFullControl => {
                    TouchAutoPassMode::SmartAutoPassNoLegalMoves
                }
            }
        };
        self.select_mode(next);
        next
    }

    /// Interrupts `YieldUntilEndOfTurn` back to `SmartAutoPassNoLegalMoves` on a new stack item.
    pub fn notify_new_stack_item(&mut self) -> bool {
        if self.mode == TouchAutoPassMode::YieldUntilEndOfTurn {
            self.select_mode(TouchAutoPassMode::SmartAutoPassNoLegalMoves);
            return true;
        }
        false
    }

    /// Clears `YieldUntilEndOfTurn` at turn rollover while preserving `HoldFullControl`.
    pub fn begin_new_turn(&mut self) {
        if self.mode == TouchAutoPassMode::YieldUntilEndOfTurn {
            self.mode = TouchAutoPassMode::SmartAutoPassNoLegalMoves;
        }
    }
}

/// Pure-integer deadzone and target-snap configuration for swipe-to-cast / drag-to-target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CastDragConfig {
    /// Minimum finger movement radius (px) before leaving `PendingDeadzone`.
    pub deadzone_px: u32,
    /// Minimum upward displacement (px) required to commit a cast on release.
    pub cast_commit_up_px: u32,
    /// Below this upward displacement (px), dragging/releasing cancels safely back to hand.
    pub cancel_return_below_px: u32,
    /// Snap radius (px) for locking onto a legal battlefield/player target anchor.
    pub target_snap_radius_px: u32,
}

impl Default for CastDragConfig {
    fn default() -> Self {
        Self {
            deadzone_px: 24,
            cast_commit_up_px: 120,
            cancel_return_below_px: 40,
            target_snap_radius_px: 64,
        }
    }
}

/// Candidate legal target coordinate in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetAnchor {
    /// Logical target identifier.
    pub target_id: u64,
    /// Target center X in physical pixels.
    pub x_px: i32,
    /// Target center Y in physical pixels.
    pub y_px: i32,
}

/// Current state of the swipe-to-cast / drag-to-target deadzone FSM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CastDragState {
    /// No active hand-card drag.
    #[default]
    Idle,
    /// Finger is down inside `deadzone_px`; zero accidental casts triggered.
    PendingDeadzone {
        card_id: u64,
        start_x_px: i32,
        start_y_px: i32,
    },
    /// Finger exited deadzone but has not yet cleared `cast_commit_up_px`.
    Dragging {
        card_id: u64,
        displacement_up_px: i32,
        current_x_px: i32,
        current_y_px: i32,
    },
    /// Finger cleared `cast_commit_up_px` and is selecting an optional snapped target.
    Targeting {
        card_id: u64,
        snapped_target: Option<u64>,
        current_x_px: i32,
        current_y_px: i32,
    },
    /// Cast committed on release above the commit line.
    CommittedCast { card_id: u64, target: Option<u64> },
    /// Drag cancelled safely back to hand (inside deadzone, pulled back down, or system cancel).
    Cancelled { card_id: u64 },
}

/// Deterministic integer-math swipe-to-cast and drag-to-target state machine.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CastDragController {
    /// Threshold parameters.
    pub config: CastDragConfig,
    /// Current state.
    pub state: CastDragState,
    start_x_px: i32,
    start_y_px: i32,
}

impl CastDragController {
    /// Creates a new controller with custom deadzone and commit thresholds.
    #[must_use]
    pub const fn new(config: CastDragConfig) -> Self {
        Self {
            config,
            state: CastDragState::Idle,
            start_x_px: 0,
            start_y_px: 0,
        }
    }

    /// Starts tracking a potential drag/cast gesture on `card_id`.
    pub fn pointer_down(&mut self, card_id: u64, x_px: i32, y_px: i32) {
        self.start_x_px = x_px;
        self.start_y_px = y_px;
        self.state = CastDragState::PendingDeadzone {
            card_id,
            start_x_px: x_px,
            start_y_px: y_px,
        };
    }

    /// Advances the drag state machine with integer squared-distance deadzone and target snapping.
    pub fn pointer_move(
        &mut self,
        x_px: i32,
        y_px: i32,
        targets: &[TargetAnchor],
    ) -> CastDragState {
        let card_id = match self.state {
            CastDragState::PendingDeadzone { card_id, .. }
            | CastDragState::Dragging { card_id, .. }
            | CastDragState::Targeting { card_id, .. } => card_id,
            CastDragState::Idle
            | CastDragState::CommittedCast { .. }
            | CastDragState::Cancelled { .. } => return self.state,
        };

        let dist_sq = squared_distance(self.start_x_px, self.start_y_px, x_px, y_px);
        let deadzone_sq =
            u64::from(self.config.deadzone_px).saturating_mul(u64::from(self.config.deadzone_px));
        if matches!(self.state, CastDragState::PendingDeadzone { .. }) && dist_sq <= deadzone_sq {
            return self.state;
        }

        let displacement_up_px = self.start_y_px.saturating_sub(y_px);
        let commit_up = i32::try_from(self.config.cast_commit_up_px).unwrap_or(i32::MAX);
        if displacement_up_px >= commit_up {
            let snapped_target =
                find_nearest_target(x_px, y_px, targets, self.config.target_snap_radius_px);
            self.state = CastDragState::Targeting {
                card_id,
                snapped_target,
                current_x_px: x_px,
                current_y_px: y_px,
            };
        } else {
            self.state = CastDragState::Dragging {
                card_id,
                displacement_up_px,
                current_x_px: x_px,
                current_y_px: y_px,
            };
        }
        self.state
    }

    /// Finalizes the gesture on pointer release, committing only when past `cast_commit_up_px`.
    pub fn pointer_up(&mut self, x_px: i32, y_px: i32, targets: &[TargetAnchor]) -> CastDragState {
        let state_after_move = self.pointer_move(x_px, y_px, targets);
        match state_after_move {
            CastDragState::Targeting {
                card_id,
                snapped_target,
                ..
            } => {
                self.state = CastDragState::CommittedCast {
                    card_id,
                    target: snapped_target,
                };
            }
            CastDragState::PendingDeadzone { card_id, .. }
            | CastDragState::Dragging { card_id, .. } => {
                self.state = CastDragState::Cancelled { card_id };
            }
            CastDragState::Idle
            | CastDragState::CommittedCast { .. }
            | CastDragState::Cancelled { .. } => {}
        }
        self.state
    }

    /// Cancels any in-flight drag immediately (e.g., OS touch cancel or turn timeout).
    pub fn pointer_cancel(&mut self) -> CastDragState {
        if let CastDragState::PendingDeadzone { card_id, .. }
        | CastDragState::Dragging { card_id, .. }
        | CastDragState::Targeting { card_id, .. } = self.state
        {
            self.state = CastDragState::Cancelled { card_id };
        }
        self.state
    }

    /// Resets the controller back to `Idle`.
    pub fn reset(&mut self) {
        self.state = CastDragState::Idle;
        self.start_x_px = 0;
        self.start_y_px = 0;
    }
}

/// Battery and OS power flags consumed by [`compute_mobile_4gb_soc_budget`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocPowerSample {
    /// Battery charge percentage (`0..=100`).
    pub battery_pct: u8,
    /// Whether external power is connected.
    pub charging: bool,
    /// Whether OS low-power / battery-saver mode is enabled.
    pub low_power_os_flag: bool,
}

impl From<PowerInput> for SocPowerSample {
    fn from(input: PowerInput) -> Self {
        Self {
            battery_pct: input.battery_pct,
            charging: input.charging,
            low_power_os_flag: input.low_power_os_flag,
        }
    }
}

/// Adaptive VRAM, FPS, and quality budget profile targeting 4 GB Mobile SoC devices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileSocBudgetProfile {
    /// Active thermal severity.
    pub thermal_state: ThermalState,
    /// Matched frame-pacer tier (`BatterySaver30` or `Balanced60`).
    pub frame_pacer_mode: FramePacerMode,
    /// Target frame rate (`30` or `60` Hz).
    pub target_fps: u16,
    /// Hard VRAM ceiling in MiB (always `<= 1_848`).
    pub vram_budget_mib: u32,
    /// Dynamic render resolution scale in basis points (`6_500..=9_000`).
    pub render_scale_bps: u32,
    /// Particle budget scale in basis points (`2_500..=7_500`).
    pub particle_budget_bps: u32,
    /// Shadow atlas dimension in pixels (`512` or `1_024`).
    pub shadow_atlas_px: u16,
    /// Breakpoint hint for preset labeling.
    pub max_breakpoint: LayoutBreakpoint,
}

/// Computes the deterministic 4 GB Mobile SoC thermal/VRAM budget profile.
///
/// Guarantees:
/// - `vram_budget_mib <= MOBILE_4GB_MAX_VRAM_MIB` (`1_848 MiB`).
/// - `target_fps` is strictly `30` or `60` (never `120` on 4 GB mobile SoC tier).
/// - `Serious`, `Critical`, `low_power_os_flag`, or discharging `battery_pct <= 15`
///   immediately step down to `30 FPS` (`BatterySaver30`) with `vram_budget_mib <= 1_280`.
#[must_use]
pub const fn compute_mobile_4gb_soc_budget(
    thermal_state: ThermalState,
    power: SocPowerSample,
) -> MobileSocBudgetProfile {
    let low_battery_discharging = !power.charging && power.battery_pct <= 15;
    let force_saver = power.low_power_os_flag || low_battery_discharging;

    match thermal_state {
        ThermalState::Critical => MobileSocBudgetProfile {
            thermal_state,
            frame_pacer_mode: FramePacerMode::BatterySaver30,
            target_fps: 30,
            vram_budget_mib: MOBILE_4GB_CRITICAL_VRAM_MIB,
            render_scale_bps: 6_500,
            particle_budget_bps: 2_500,
            shadow_atlas_px: 512,
            max_breakpoint: LayoutBreakpoint::PhoneLandscape,
        },
        ThermalState::Serious => MobileSocBudgetProfile {
            thermal_state,
            frame_pacer_mode: FramePacerMode::BatterySaver30,
            target_fps: 30,
            vram_budget_mib: MOBILE_4GB_THROTTLED_VRAM_MIB,
            render_scale_bps: 7_500,
            particle_budget_bps: 4_000,
            shadow_atlas_px: 512,
            max_breakpoint: LayoutBreakpoint::PhoneLandscape,
        },
        ThermalState::Fair => {
            if force_saver {
                MobileSocBudgetProfile {
                    thermal_state,
                    frame_pacer_mode: FramePacerMode::BatterySaver30,
                    target_fps: 30,
                    vram_budget_mib: MOBILE_4GB_THROTTLED_VRAM_MIB,
                    render_scale_bps: 7_500,
                    particle_budget_bps: 4_000,
                    shadow_atlas_px: 512,
                    max_breakpoint: LayoutBreakpoint::PhoneLandscape,
                }
            } else {
                MobileSocBudgetProfile {
                    thermal_state,
                    frame_pacer_mode: FramePacerMode::Balanced60,
                    target_fps: 60,
                    vram_budget_mib: 1_536,
                    render_scale_bps: 8_200,
                    particle_budget_bps: 6_000,
                    shadow_atlas_px: 1_024,
                    max_breakpoint: LayoutBreakpoint::Tablet,
                }
            }
        }
        ThermalState::Nominal => {
            if force_saver {
                MobileSocBudgetProfile {
                    thermal_state,
                    frame_pacer_mode: FramePacerMode::BatterySaver30,
                    target_fps: 30,
                    vram_budget_mib: MOBILE_4GB_THROTTLED_VRAM_MIB,
                    render_scale_bps: 7_500,
                    particle_budget_bps: 4_000,
                    shadow_atlas_px: 512,
                    max_breakpoint: LayoutBreakpoint::PhoneLandscape,
                }
            } else {
                MobileSocBudgetProfile {
                    thermal_state,
                    frame_pacer_mode: FramePacerMode::Balanced60,
                    target_fps: 60,
                    vram_budget_mib: MOBILE_4GB_MAX_VRAM_MIB,
                    render_scale_bps: 9_000,
                    particle_budget_bps: 7_500,
                    shadow_atlas_px: 1_024,
                    max_breakpoint: LayoutBreakpoint::Tablet,
                }
            }
        }
    }
}

fn scale_bps(value: u32, bps: u64) -> u32 {
    let scaled = u64::from(value).saturating_mul(bps) / (BPS_ONE as u64);
    u32::try_from(scaled).unwrap_or(u32::MAX)
}

fn squared_distance(ax: i32, ay: i32, bx: i32, by: i32) -> u64 {
    let dx = i64::from(bx) - i64::from(ax);
    let dy = i64::from(by) - i64::from(ay);
    let dx2 = u64::try_from(dx.saturating_mul(dx)).unwrap_or(u64::MAX);
    let dy2 = u64::try_from(dy.saturating_mul(dy)).unwrap_or(u64::MAX);
    dx2.saturating_add(dy2)
}

fn find_nearest_target(
    x_px: i32,
    y_px: i32,
    targets: &[TargetAnchor],
    snap_radius_px: u32,
) -> Option<u64> {
    let max_dist_sq = u64::from(snap_radius_px).saturating_mul(u64::from(snap_radius_px));
    let mut best: Option<(u64, u64)> = None;
    for anchor in targets {
        let d2 = squared_distance(x_px, y_px, anchor.x_px, anchor.y_px);
        if d2 <= max_dist_sq {
            match best {
                None => best = Some((d2, anchor.target_id)),
                Some((best_d2, best_id))
                    if d2 < best_d2 || (d2 == best_d2 && anchor.target_id < best_id) =>
                {
                    best = Some((d2, anchor.target_id));
                }
                _ => {}
            }
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn decode_drawer_state(tag: u8) -> ExplainerDrawerState {
        match tag & 3 {
            0 => ExplainerDrawerState::Closed,
            1 => ExplainerDrawerState::Peek,
            2 => ExplainerDrawerState::Half,
            _ => ExplainerDrawerState::Expanded,
        }
    }

    fn decode_thermal_state(tag: u8) -> ThermalState {
        match tag & 3 {
            0 => ThermalState::Nominal,
            1 => ThermalState::Fair,
            2 => ThermalState::Serious,
            _ => ThermalState::Critical,
        }
    }

    /// Proves that the card-anatomy explainer drawer strictly stays inside the safe area
    /// and clamps zoom_bps within `MIN_DRAWER_ZOOM_BPS..=MAX_DRAWER_ZOOM_BPS`.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_explainer_drawer_stays_within_safe_bounds() {
        let width_px: u16 = kani::any();
        let height_px: u16 = kani::any();
        let top_px: u16 = kani::any();
        let right_px: u16 = kani::any();
        let bottom_px: u16 = kani::any();
        let left_px: u16 = kani::any();
        let state_tag: u8 = kani::any();
        let zoom_bps: u32 = kani::any();
        let nested_count: u8 = kani::any();

        let viewport = ViewportMetrics {
            width_px: u32::from(width_px),
            height_px: u32::from(height_px),
            dpi_scale_bps: 20_000,
            hinge_width_px: 0,
            insets: SafeAreaInsets {
                top_px: u32::from(top_px),
                right_px: u32::from(right_px),
                bottom_px: u32::from(bottom_px),
                left_px: u32::from(left_px),
            },
        };

        let layout = compute_explainer_drawer_layout(
            viewport,
            decode_drawer_state(state_tag),
            zoom_bps,
            nested_count,
        );

        assert!(layout.zoom_bps >= MIN_DRAWER_ZOOM_BPS);
        assert!(layout.zoom_bps <= MAX_DRAWER_ZOOM_BPS);
        assert!(layout.nested_explainer_rects.len() <= usize::from(MAX_NESTED_EXPLAINER_DEPTH));
        if layout.state != ExplainerDrawerState::Closed {
            assert!(layout.drawer_rect.is_within(layout.safe_rect));
            assert!(layout.card_anatomy_rect.is_within(layout.drawer_rect));
        }
    }

    /// Proves the 4 GB Mobile SoC profile never exceeds 1,848 MiB VRAM, stays in 30/60 FPS,
    /// and steps down to 30 FPS / <= 1,280 MiB under Serious, Critical, or low power.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_mobile_4gb_soc_budget_bounds() {
        let thermal_tag: u8 = kani::any();
        let battery_pct: u8 = kani::any();
        let charging: bool = kani::any();
        let low_power_os_flag: bool = kani::any();

        let thermal = decode_thermal_state(thermal_tag);
        let profile = compute_mobile_4gb_soc_budget(
            thermal,
            SocPowerSample {
                battery_pct,
                charging,
                low_power_os_flag,
            },
        );

        assert!(profile.vram_budget_mib <= MOBILE_4GB_MAX_VRAM_MIB);
        assert!(profile.target_fps == 30 || profile.target_fps == 60);
        assert!(profile.render_scale_bps <= 9_000);

        let must_throttle = matches!(thermal, ThermalState::Serious | ThermalState::Critical)
            || low_power_os_flag
            || (!charging && battery_pct <= 15);
        if must_throttle {
            assert!(profile.target_fps == 30);
            assert!(profile.frame_pacer_mode == FramePacerMode::BatterySaver30);
            assert!(profile.vram_budget_mib <= MOBILE_4GB_THROTTLED_VRAM_MIB);
        }
    }
}
