//! Kinetic UI theme integration, harmonic spring hover/open choreography,
//! `REDUCED_MOTION` instant 0 ms settle support, and structured UI SFX cues.

use bevy::ecs::message::Message;
use bevy::ecs::resource::Resource;
use bevy_kinetic_ui::{
    KineticPalette, KineticThemePreset, KineticThemeStyle, MotionMode, SpringParams, SpringScalar,
    UiSfxEvent, UiSfxKind,
};
use serde::{Deserialize, Serialize};

/// Structured audio cue kind emitted by Lapidary Bench, Satchel HUD, and Ante modal flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LapidarySfxCueKind {
    /// Mineral species selector changed.
    BenchMineralSelect,
    /// Facet cut preset selector changed.
    BenchCutSelect,
    /// Intaglio preview tier changed.
    BenchIntaglioPreview,
    /// Card successfully minted at the Lapidary Bench.
    BenchMintSuccess,
    /// Bench mint blocked by fail-closed safety rule.
    BenchMintBlocked,
    /// Mineral lot moved between satchel and safe pocket.
    SatchelTransfer,
    /// Satchel extracted safely into secured vault stash.
    SatchelExtract,
    /// Raid wipe or raccoon betrayal alert triggered.
    SatchelWipeAlert,
    /// Ante wager modal opened.
    AnteModalOpen,
    /// Ante enforcement mode changed.
    AnteEnforcementChange,
    /// Seat opt-in consent checkbox toggled.
    AnteConsentToggle,
    /// Attempted to stake a soulbound starter card (blocked).
    AnteSoulboundBlocked,
    /// Unanimous ante proposal locked atomically into escrow.
    AnteLocked,
    /// Ante proposal declined and modal closed.
    AnteDeclined,
    /// Kinetic UI hover spring triggered.
    KineticHover,
    /// Kinetic UI panel open/close spring triggered.
    KineticPanelToggle,
}

impl LapidarySfxCueKind {
    /// Maps this domain cue to its matching `bevy-kinetic-ui` cue family.
    #[must_use]
    pub const fn to_kinetic_kind(self) -> UiSfxKind {
        match self {
            Self::BenchMineralSelect
            | Self::BenchCutSelect
            | Self::BenchIntaglioPreview
            | Self::AnteConsentToggle
            | Self::AnteEnforcementChange
            | Self::KineticHover => UiSfxKind::HoverTick,
            Self::SatchelTransfer | Self::AnteModalOpen | Self::KineticPanelToggle => {
                UiSfxKind::TabWhip
            }
            Self::BenchMintSuccess | Self::SatchelExtract | Self::AnteLocked => {
                UiSfxKind::ConfirmSlash
            }
            Self::AnteDeclined => UiSfxKind::BackCancel,
            Self::BenchMintBlocked | Self::SatchelWipeAlert | Self::AnteSoulboundBlocked => {
                UiSfxKind::FlashInvert
            }
        }
    }
}

/// Maximum safe frame delta accepted by Lapidary kinetic UI springs (seconds).
pub const MAX_KINETIC_DT_SECS: f32 = 0.25;

/// Maximum pending SFX cues retained before oldest entries drop.
pub const MAX_PENDING_LAPIDARY_CUES: usize = 64;

/// Structured UI SFX cue emitted as a Bevy message and bridged to `UiSfxEvent`.
#[derive(Message, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LapidaryUiSfxCue {
    /// Domain-specific cue identifier.
    pub cue_kind: LapidarySfxCueKind,
    /// Corresponding `bevy-kinetic-ui` cue kind.
    pub kinetic_kind: UiSfxKind,
    /// Stereo pan clamped to `[-1.0, 1.0]`.
    pub pan: f32,
    /// Normalized intensity clamped to `[0.0, 1.0]`.
    pub intensity: f32,
    /// Concise ASCII cue label for telemetry or audio routing.
    pub label: String,
}

impl LapidaryUiSfxCue {
    /// Constructs a sanitized SFX cue clamping pan and intensity to valid ranges.
    #[must_use]
    pub fn new(
        cue_kind: LapidarySfxCueKind,
        pan: f32,
        intensity: f32,
        label: impl Into<String>,
    ) -> Self {
        let kinetic_kind = cue_kind.to_kinetic_kind();
        let sanitized = UiSfxEvent::new(kinetic_kind, pan, intensity);
        Self {
            cue_kind,
            kinetic_kind,
            pan: sanitized.pan,
            intensity: sanitized.intensity,
            label: crate::sanitize_ascii_bounded(&label.into()),
        }
    }

    /// Converts this cue into the upstream `bevy-kinetic-ui` `UiSfxEvent` message.
    #[must_use]
    pub fn to_ui_sfx_event(&self) -> UiSfxEvent {
        UiSfxEvent::new(self.kinetic_kind, self.pan, self.intensity)
    }
}

/// Resource driving `bevy-kinetic-ui` analytical spring hover/open transitions,
/// reduced-motion instant settles, and queued SFX cues.
#[derive(Resource, Debug, Clone)]
pub struct LapidaryKineticState {
    /// Active clean-room kinetic theme style.
    pub style: KineticThemeStyle,
    /// Active preset quantitative parameters.
    pub preset: KineticThemePreset,
    /// Motion accessibility mode (`ReducedMotion` forces 0 ms instant settles).
    pub motion_mode: MotionMode,
    /// Target open state for the Lapidary Bench overlay panel.
    pub panel_open: bool,
    /// Target open state for the Ante Wager modal overlay.
    pub ante_modal_open: bool,
    /// Currently hovered control identifier, if any.
    pub hovered_control: Option<String>,
    /// Analytical harmonic spring for bench panel open/close (`0.0`..=`1.0`).
    pub open_spring: SpringScalar,
    /// Analytical harmonic spring for control hover lift (`0.0`..=`1.0`).
    pub hover_spring: SpringScalar,
    /// Analytical harmonic spring for ante modal visibility (`0.0`..=`1.0`).
    pub ante_modal_spring: SpringScalar,
    /// Duration of the last transition step in milliseconds (`0.0` under reduced motion).
    pub last_step_ms: f32,
    /// Color palette copied from the active preset.
    pub palette: KineticPalette,
    /// Pending cues drained each `Update` tick into Bevy message channels.
    pending_cues: Vec<LapidaryUiSfxCue>,
}

impl Default for LapidaryKineticState {
    fn default() -> Self {
        Self::new(KineticThemeStyle::StickerOrbit, MotionMode::Standard, true)
    }
}

impl LapidaryKineticState {
    /// Creates kinetic UI state configured for `style`, `motion_mode`, and initial panel open state.
    #[must_use]
    pub fn new(
        style: KineticThemeStyle,
        motion_mode: MotionMode,
        initial_panel_open: bool,
    ) -> Self {
        let preset = style.preset();
        let spring_params = SpringParams::from_overshoot_and_settle_ms(
            preset.target_overshoot_ratio,
            preset.orbit_duration_ms,
        );
        let initial_open = if initial_panel_open { 1.0 } else { 0.0 };
        Self {
            style,
            preset,
            motion_mode,
            panel_open: initial_panel_open,
            ante_modal_open: false,
            hovered_control: None,
            open_spring: SpringScalar::new(initial_open, spring_params),
            hover_spring: SpringScalar::new(
                0.0,
                SpringParams::critically_damped(preset.brush_sweep_ms),
            ),
            ante_modal_spring: SpringScalar::new(0.0, spring_params),
            last_step_ms: 0.0,
            palette: preset.palette,
            pending_cues: Vec::new(),
        }
    }

    /// Switches the active kinetic theme preset and retunes spring physics.
    pub fn set_style(&mut self, style: KineticThemeStyle) {
        let preset = style.preset();
        let spring_params = SpringParams::from_overshoot_and_settle_ms(
            preset.target_overshoot_ratio,
            preset.orbit_duration_ms,
        );
        self.style = style;
        self.preset = preset;
        self.palette = preset.palette;
        self.open_spring.params = spring_params;
        self.ante_modal_spring.params = spring_params;
        self.hover_spring.params = SpringParams::critically_damped(preset.brush_sweep_ms);
    }

    /// Updates motion accessibility mode. Switching to `ReducedMotion` snaps all springs in 0 ms.
    pub fn set_motion_mode(&mut self, mode: MotionMode) {
        self.motion_mode = mode;
        if mode.is_reduced() {
            self.open_spring
                .snap_to(if self.panel_open { 1.0 } else { 0.0 });
            self.ante_modal_spring
                .snap_to(if self.ante_modal_open { 1.0 } else { 0.0 });
            self.hover_spring
                .snap_to(if self.hovered_control.is_some() {
                    1.0
                } else {
                    0.0
                });
            self.last_step_ms = 0.0;
        }
    }

    /// Updates the Lapidary Bench panel target state and queues a toggle cue.
    pub fn set_panel_open(&mut self, open: bool) {
        if self.panel_open == open {
            return;
        }
        self.panel_open = open;
        self.open_spring
            .set_target(if open { 1.0 } else { 0.0 }, self.motion_mode);
        if self.motion_mode.is_reduced() {
            self.last_step_ms = 0.0;
        }
        self.push_cue(LapidaryUiSfxCue::new(
            LapidarySfxCueKind::KineticPanelToggle,
            if open { 0.15 } else { -0.15 },
            0.65,
            if open { "bench_open" } else { "bench_close" },
        ));
    }

    /// Updates the Ante Wager modal target visibility spring.
    pub fn set_ante_modal_open(&mut self, open: bool) {
        if self.ante_modal_open == open {
            return;
        }
        self.ante_modal_open = open;
        self.ante_modal_spring
            .set_target(if open { 1.0 } else { 0.0 }, self.motion_mode);
        if self.motion_mode.is_reduced() {
            self.last_step_ms = 0.0;
        }
    }

    /// Updates the hovered UI control and animates the hover spring.
    pub fn set_hovered_control(&mut self, control: Option<String>) {
        if self.hovered_control == control {
            return;
        }
        let now_hovering = control.is_some();
        self.hovered_control = control.clone();
        self.hover_spring
            .set_target(if now_hovering { 1.0 } else { 0.0 }, self.motion_mode);
        if self.motion_mode.is_reduced() {
            self.last_step_ms = 0.0;
        }
        if let Some(name) = control {
            self.push_cue(LapidaryUiSfxCue::new(
                LapidarySfxCueKind::KineticHover,
                0.0,
                0.45,
                format!("hover:{name}"),
            ));
        }
    }

    /// Advances all kinetic UI springs by `dt_secs` (or snaps instantaneously in 0 ms when reduced).
    pub fn tick(&mut self, dt_secs: f32) {
        if self.motion_mode.is_reduced() {
            let _ = self.open_spring.step(0.0, self.motion_mode);
            let _ = self.hover_spring.step(0.0, self.motion_mode);
            let _ = self.ante_modal_spring.step(0.0, self.motion_mode);
            self.last_step_ms = 0.0;
            return;
        }
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return;
        }
        let safe_dt = dt_secs.min(MAX_KINETIC_DT_SECS);
        let _ = self.open_spring.step(safe_dt, self.motion_mode);
        let _ = self.hover_spring.step(safe_dt, self.motion_mode);
        let _ = self.ante_modal_spring.step(safe_dt, self.motion_mode);
        self.last_step_ms = safe_dt * 1000.0;
    }

    /// Returns `true` when every spring channel has settled within the default tolerance.
    #[must_use]
    pub fn all_springs_settled(&self) -> bool {
        self.open_spring.is_settled_default()
            && self.hover_spring.is_settled_default()
            && self.ante_modal_spring.is_settled_default()
    }

    /// Enqueues a structured UI SFX cue to be drained by the ECS update system.
    pub fn push_cue(&mut self, cue: LapidaryUiSfxCue) {
        // Under reduced motion, avoid startling flash-invert transients.
        if self.motion_mode.is_reduced() && cue.kinetic_kind == UiSfxKind::FlashInvert {
            let softened = LapidaryUiSfxCue::new(
                cue.cue_kind,
                cue.pan,
                (cue.intensity * 0.45).min(0.45),
                cue.label,
            );
            let mut adjusted = softened;
            adjusted.kinetic_kind = UiSfxKind::HoverTick;
            self.pending_cues.push(adjusted);
            let overflow = self
                .pending_cues
                .len()
                .saturating_sub(MAX_PENDING_LAPIDARY_CUES);
            if overflow > 0 {
                self.pending_cues.drain(..overflow);
            }
            return;
        }
        self.pending_cues.push(cue);
        let overflow = self
            .pending_cues
            .len()
            .saturating_sub(MAX_PENDING_LAPIDARY_CUES);
        if overflow > 0 {
            self.pending_cues.drain(..overflow);
        }
    }

    /// Drains all queued UI SFX cues emitted since the previous tick.
    pub fn drain_cues(&mut self) -> Vec<LapidaryUiSfxCue> {
        std::mem::take(&mut self.pending_cues)
    }

    /// Returns the horizontal panel shear factor (`tan(panel_skew_deg)`).
    #[must_use]
    pub fn panel_skew_factor(&self) -> f32 {
        self.preset.panel_skew_factor()
    }
}
