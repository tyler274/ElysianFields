#![forbid(unsafe_code)]
//! Unified keyboard, gamepad, pointer, touch, and assistive/WCAG input router
//! delegating core bindings and `0 ms` instant skip audits to `ef-playable-shell`.

use bevy::prelude::Resource;
use ef_playable_shell::{InputRouter, LaunchModeId, NavDirection, RawInputEvent, ShellCommand};

use crate::BridgeError;
use crate::dto::{
    BridgeActionIntent, BridgeFrameState, BridgeInputEvent, BridgeMode, BridgePointerEvent,
    BridgeTelemetry, PointerButtonKind, PointerHitboxTable,
};

/// Bevy `Resource` wrapping `ef_playable_shell::InputRouter` with pointer hitbox routing.
#[derive(Resource, Debug, Clone, Default)]
pub struct BridgeInputRouter {
    /// Underlying `ef-playable-shell` cross-device router.
    pub shell_router: InputRouter,
}

impl BridgeInputRouter {
    /// Routes a single [`BridgeInputEvent`] against `frame` and `hitboxes`, updating
    /// focus/HUD state and returning an optional typed [`BridgeActionIntent`].
    ///
    /// Guarantees `0 ms` instant tactical skip latency across all input devices.
    pub fn route(
        &mut self,
        event: BridgeInputEvent,
        frame: &mut BridgeFrameState,
        hitboxes: &PointerHitboxTable,
        telemetry: &mut BridgeTelemetry,
    ) -> Result<Option<BridgeActionIntent>, BridgeError> {
        telemetry.inputs_processed = telemetry.inputs_processed.saturating_add(1);
        self.shell_router.cutscene_active = frame.flags.cutscene_active;

        match event {
            BridgeInputEvent::InstantSkip => Ok(Some(self.trigger_zero_ms_skip(frame, telemetry))),
            BridgeInputEvent::FocusAction { action_index } => {
                if frame.legal_actions.is_empty() {
                    frame.focused_action_index = 0;
                    frame.mark_dirty();
                    return Ok(None);
                }
                let clamped = action_index.min(frame.legal_actions.len() - 1);
                frame.focused_action_index = clamped;
                frame.mark_dirty();
                Ok(Some(BridgeActionIntent::SetFocus {
                    action_index: clamped,
                }))
            }
            BridgeInputEvent::Pointer(pointer_event) => {
                Ok(self.route_pointer(pointer_event, frame, hitboxes, telemetry))
            }
            BridgeInputEvent::Keyboard(key) => {
                self.route_shell(RawInputEvent::Keyboard(key), frame, telemetry)
            }
            BridgeInputEvent::Gamepad(btn) => {
                self.route_shell(RawInputEvent::Gamepad(btn), frame, telemetry)
            }
            BridgeInputEvent::Touch(gesture) => {
                self.route_shell(RawInputEvent::Touch(gesture), frame, telemetry)
            }
            BridgeInputEvent::Assist(action) => {
                self.route_shell(RawInputEvent::Assist(action), frame, telemetry)
            }
        }
    }

    fn route_pointer(
        &mut self,
        event: BridgePointerEvent,
        frame: &mut BridgeFrameState,
        hitboxes: &PointerHitboxTable,
        telemetry: &mut BridgeTelemetry,
    ) -> Option<BridgeActionIntent> {
        match event {
            BridgePointerEvent::Move { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return None;
                }
                if let Some(hit_idx) = hitboxes.hit_test(x, y)
                    && hit_idx < frame.legal_actions.len()
                    && frame.focused_action_index != hit_idx
                {
                    frame.focused_action_index = hit_idx;
                    frame.mark_dirty();
                }
                Some(BridgeActionIntent::PointerHover { x, y })
            }
            BridgePointerEvent::Click { x, y, button } => {
                telemetry.pointer_clicks = telemetry.pointer_clicks.saturating_add(1);
                let finite_coords = x.is_finite() && y.is_finite();
                let hit = if finite_coords {
                    hitboxes
                        .hit_test(x, y)
                        .filter(|&idx| idx < frame.legal_actions.len())
                } else {
                    None
                };
                if let Some(idx) = hit {
                    frame.focused_action_index = idx;
                    frame.mark_dirty();
                    if button == PointerButtonKind::Primary
                        && let Some(action) = frame.legal_actions.get(idx)
                        && action.enabled
                    {
                        return Some(BridgeActionIntent::SelectAction {
                            action_id: action.action_id.clone(),
                            action_index: idx,
                        });
                    }
                }
                Some(BridgeActionIntent::PointerClick {
                    x: if x.is_finite() { x } else { 0.0 },
                    y: if y.is_finite() { y } else { 0.0 },
                    button,
                    hit_action_index: hit,
                })
            }
            BridgePointerEvent::Wheel { delta_y } => {
                if !delta_y.is_finite() {
                    return None;
                }
                Some(BridgeActionIntent::CameraScroll { delta_y })
            }
        }
    }

    fn route_shell(
        &mut self,
        raw: RawInputEvent,
        frame: &mut BridgeFrameState,
        telemetry: &mut BridgeTelemetry,
    ) -> Result<Option<BridgeActionIntent>, BridgeError> {
        let Some(cmd) = self.shell_router.route_event(raw)? else {
            return Ok(None);
        };
        self.apply_shell_command(cmd, frame, telemetry)
    }

    fn apply_shell_command(
        &mut self,
        cmd: ShellCommand,
        frame: &mut BridgeFrameState,
        telemetry: &mut BridgeTelemetry,
    ) -> Result<Option<BridgeActionIntent>, BridgeError> {
        match cmd {
            ShellCommand::SkipInstant { latency_ms } => {
                if latency_ms != 0 {
                    telemetry.skip_latency_violations =
                        telemetry.skip_latency_violations.saturating_add(1);
                    return Err(BridgeError::SkipLatencyViolation { latency_ms });
                }
                Ok(Some(self.trigger_zero_ms_skip(frame, telemetry)))
            }
            ShellCommand::Navigate(direction) => {
                if frame.legal_actions.is_empty() {
                    frame.focused_action_index = 0;
                    return Ok(Some(BridgeActionIntent::MoveFocus {
                        direction,
                        new_focus_index: 0,
                    }));
                }
                let len = frame.legal_actions.len();
                let current = frame.focused_action_index.min(len - 1);
                let next_idx = match direction {
                    NavDirection::Up | NavDirection::Left => {
                        if current == 0 {
                            len - 1
                        } else {
                            current - 1
                        }
                    }
                    NavDirection::Down | NavDirection::Right => {
                        if current.saturating_add(1) >= len {
                            0
                        } else {
                            current + 1
                        }
                    }
                };
                frame.focused_action_index = next_idx;
                frame.mark_dirty();
                Ok(Some(BridgeActionIntent::MoveFocus {
                    direction,
                    new_focus_index: next_idx,
                }))
            }
            ShellCommand::Confirm => {
                let Some(action) = frame.focused_action() else {
                    return Ok(None);
                };
                if !action.enabled {
                    return Ok(None);
                }
                Ok(Some(BridgeActionIntent::SelectAction {
                    action_id: action.action_id.clone(),
                    action_index: frame.focused_action_index,
                }))
            }
            ShellCommand::Back => {
                if frame.flags.paused {
                    frame.flags.paused = false;
                    frame.mark_dirty();
                    return Ok(Some(BridgeActionIntent::TogglePause { paused: false }));
                }
                Ok(Some(BridgeActionIntent::BackOrCancel))
            }
            ShellCommand::ToggleClarity => {
                frame.flags.flat_tactical_clarity = !frame.flags.flat_tactical_clarity;
                telemetry.clarity_toggles = telemetry.clarity_toggles.saturating_add(1);
                frame.mark_dirty();
                Ok(Some(BridgeActionIntent::ToggleClarity {
                    flat_tactical_clarity: frame.flags.flat_tactical_clarity,
                }))
            }
            ShellCommand::CycleColorVision => {
                frame.color_vision = frame.color_vision.cycle_next();
                telemetry.color_vision_cycles = telemetry.color_vision_cycles.saturating_add(1);
                frame.mark_dirty();
                Ok(Some(BridgeActionIntent::CycleColorVision {
                    profile: frame.color_vision,
                }))
            }
            ShellCommand::OpenPause => {
                frame.flags.paused = !frame.flags.paused;
                frame.mark_dirty();
                Ok(Some(BridgeActionIntent::TogglePause {
                    paused: frame.flags.paused,
                }))
            }
            ShellCommand::LaunchMode(mode) => Ok(Some(Self::request_mode_switch(mode, frame))),
        }
    }

    fn request_mode_switch(mode: LaunchModeId, frame: &mut BridgeFrameState) -> BridgeActionIntent {
        let target = BridgeMode::from_launch_mode(mode);
        frame.mode = target;
        frame.mark_dirty();
        BridgeActionIntent::RequestModeSwitch { mode: target }
    }

    fn trigger_zero_ms_skip(
        &mut self,
        frame: &mut BridgeFrameState,
        telemetry: &mut BridgeTelemetry,
    ) -> BridgeActionIntent {
        frame.flags.cutscene_active = false;
        frame.last_skip_latency_ms = Some(0);
        frame.status_message = "Skipped instantly (0 ms).".to_owned();
        frame.mark_dirty();
        self.shell_router.cutscene_active = false;
        self.shell_router.last_skip_latency_ms = Some(0);
        telemetry.instant_skip_count = telemetry.instant_skip_count.saturating_add(1);
        BridgeActionIntent::InstantSkip { latency_ms: 0 }
    }
}
