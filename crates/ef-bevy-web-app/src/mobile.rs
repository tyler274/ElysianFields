//! Mobile safe-area inset resources and Bevy `TouchInput` routing into
//! [`ef_mobile_touch_shell::MobileTouchShell`].

use std::collections::VecDeque;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::MessageReader;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Res, ResMut};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::time::Time;
use ef_mobile_touch_shell::{
    FramePacerMode, GesturePhase, Handedness, LayoutBreakpoint, MobileShellError, MobileTouchShell,
    PinchZoomCameraState, SafeAreaInsets, ShellAction, TouchEvent, ViewportMetrics, ZoomLayer,
};

use crate::config::compute_responsive_canvas_size;

/// Bevy resource carrying display safe-area insets compatible with `ef-mobile-touch-shell`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Resource)]
pub struct SafeAreaInsetsResource {
    /// Physical pixel safe-area insets (notch, status bar, rounded corners, home indicator).
    pub insets: SafeAreaInsets,
}

impl SafeAreaInsetsResource {
    /// Constructs a safe-area resource from `ef_mobile_touch_shell::SafeAreaInsets`.
    #[must_use]
    pub const fn new(insets: SafeAreaInsets) -> Self {
        Self { insets }
    }

    /// Applies these insets to a [`ViewportMetrics`] snapshot without mutating dimensions.
    #[must_use]
    pub const fn apply_to(self, mut viewport: ViewportMetrics) -> ViewportMetrics {
        viewport.insets = self.insets;
        viewport
    }
}

/// Bevy resource owning the deterministic [`MobileTouchShell`] state machine.
#[derive(Debug, Clone, Resource)]
pub struct MobileShellResource {
    /// Active deterministic gesture, Phase Ring, safe-area layout, and frame pacer shell.
    pub shell: MobileTouchShell,
    /// Deterministic pinch-zoom camera controller synced with touch gestures.
    pub camera: PinchZoomCameraState,
    /// Monotonic count of Bevy `TouchInput` messages routed through the shell.
    pub touch_events_routed: u64,
    /// Last layout breakpoint computed from viewport dimensions and insets.
    pub breakpoint: LayoutBreakpoint,
}

impl MobileShellResource {
    /// Creates a new mobile shell resource from validated viewport and ergonomics inputs.
    pub fn new(
        viewport: ViewportMetrics,
        handedness: Handedness,
        frame_pacer_mode: FramePacerMode,
    ) -> Result<Self, MobileShellError> {
        let shell = MobileTouchShell::new(viewport, handedness, frame_pacer_mode)?;
        let breakpoint = shell.layout.breakpoint;
        let camera = PinchZoomCameraState::default();
        Ok(Self {
            shell,
            camera,
            touch_events_routed: 0,
            breakpoint,
        })
    }

    /// Updates safe-area insets and viewport dimensions, recomputing responsive bounds.
    pub fn apply_safe_area(&mut self, insets: SafeAreaInsets) -> Result<(), MobileShellError> {
        let mut viewport = self.shell.layout.viewport;
        viewport.insets = insets;
        self.shell.resize_viewport(viewport)?;
        self.breakpoint = self.shell.layout.breakpoint;
        Ok(())
    }

    /// Resizes the shell viewport with DPR clamping while preserving current safe-area insets.
    pub fn sync_responsive_viewport_size(
        &mut self,
        parent_width_px: u32,
        parent_height_px: u32,
        raw_dpr_bps: u32,
        max_dpr_bps: u32,
    ) -> Result<(), MobileShellError> {
        let sized = compute_responsive_canvas_size(
            parent_width_px,
            parent_height_px,
            raw_dpr_bps,
            max_dpr_bps,
        );
        let mut viewport = self.shell.layout.viewport;
        viewport.width_px = sized.backing_width_px;
        viewport.height_px = sized.backing_height_px;
        viewport.dpi_scale_bps = sized.dpr_bps;
        self.shell.resize_viewport(viewport)?;
        self.breakpoint = self.shell.layout.breakpoint;
        Ok(())
    }

    /// Resets the pinch-zoom camera controller back to neutral zoom and zero pan.
    pub fn reset_camera(&mut self) {
        self.camera.reset();
    }

    /// Advances the gesture recognizer timer to detect `LongPressZoom` holds.
    pub fn tick_long_press(&mut self, now_ms: u64) -> Option<ShellAction> {
        let action = self.shell.process_touch(TouchEvent::Tick { now_ms })?;
        if let ShellAction::Gesture(ref gesture) = action {
            let _ = self.camera.apply_gesture(gesture);
        }
        Some(action)
    }
}

/// Bounded queue of semantic [`ShellAction`]s produced by [`route_bevy_touch_inputs`].
#[derive(Debug, Clone, Default, Resource)]
pub struct MobileTouchActionQueue {
    actions: VecDeque<ShellAction>,
    capacity: usize,
}

impl MobileTouchActionQueue {
    /// Creates a queue retaining up to `capacity` most recent actions.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            actions: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// Enqueues an action, evicting the oldest entry if the queue is at capacity.
    pub fn push(&mut self, action: ShellAction) {
        let cap = self.capacity.max(1);
        while self.actions.len() >= cap {
            let _ = self.actions.pop_front();
        }
        self.actions.push_back(action);
    }

    /// Drains all pending actions in FIFO order.
    pub fn drain_all(&mut self) -> Vec<ShellAction> {
        self.actions.drain(..).collect()
    }

    /// Returns the number of queued actions awaiting consumption.
    #[must_use]
    pub fn len(&self) -> usize {
        self.actions.len()
    }

    /// Returns `true` when no actions are pending.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}

/// Converts a single Bevy [`TouchInput`] into an [`ef_mobile_touch_shell::TouchEvent`].
#[must_use]
pub fn bevy_touch_to_shell_event(touch: &TouchInput, timestamp_ms: u64) -> TouchEvent {
    let pointer_id = u32::try_from(touch.id).unwrap_or(u32::MAX);
    let x_px = sanitize_touch_coord_px(touch.position.x);
    let y_px = sanitize_touch_coord_px(touch.position.y);

    match touch.phase {
        TouchPhase::Started => TouchEvent::Down {
            pointer_id,
            x_px,
            y_px,
            timestamp_ms,
            target_id: format!("touch-({x_px},{y_px})"),
            layer: ZoomLayer::Battlefield,
        },
        TouchPhase::Moved => TouchEvent::Move {
            pointer_id,
            x_px,
            y_px,
            timestamp_ms,
        },
        TouchPhase::Ended => TouchEvent::Up {
            pointer_id,
            x_px,
            y_px,
            timestamp_ms,
        },
        TouchPhase::Canceled => TouchEvent::Cancel {
            pointer_id,
            timestamp_ms,
        },
    }
}

/// Bevy `Update` system routing `TouchInput` messages into [`MobileShellResource`].
pub fn route_bevy_touch_inputs(
    mut touches: MessageReader<TouchInput>,
    time: Res<Time>,
    safe_area: Res<SafeAreaInsetsResource>,
    mut mobile_shell: ResMut<MobileShellResource>,
    mut action_queue: ResMut<MobileTouchActionQueue>,
) {
    if mobile_shell.shell.layout.viewport.insets != safe_area.insets {
        let _ = mobile_shell.apply_safe_area(safe_area.insets);
    }

    let elapsed_ms = time.elapsed_secs_f64() * 1000.0;
    let now_ms = if elapsed_ms.is_finite() && elapsed_ms > 0.0 {
        elapsed_ms.round() as u64
    } else {
        0
    };
    for touch in touches.read() {
        let shell_event = bevy_touch_to_shell_event(touch, now_ms);
        mobile_shell.touch_events_routed = mobile_shell.touch_events_routed.saturating_add(1);
        let was_long_press = matches!(
            mobile_shell.shell.gesture_fsm.phase,
            GesturePhase::LongPressActive { .. }
        );
        let is_release_or_cancel = matches!(touch.phase, TouchPhase::Ended | TouchPhase::Canceled);
        if let Some(action) = mobile_shell.shell.process_touch(shell_event) {
            if let ShellAction::Gesture(ref gesture) = action {
                let _ = mobile_shell.camera.apply_gesture(gesture);
            }
            action_queue.push(action);
        }
        if was_long_press && is_release_or_cancel {
            let _ = mobile_shell.camera.release_long_press_zoom();
        }
    }

    if now_ms > 0
        && matches!(
            mobile_shell.shell.gesture_fsm.phase,
            GesturePhase::SingleDown { .. }
        )
        && let Some(action) = mobile_shell.tick_long_press(now_ms)
    {
        action_queue.push(action);
    }
}

/// Plugin installing safe-area insets, [`MobileShellResource`], and touch input routing.
#[derive(Debug, Clone)]
pub struct MobileShellBridgePlugin {
    viewport: ViewportMetrics,
    handedness: Handedness,
    frame_pacer_mode: FramePacerMode,
}

impl MobileShellBridgePlugin {
    /// Constructs a bridge plugin for the given viewport geometry and ergonomics.
    #[must_use]
    pub const fn new(
        viewport: ViewportMetrics,
        handedness: Handedness,
        frame_pacer_mode: FramePacerMode,
    ) -> Self {
        Self {
            viewport,
            handedness,
            frame_pacer_mode,
        }
    }
}

impl Plugin for MobileShellBridgePlugin {
    fn build(&self, app: &mut App) {
        let safe_area = SafeAreaInsetsResource::new(self.viewport.insets);
        let shell = MobileShellResource::new(self.viewport, self.handedness, self.frame_pacer_mode)
            .unwrap_or_else(|_| {
                let fallback = ViewportMetrics::phone_landscape_default();
                MobileShellResource::new(fallback, self.handedness, self.frame_pacer_mode)
                    .unwrap_or_else(|_| {
                        unreachable!("default phone_landscape_default viewport is valid")
                    })
            });
        app.insert_resource(safe_area)
            .insert_resource(shell)
            .insert_resource(MobileTouchActionQueue::with_capacity(64))
            .add_systems(Update, route_bevy_touch_inputs);
    }
}

#[inline]
fn sanitize_touch_coord_px(value: f32) -> i32 {
    if !value.is_finite() {
        0
    } else {
        value.clamp(-100_000.0, 100_000.0).round() as i32
    }
}
