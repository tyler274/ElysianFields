//! Unified deterministic `MobileTouchShell` orchestrating touch gestures,
//! one-thumb Phase Ring layout, safe-area responsive breakpoints, and
//! thermal/battery adaptive frame pacing.

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::MobileShellError;
use crate::frame_pacer::{
    FramePacerConfig, FramePacerMode, PacerTransition, PowerInput, ThermalFramePacer,
};
use crate::gesture::{GestureConfig, GestureRecognizer, RecognizedGesture, TouchEvent};
use crate::layout::{ResponsiveLayout, ViewportMetrics, compute_responsive_layout};
use crate::phase_ring::{
    Handedness, PhaseRingConfig, PhaseRingHit, PhaseRingLayout, TurnPhaseSlot,
};

/// Action emitted by [`MobileTouchShell::process_touch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellAction {
    /// Touch pressed the central Resolve / Pass Priority ActionHub on the Phase Ring.
    ActionHubPressed,
    /// Touch toggled a turn-phase stop marker on the Phase Ring.
    PhaseStopToggled {
        slot: TurnPhaseSlot,
        stop_enabled: bool,
    },
    /// Touch produced a tabletop gesture.
    Gesture(RecognizedGesture),
}

impl ShellAction {
    /// ASCII-only HUD label describing this semantic shell action.
    #[must_use]
    pub const fn hud_label(&self) -> &'static str {
        match self {
            Self::ActionHubPressed => "RESOLVE",
            Self::PhaseStopToggled { .. } => "PHASE STOP",
            Self::Gesture(gesture) => gesture.hud_label(),
        }
    }
}

/// Complete serializable snapshot of the shell state including its FNV-1a 64-bit digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileTouchShellSnapshot {
    pub state_digest: String,
    pub event_seq: u64,
    pub shell: MobileTouchShell,
}

/// Deterministic mobile touch shell state machine and layout coordinator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MobileTouchShell {
    pub handedness: Handedness,
    pub layout: ResponsiveLayout,
    pub phase_ring: PhaseRingLayout,
    pub gesture_fsm: GestureRecognizer,
    pub frame_pacer: ThermalFramePacer,
    pub event_seq: u64,
    pub active_target_id: Option<String>,
}

impl MobileTouchShell {
    /// Creates a new shell using default gesture, phase-ring, and thermal-pacer configs.
    pub fn new(
        viewport: ViewportMetrics,
        handedness: Handedness,
        user_pacer_pref: FramePacerMode,
    ) -> Result<Self, MobileShellError> {
        Self::with_configs(
            viewport,
            handedness,
            PhaseRingConfig::default(),
            GestureConfig::default(),
            FramePacerConfig::default(),
            user_pacer_pref,
        )
    }

    /// Creates a new shell with explicit validated configurations.
    pub fn with_configs(
        viewport: ViewportMetrics,
        handedness: Handedness,
        ring_config: PhaseRingConfig,
        gesture_config: GestureConfig,
        pacer_config: FramePacerConfig,
        user_pacer_pref: FramePacerMode,
    ) -> Result<Self, MobileShellError> {
        let layout = compute_responsive_layout(viewport, handedness)?;
        let phase_ring = PhaseRingLayout::build(
            layout.phase_ring_bounds,
            handedness,
            ring_config,
            TurnPhaseSlot::Main1,
            &[TurnPhaseSlot::Combat, TurnPhaseSlot::End],
        )?;
        let gesture_fsm = GestureRecognizer::new(gesture_config)?;
        let frame_pacer = ThermalFramePacer::new(pacer_config, user_pacer_pref)?;

        Ok(Self {
            handedness,
            layout,
            phase_ring,
            gesture_fsm,
            frame_pacer,
            event_seq: 0,
            active_target_id: None,
        })
    }

    /// Updates viewport dimensions/insets and recomputes responsive + Phase Ring layouts.
    pub fn resize_viewport(&mut self, viewport: ViewportMetrics) -> Result<(), MobileShellError> {
        let stops = self.phase_ring.enabled_stops();
        let active = self.phase_ring.active_phase;
        let ring_cfg = self.phase_ring.config;
        let layout = compute_responsive_layout(viewport, self.handedness)?;
        let phase_ring = PhaseRingLayout::build(
            layout.phase_ring_bounds,
            self.handedness,
            ring_cfg,
            active,
            &stops,
        )?;
        self.layout = layout;
        self.phase_ring = phase_ring;
        self.event_seq = self.event_seq.saturating_add(1);
        Ok(())
    }

    /// Switches between left- and right-handed ergonomics, mirroring the Phase Ring.
    pub fn set_handedness(&mut self, handedness: Handedness) -> Result<(), MobileShellError> {
        if self.handedness == handedness {
            return Ok(());
        }
        self.handedness = handedness;
        self.resize_viewport(self.layout.viewport)
    }

    /// Processes a single incoming touch event, prioritizing Phase Ring hit zones on touchdown.
    pub fn process_touch(&mut self, event: TouchEvent) -> Option<ShellAction> {
        self.event_seq = self.event_seq.saturating_add(1);

        if let TouchEvent::Down {
            x_px,
            y_px,
            ref target_id,
            ..
        } = event
        {
            if matches!(self.gesture_fsm.phase, crate::gesture::GesturePhase::Idle)
                && let Some(hit) = self.phase_ring.hit_test(x_px, y_px)
            {
                return match hit {
                    PhaseRingHit::ActionHub => Some(ShellAction::ActionHubPressed),
                    PhaseRingHit::Phase(slot) => {
                        let stop_enabled = self.phase_ring.toggle_stop(slot);
                        Some(ShellAction::PhaseStopToggled { slot, stop_enabled })
                    }
                };
            }
            self.active_target_id = Some(target_id.clone());
        }

        let gesture = self.gesture_fsm.handle_event(event)?;
        if let RecognizedGesture::TapInspect { ref target_id, .. }
        | RecognizedGesture::LongPressZoom { ref target_id, .. }
        | RecognizedGesture::DoubleTapTapLand { ref target_id } = gesture
        {
            self.active_target_id = Some(target_id.clone());
        }
        Some(ShellAction::Gesture(gesture))
    }

    /// Marks the given turn phase as active on the Phase Ring.
    pub fn set_active_phase(&mut self, slot: TurnPhaseSlot) {
        self.phase_ring.set_active_phase(slot);
        self.event_seq = self.event_seq.saturating_add(1);
    }

    /// Toggles the stop indicator for `slot` directly.
    pub fn toggle_phase_stop(&mut self, slot: TurnPhaseSlot) -> bool {
        self.event_seq = self.event_seq.saturating_add(1);
        self.phase_ring.toggle_stop(slot)
    }

    /// Updates thermal/battery telemetry and returns any resulting pacing transition.
    pub fn update_power(
        &mut self,
        input: PowerInput,
    ) -> Result<Option<PacerTransition>, MobileShellError> {
        self.event_seq = self.event_seq.saturating_add(1);
        self.frame_pacer.update(input)
    }

    /// Changes the user's preferred frame pacing tier.
    pub fn set_user_pacer_preference(&mut self, mode: FramePacerMode) {
        self.frame_pacer.set_user_preference(mode);
        self.event_seq = self.event_seq.saturating_add(1);
    }

    /// Computes the deterministic lowercase 16-hex-char FNV-1a 64-bit digest of this shell state.
    #[must_use]
    pub fn state_digest(&self) -> String {
        json_digest(self)
    }

    /// Builds a snapshot carrying the shell state and its deterministic digest.
    #[must_use]
    pub fn snapshot(&self) -> MobileTouchShellSnapshot {
        MobileTouchShellSnapshot {
            state_digest: self.state_digest(),
            event_seq: self.event_seq,
            shell: self.clone(),
        }
    }

    /// Serializes this shell state to lossless pretty JSON.
    pub fn to_json(&self) -> Result<String, MobileShellError> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Restores a shell state losslessly from JSON.
    pub fn from_json(json: &str) -> Result<Self, MobileShellError> {
        Ok(serde_json::from_str(json)?)
    }
}
