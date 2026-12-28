//! Opt-in Bevy `0.20.1` plugin routing `bevy::input::touch::TouchInput` messages,
//! safe-area insets, thermal/battery pacing, and responsive layout breakpoint `States`
//! into [`MobileTouchShell`].

use std::collections::VecDeque;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::state::app::{AppExtStates, StatesPlugin};
use bevy::state::state::{NextState, States};
use bevy::time::Time;

use crate::camera::PinchZoomCameraState;
use crate::error::MobileShellError;
use crate::frame_pacer::{FramePacerMode, PacerTransition, PowerInput};
use crate::gesture::{GesturePhase, TouchEvent, ZoomLayer};
use crate::layout::{LayoutBreakpoint, SafeAreaInsets, ViewportMetrics};
use crate::phase_ring::Handedness;
use crate::shell::{MobileTouchShell, ShellAction};

/// Ordered [`Update`] stages registered by [`MobileTouchShellBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MobileTouchShellSystemSet {
    /// Apply viewport resize, handedness, and safe-area inset updates.
    SyncSafeArea,
    /// Route incoming `TouchInput` messages into the deterministic gesture FSM.
    RouteTouch,
    /// Update thermal/battery power telemetry and responsive breakpoint state.
    UpdatePower,
}

/// Bevy [`States`] enum mirroring [`LayoutBreakpoint`] for reactive UI layout switching.
#[derive(States, Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MobileLayoutBreakpointState {
    /// Narrow portrait handset.
    PhonePortrait,
    /// Landscape handset.
    #[default]
    PhoneLandscape,
    /// Tablet viewport.
    Tablet,
    /// Unfolded foldable viewport.
    FoldableUnfolded,
}

impl From<LayoutBreakpoint> for MobileLayoutBreakpointState {
    fn from(bp: LayoutBreakpoint) -> Self {
        match bp {
            LayoutBreakpoint::PhonePortrait => Self::PhonePortrait,
            LayoutBreakpoint::PhoneLandscape => Self::PhoneLandscape,
            LayoutBreakpoint::Tablet => Self::Tablet,
            LayoutBreakpoint::FoldableUnfolded => Self::FoldableUnfolded,
        }
    }
}

/// Bevy resource carrying display safe-area insets in physical pixels.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MobileSafeAreaResource {
    /// Physical pixel safe-area insets (notch, status bar, rounded corners, home bar).
    pub insets: SafeAreaInsets,
}

impl MobileSafeAreaResource {
    /// Constructs a safe-area resource from [`SafeAreaInsets`].
    #[must_use]
    pub const fn new(insets: SafeAreaInsets) -> Self {
        Self { insets }
    }
}

/// Updates the active viewport geometry and safe-area insets.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MobileResizeCommand {
    /// New host viewport metrics.
    pub viewport: ViewportMetrics,
}

/// Switches Phase Ring left/right-handed ergonomics.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MobileHandednessCommand {
    /// Target handedness layout.
    pub handedness: Handedness,
}

/// Supplies updated thermal and battery telemetry to [`MobileTouchShell::update_power`].
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MobilePowerUpdateCommand {
    /// Power/thermal telemetry snapshot.
    pub input: PowerInput,
}

/// Canonical ECS resource owning the deterministic [`MobileTouchShell`] state machine.
#[derive(Resource, Debug, Clone)]
pub struct MobileTouchShellResource {
    /// Active deterministic gesture, Phase Ring, safe-area layout, and frame pacer shell.
    pub shell: MobileTouchShell,
    /// Deterministic pinch-zoom camera controller synced with touch gestures.
    pub camera: PinchZoomCameraState,
    /// Active layout breakpoint derived from viewport metrics and insets.
    pub breakpoint: LayoutBreakpoint,
    /// Monotonic count of Bevy [`TouchInput`] messages routed through the shell.
    pub touch_events_routed: u64,
    /// Most recent thermal/battery frame-pacer transition, if any.
    pub last_pacer_transition: Option<PacerTransition>,
    /// Most recent error string when a command failed closed.
    pub last_error: Option<String>,
}

impl Default for MobileTouchShellResource {
    fn default() -> Self {
        Self::new(
            ViewportMetrics::phone_landscape_default(),
            Handedness::RightHanded,
            FramePacerMode::Balanced60,
        )
        .expect("default phone landscape viewport must be valid")
    }
}

impl MobileTouchShellResource {
    /// Creates a new mobile touch shell resource from validated viewport and ergonomics inputs.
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
            breakpoint,
            touch_events_routed: 0,
            last_pacer_transition: None,
            last_error: None,
        })
    }

    /// Updates safe-area insets and recomputes responsive layout and Phase Ring bounds.
    pub fn apply_safe_area(&mut self, insets: SafeAreaInsets) -> Result<(), MobileShellError> {
        let mut viewport = self.shell.layout.viewport;
        viewport.insets = insets;
        self.shell.resize_viewport(viewport)?;
        self.breakpoint = self.shell.layout.breakpoint;
        Ok(())
    }

    /// Resets the pinch-zoom camera controller to neutral `1.0x` zoom and zero pan.
    pub fn reset_camera(&mut self) {
        self.camera.reset();
    }

    /// Advances the gesture timer to trigger `LongPressZoom` during stationary holds.
    pub fn tick_long_press(&mut self, now_ms: u64) -> Option<ShellAction> {
        let action = self.shell.process_touch(TouchEvent::Tick { now_ms })?;
        if let ShellAction::Gesture(ref gesture) = action {
            let _ = self.camera.apply_gesture(gesture);
        }
        Some(action)
    }
}

/// Bounded FIFO queue of semantic [`ShellAction`] outputs emitted by touch routing.
#[derive(Resource, Debug, Clone)]
pub struct MobileTouchActionQueue {
    actions: VecDeque<ShellAction>,
    capacity: usize,
}

impl Default for MobileTouchActionQueue {
    fn default() -> Self {
        Self::with_capacity(64)
    }
}

impl MobileTouchActionQueue {
    /// Creates a queue retaining at most `capacity` recent actions.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            actions: VecDeque::new(),
            capacity: capacity.max(1),
        }
    }

    /// Enqueues a semantic shell action, dropping the oldest entry when full.
    pub fn push(&mut self, action: ShellAction) {
        if self.actions.len() >= self.capacity {
            let _dropped = self.actions.pop_front();
        }
        self.actions.push_back(action);
    }

    /// Drains all pending actions in FIFO order.
    pub fn drain_all(&mut self) -> Vec<ShellAction> {
        self.actions.drain(..).collect()
    }

    /// Returns the number of queued actions.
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

/// Converts a single Bevy [`TouchInput`] message into a deterministic [`TouchEvent`].
#[must_use]
pub fn bevy_touch_to_shell_event(touch: &TouchInput, timestamp_ms: u64) -> TouchEvent {
    let pointer_id = u32::try_from(touch.id).unwrap_or(u32::MAX);
    let x_px = if touch.position.x.is_finite() {
        touch.position.x.round() as i32
    } else {
        0
    };
    let y_px = if touch.position.y.is_finite() {
        touch.position.y.round() as i32
    } else {
        0
    };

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

/// Opt-in Bevy `0.20.1` plugin wiring `TouchInput`, safe-area insets, thermal frame pacing,
/// and responsive [`MobileLayoutBreakpointState`] transitions into [`MobileTouchShell`].
#[derive(Debug, Clone, Copy)]
pub struct MobileTouchShellBevyPlugin {
    viewport: ViewportMetrics,
    handedness: Handedness,
    frame_pacer_mode: FramePacerMode,
}

impl Default for MobileTouchShellBevyPlugin {
    fn default() -> Self {
        Self::new(
            ViewportMetrics::phone_landscape_default(),
            Handedness::RightHanded,
            FramePacerMode::Balanced60,
        )
    }
}

impl MobileTouchShellBevyPlugin {
    /// Constructs a plugin for explicit viewport geometry, handedness, and frame pacing mode.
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

impl Plugin for MobileTouchShellBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<StatesPlugin>() {
            app.add_plugins(StatesPlugin);
        }

        let shell_res =
            MobileTouchShellResource::new(self.viewport, self.handedness, self.frame_pacer_mode)
                .unwrap_or_else(|err| MobileTouchShellResource {
                    last_error: Some(err.to_string()),
                    ..Default::default()
                });
        let initial_state = MobileLayoutBreakpointState::from(shell_res.breakpoint);
        let safe_area = MobileSafeAreaResource::new(shell_res.shell.layout.viewport.insets);

        if !app.world().contains_resource::<MobileSafeAreaResource>() {
            app.insert_resource(safe_area);
        }
        if !app.world().contains_resource::<MobileTouchShellResource>() {
            app.insert_resource(shell_res);
        }
        if !app.world().contains_resource::<MobileTouchActionQueue>() {
            app.init_resource::<MobileTouchActionQueue>();
        }

        app.insert_state(initial_state)
            .add_message::<TouchInput>()
            .add_message::<MobileResizeCommand>()
            .add_message::<MobileHandednessCommand>()
            .add_message::<MobilePowerUpdateCommand>()
            .configure_sets(
                Update,
                (
                    MobileTouchShellSystemSet::SyncSafeArea
                        .before(MobileTouchShellSystemSet::RouteTouch),
                    MobileTouchShellSystemSet::RouteTouch
                        .before(MobileTouchShellSystemSet::UpdatePower),
                ),
            )
            .add_systems(
                Update,
                (
                    apply_resize_commands,
                    apply_handedness_commands,
                    sync_safe_area_insets,
                )
                    .chain()
                    .in_set(MobileTouchShellSystemSet::SyncSafeArea),
            )
            .add_systems(
                Update,
                route_touch_inputs.in_set(MobileTouchShellSystemSet::RouteTouch),
            )
            .add_systems(
                Update,
                apply_power_updates.in_set(MobileTouchShellSystemSet::UpdatePower),
            );
    }
}

fn apply_resize_commands(
    mut commands: MessageReader<MobileResizeCommand>,
    mut safe_area: ResMut<MobileSafeAreaResource>,
    mut shell_res: ResMut<MobileTouchShellResource>,
    mut next_state: ResMut<NextState<MobileLayoutBreakpointState>>,
) {
    for cmd in commands.read() {
        match shell_res.shell.resize_viewport(cmd.viewport) {
            Ok(()) => {
                safe_area.insets = cmd.viewport.insets;
                shell_res.breakpoint = shell_res.shell.layout.breakpoint;
                next_state.set(MobileLayoutBreakpointState::from(shell_res.breakpoint));
                shell_res.last_error = None;
            }
            Err(err) => {
                shell_res.last_error = Some(err.to_string());
            }
        }
    }
}

fn apply_handedness_commands(
    mut commands: MessageReader<MobileHandednessCommand>,
    mut shell_res: ResMut<MobileTouchShellResource>,
) {
    for cmd in commands.read() {
        match shell_res.shell.set_handedness(cmd.handedness) {
            Ok(()) => {
                shell_res.last_error = None;
            }
            Err(err) => {
                shell_res.last_error = Some(err.to_string());
            }
        }
    }
}

fn sync_safe_area_insets(
    safe_area: Res<MobileSafeAreaResource>,
    mut shell_res: ResMut<MobileTouchShellResource>,
    mut next_state: ResMut<NextState<MobileLayoutBreakpointState>>,
) {
    if shell_res.shell.layout.viewport.insets != safe_area.insets {
        match shell_res.apply_safe_area(safe_area.insets) {
            Ok(()) => {
                next_state.set(MobileLayoutBreakpointState::from(shell_res.breakpoint));
                shell_res.last_error = None;
            }
            Err(err) => {
                shell_res.last_error = Some(err.to_string());
            }
        }
    }
}

fn route_touch_inputs(
    mut touches: MessageReader<TouchInput>,
    time: Option<Res<Time>>,
    mut shell_res: ResMut<MobileTouchShellResource>,
    mut action_queue: ResMut<MobileTouchActionQueue>,
) {
    let now_ms = time
        .map(|t| {
            let ms = t.elapsed_secs_f64() * 1000.0;
            if ms.is_finite() && ms > 0.0 {
                ms.round() as u64
            } else {
                0
            }
        })
        .unwrap_or(0);
    for touch in touches.read() {
        let shell_event = bevy_touch_to_shell_event(touch, now_ms);
        shell_res.touch_events_routed = shell_res.touch_events_routed.saturating_add(1);
        let was_long_press = matches!(
            shell_res.shell.gesture_fsm.phase,
            GesturePhase::LongPressActive { .. }
        );
        let is_release_or_cancel = matches!(touch.phase, TouchPhase::Ended | TouchPhase::Canceled);
        if let Some(action) = shell_res.shell.process_touch(shell_event) {
            if let ShellAction::Gesture(ref gesture) = action {
                let _ = shell_res.camera.apply_gesture(gesture);
            }
            action_queue.push(action);
        }
        if was_long_press && is_release_or_cancel {
            let _ = shell_res.camera.release_long_press_zoom();
        }
    }

    if now_ms > 0
        && matches!(
            shell_res.shell.gesture_fsm.phase,
            GesturePhase::SingleDown { .. }
        )
        && let Some(action) = shell_res.tick_long_press(now_ms)
    {
        action_queue.push(action);
    }
}

fn apply_power_updates(
    mut commands: MessageReader<MobilePowerUpdateCommand>,
    mut shell_res: ResMut<MobileTouchShellResource>,
) {
    for cmd in commands.read() {
        match shell_res.shell.update_power(cmd.input) {
            Ok(transition) => {
                if transition.is_some() {
                    shell_res.last_pacer_transition = transition;
                }
                shell_res.last_error = None;
            }
            Err(err) => {
                shell_res.last_error = Some(err.to_string());
            }
        }
    }
}
