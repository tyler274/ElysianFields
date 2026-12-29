//! State-driven 3D menu camera shots, `(FromTab, ToTab)` transition table, and
//! headless-safe ECS choreographer.

use std::collections::BTreeMap;

use bevy::ecs::message::MessageWriter;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Res, ResMut};
use bevy::time::Time;
use serde::{Deserialize, Serialize};

use crate::events::{UiSfxEvent, UiSfxKind};
use crate::spring::{
    SpringParams, SpringScalar, cubic_bezier_eval, exp_ease_out, shortest_angle_delta_deg,
};
use crate::theme::{KineticThemePreset, KineticThemeStyle, MotionMode};

/// Canonical top-level menu destinations participating in camera choreography.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum MenuTabId {
    /// Root pause / landing screen framing the primary 3D subject.
    #[default]
    Root,
    /// Medium 3/4 front character/deck statistics overview.
    Stats,
    /// Push-in low-angle Dutch action/skill inspection view.
    Skills,
    /// Rear/side spring-overshoot equipment or loadout orbit view.
    Equipment,
    /// Broad inventory / collection shelf view.
    Inventory,
    /// Lore / codex / data reference reading view.
    Codex,
    /// Minimal distraction settings and accessibility controls.
    Settings,
}

impl MenuTabId {
    /// All seven built-in menu destinations.
    pub const ALL: [Self; 7] = [
        Self::Root,
        Self::Stats,
        Self::Skills,
        Self::Equipment,
        Self::Inventory,
        Self::Codex,
        Self::Settings,
    ];
}

/// Complete parametric camera framing snapshot for a menu state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CameraShot {
    /// Horizontal orbit yaw around the subject in degrees (`0.0` front).
    pub orbit_yaw_deg: f32,
    /// Vertical camera elevation pitch in degrees (negative = low angle looking up).
    pub pitch_deg: f32,
    /// Camera Dutch roll angle around the forward view axis in degrees.
    pub roll_deg: f32,
    /// Vertical field of view in degrees.
    pub fov_deg: f32,
    /// Distance from camera to subject focus pivot.
    pub focus_distance: f32,
    /// Horizontal screen-space framing offset for the subject (`0.0` center, `+0.55` right).
    pub subject_screen_offset_x: f32,
}

impl Default for CameraShot {
    fn default() -> Self {
        Self {
            orbit_yaw_deg: 0.0,
            pitch_deg: 4.0,
            roll_deg: 0.0,
            fov_deg: 42.0,
            focus_distance: 3.4,
            subject_screen_offset_x: 0.22,
        }
    }
}

/// Curve family governing interpolation when a transition is not purely spring-driven.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum TransitionCurveKind {
    /// Normalized exponential ease-out (`sharpness` parameter).
    ExpEaseOut {
        /// Decay sharpness; higher values front-load velocity.
        sharpness: f32,
    },
    /// Cubic Bezier timing curve `(p1x, p1y, p2x, p2y)`.
    CubicBezier {
        /// First control point X (`0..1`).
        p1x: f32,
        /// First control point Y.
        p1y: f32,
        /// Second control point X (`0..1`).
        p2x: f32,
        /// Second control point Y.
        p2y: f32,
    },
    /// Analytical harmonic oscillator (supports critically damped and underdamped overshoot).
    UnderdampedSpring,
}

/// Origin-dependent transition choreography specification for a `(from, to)` tab pair.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PoseTransitionSpec {
    /// Starting tab state.
    pub from: MenuTabId,
    /// Destination tab state.
    pub to: MenuTabId,
    /// Interpolation curve family.
    pub curve: TransitionCurveKind,
    /// Target camera move duration in milliseconds.
    pub duration_ms: f32,
    /// Harmonic spring parameters used for `UnderdampedSpring` and velocity continuity.
    pub spring: SpringParams,
    /// Diagonal screen wipe slant in degrees.
    pub wipe_angle_deg: f32,
    /// Screen wipe duration in milliseconds.
    pub wipe_duration_ms: f32,
    /// Audio cue family emitted when this transition starts.
    pub sfx_kind: UiSfxKind,
    /// Stereo pan in `[-1.0, 1.0]`.
    pub sfx_pan: f32,
    /// Audio cue intensity in `[0.0, 1.0]`.
    pub sfx_intensity: f32,
    /// Whether this transition triggers the preset's confirm inversion flash.
    pub triggers_flash_invert: bool,
}

/// Lookup table mapping every `(FromTab, ToTab)` pair to its landing shot and
/// origin-dependent whip/orbit transition curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuPoseTransitionTable {
    /// Style archetype backing default shots and timings.
    pub style: KineticThemeStyle,
    /// Canonical landing camera shot per tab.
    pub landing_shots: BTreeMap<MenuTabId, CameraShot>,
    /// Explicit origin-dependent transitions keyed by `(from, to)`.
    pub transitions: BTreeMap<(MenuTabId, MenuTabId), PoseTransitionSpec>,
    /// Fallback transition curve duration when a pair uses default synthesis.
    pub default_duration_ms: f32,
    /// Fallback diagonal wipe angle in degrees.
    pub default_wipe_angle_deg: f32,
    /// Fallback wipe duration in milliseconds.
    pub default_wipe_duration_ms: f32,
    /// Fallback spring parameters.
    pub default_spring: SpringParams,
}

impl MenuPoseTransitionTable {
    /// Build a complete default pose table tailored to `preset`.
    #[must_use]
    pub fn for_preset(preset: &KineticThemePreset) -> Self {
        let mut landing_shots = BTreeMap::new();
        let right = preset.subject_screen_offset_x;

        landing_shots.insert(
            MenuTabId::Root,
            CameraShot {
                orbit_yaw_deg: 0.0,
                pitch_deg: 3.0,
                roll_deg: preset.root_camera_roll_deg,
                fov_deg: 44.0,
                focus_distance: 3.8,
                subject_screen_offset_x: right,
            },
        );
        // Medium 3/4 front stats shot.
        landing_shots.insert(
            MenuTabId::Stats,
            CameraShot {
                orbit_yaw_deg: 32.0,
                pitch_deg: 5.0,
                roll_deg: 0.0,
                fov_deg: 40.0,
                focus_distance: 3.0,
                subject_screen_offset_x: -0.25,
            },
        );
        // Push-in low-angle Dutch skill shot.
        landing_shots.insert(
            MenuTabId::Skills,
            CameraShot {
                orbit_yaw_deg: -18.0,
                pitch_deg: -8.5,
                roll_deg: preset.skill_shot_roll_deg,
                fov_deg: 34.0,
                focus_distance: 2.25,
                subject_screen_offset_x: 0.28,
            },
        );
        // Rear/side spring-overshoot equipment orbit (135..150 deg for StickerOrbit).
        landing_shots.insert(
            MenuTabId::Equipment,
            CameraShot {
                orbit_yaw_deg: preset.equipment_orbit_yaw_deg,
                pitch_deg: 8.0,
                roll_deg: -2.5,
                fov_deg: 38.0,
                focus_distance: 2.65,
                subject_screen_offset_x: -0.18,
            },
        );
        landing_shots.insert(
            MenuTabId::Inventory,
            CameraShot {
                orbit_yaw_deg: -58.0,
                pitch_deg: 11.0,
                roll_deg: -1.5,
                fov_deg: 46.0,
                focus_distance: 3.6,
                subject_screen_offset_x: -0.32,
            },
        );
        landing_shots.insert(
            MenuTabId::Codex,
            CameraShot {
                orbit_yaw_deg: 22.0,
                pitch_deg: 2.0,
                roll_deg: 0.0,
                fov_deg: 38.0,
                focus_distance: 3.2,
                subject_screen_offset_x: 0.42,
            },
        );
        landing_shots.insert(
            MenuTabId::Settings,
            CameraShot {
                orbit_yaw_deg: -8.0,
                pitch_deg: 0.0,
                roll_deg: 0.0,
                fov_deg: 45.0,
                focus_distance: 4.1,
                subject_screen_offset_x: 0.48,
            },
        );

        let orbit_spring = SpringParams::from_overshoot_and_settle_ms(
            preset.target_overshoot_ratio,
            preset.orbit_duration_ms,
        );
        let crisp_spring = SpringParams::critically_damped(preset.wipe_duration_ms);
        let flash_enabled = preset.confirm_flash_frames > 0;

        let mut transitions = BTreeMap::new();

        // Populate explicit origin-dependent pairs for key navigation routes so the
        // whip curve, slant, duration, and SFX pan depend on BOTH origin and target.
        let mut insert_pair = |spec: PoseTransitionSpec| {
            let _prev = transitions.insert((spec.from, spec.to), spec);
        };

        // Root -> Stats: snappy front-3/4 reveal.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Root,
            to: MenuTabId::Stats,
            curve: TransitionCurveKind::ExpEaseOut { sharpness: 5.5 },
            duration_ms: preset.wipe_duration_ms.max(120.0),
            spring: crisp_spring,
            wipe_angle_deg: preset.diagonal_split_deg,
            wipe_duration_ms: preset.wipe_duration_ms,
            sfx_kind: UiSfxKind::ConfirmSlash,
            sfx_pan: -0.25,
            sfx_intensity: 0.72,
            triggers_flash_invert: flash_enabled,
        });

        // Root -> Equipment: full spring-overshoot rear/side orbit sweep.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Root,
            to: MenuTabId::Equipment,
            curve: TransitionCurveKind::UnderdampedSpring,
            duration_ms: preset.orbit_duration_ms,
            spring: orbit_spring,
            wipe_angle_deg: -preset.diagonal_split_deg,
            wipe_duration_ms: preset.wipe_duration_ms,
            sfx_kind: UiSfxKind::TabWhip,
            sfx_pan: UiSfxEvent::pan_from_yaw_delta(preset.equipment_orbit_yaw_deg),
            sfx_intensity: 0.9,
            triggers_flash_invert: flash_enabled,
        });

        // Stats -> Equipment: tighter lateral arc from 3/4 front into rear orbit.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Stats,
            to: MenuTabId::Equipment,
            curve: TransitionCurveKind::CubicBezier {
                p1x: 0.16,
                p1y: 1.0,
                p2x: 0.3,
                p2y: 1.06,
            },
            duration_ms: (preset.orbit_duration_ms * 0.88).max(150.0),
            spring: orbit_spring,
            wipe_angle_deg: preset.diagonal_split_deg + 4.0,
            wipe_duration_ms: preset.wipe_duration_ms * 0.9,
            sfx_kind: UiSfxKind::TabWhip,
            sfx_pan: 0.62,
            sfx_intensity: 0.78,
            triggers_flash_invert: false,
        });

        // Skills -> Equipment: dramatic low-to-rear reversal whip with stronger pan.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Skills,
            to: MenuTabId::Equipment,
            curve: TransitionCurveKind::UnderdampedSpring,
            duration_ms: (preset.orbit_duration_ms * 1.05).min(320.0),
            spring: SpringParams::from_overshoot_and_settle_ms(
                (preset.target_overshoot_ratio + 0.01).min(0.08),
                preset.orbit_duration_ms,
            ),
            wipe_angle_deg: -(preset.diagonal_split_deg + 6.0),
            wipe_duration_ms: preset.wipe_duration_ms,
            sfx_kind: UiSfxKind::TabWhip,
            sfx_pan: 0.88,
            sfx_intensity: 0.95,
            triggers_flash_invert: flash_enabled,
        });

        // Stats -> Skills: aggressive push-in Dutch drop.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Stats,
            to: MenuTabId::Skills,
            curve: TransitionCurveKind::CubicBezier {
                p1x: 0.12,
                p1y: 0.92,
                p2x: 0.24,
                p2y: 1.0,
            },
            duration_ms: (preset.brush_sweep_ms * 0.92).max(120.0),
            spring: crisp_spring,
            wipe_angle_deg: preset.diagonal_split_deg * 0.85,
            wipe_duration_ms: preset.brush_sweep_ms,
            sfx_kind: UiSfxKind::TabWhip,
            sfx_pan: -0.36,
            sfx_intensity: 0.82,
            triggers_flash_invert: false,
        });

        // Equipment -> Root: back-cancel unwind.
        insert_pair(PoseTransitionSpec {
            from: MenuTabId::Equipment,
            to: MenuTabId::Root,
            curve: TransitionCurveKind::ExpEaseOut { sharpness: 4.8 },
            duration_ms: preset.orbit_duration_ms * 0.85,
            spring: crisp_spring,
            wipe_angle_deg: -preset.diagonal_split_deg,
            wipe_duration_ms: preset.wipe_duration_ms,
            sfx_kind: UiSfxKind::BackCancel,
            sfx_pan: -0.55,
            sfx_intensity: 0.6,
            triggers_flash_invert: false,
        });

        Self {
            style: preset.style,
            landing_shots,
            transitions,
            default_duration_ms: preset.orbit_duration_ms,
            default_wipe_angle_deg: preset.diagonal_split_deg,
            default_wipe_duration_ms: preset.wipe_duration_ms,
            default_spring: orbit_spring,
        }
    }

    /// Look up the landing camera shot for `tab`.
    #[must_use]
    pub fn landing_shot(&self, tab: MenuTabId) -> CameraShot {
        self.landing_shots.get(&tab).copied().unwrap_or_default()
    }

    /// Resolve the origin-dependent transition spec between `from` and `to`.
    #[must_use]
    pub fn lookup(&self, from: MenuTabId, to: MenuTabId) -> PoseTransitionSpec {
        if let Some(spec) = self.transitions.get(&(from, to)) {
            return *spec;
        }
        let from_shot = self.landing_shot(from);
        let to_shot = self.landing_shot(to);
        let yaw_delta = shortest_angle_delta_deg(from_shot.orbit_yaw_deg, to_shot.orbit_yaw_deg);
        let sfx_kind = if to == MenuTabId::Root {
            UiSfxKind::BackCancel
        } else {
            UiSfxKind::TabWhip
        };
        PoseTransitionSpec {
            from,
            to,
            curve: if self.style == KineticThemeStyle::StickerOrbit {
                TransitionCurveKind::UnderdampedSpring
            } else {
                TransitionCurveKind::ExpEaseOut { sharpness: 5.0 }
            },
            duration_ms: self.default_duration_ms,
            spring: self.default_spring,
            wipe_angle_deg: if yaw_delta >= 0.0 {
                self.default_wipe_angle_deg
            } else {
                -self.default_wipe_angle_deg
            },
            wipe_duration_ms: self.default_wipe_duration_ms,
            sfx_kind,
            sfx_pan: UiSfxEvent::pan_from_yaw_delta(yaw_delta),
            sfx_intensity: 0.65,
            triggers_flash_invert: false,
        }
    }
}

const MAX_PENDING_SFX: usize = 64;

/// Active transition runtime state inside [`CameraChoreographer`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct ActiveTransition {
    spec: PoseTransitionSpec,
    start_shot: CameraShot,
    target_shot: CameraShot,
    elapsed_ms: f32,
}

/// Headless-safe ECS resource & component orchestrating camera shots, spring channels,
/// diagonal wipe progress, confirm inversion flashes, and SFX cue emission.
#[derive(Resource, Debug, Clone)]
pub struct CameraChoreographer {
    /// Active visual/kinetic theme preset.
    pub preset: KineticThemePreset,
    /// Origin-dependent transition pose lookup table.
    pub pose_table: MenuPoseTransitionTable,
    /// Global motion accessibility mode.
    pub motion_mode: MotionMode,
    /// Currently active destination tab.
    pub active_tab: MenuTabId,
    /// Previous tab before the last navigation request.
    pub previous_tab: MenuTabId,
    /// Current screen wipe progress in `[0.0, 1.0]`.
    pub wipe_progress: f32,
    /// Remaining rendered frames for the confirm inversion flash.
    pub flash_frames_remaining: u8,
    /// Pending audio events generated outside an ECS system (drained by plugin system).
    pending_sfx: Vec<UiSfxEvent>,
    yaw: SpringScalar,
    pitch: SpringScalar,
    roll: SpringScalar,
    fov: SpringScalar,
    distance: SpringScalar,
    offset_x: SpringScalar,
    active_transition: Option<ActiveTransition>,
}

impl Default for CameraChoreographer {
    fn default() -> Self {
        Self::new(
            KineticThemeStyle::StickerOrbit.preset(),
            MotionMode::Standard,
        )
    }
}

impl CameraChoreographer {
    /// Construct a choreographer starting at rest on [`MenuTabId::Root`].
    #[must_use]
    pub fn new(preset: KineticThemePreset, motion_mode: MotionMode) -> Self {
        let pose_table = MenuPoseTransitionTable::for_preset(&preset);
        let start = pose_table.landing_shot(MenuTabId::Root);
        let spring = pose_table.default_spring;
        Self {
            preset,
            pose_table,
            motion_mode,
            active_tab: MenuTabId::Root,
            previous_tab: MenuTabId::Root,
            wipe_progress: 1.0,
            flash_frames_remaining: 0,
            pending_sfx: Vec::new(),
            yaw: SpringScalar::new(start.orbit_yaw_deg, spring),
            pitch: SpringScalar::new(start.pitch_deg, spring),
            roll: SpringScalar::new(start.roll_deg, spring),
            fov: SpringScalar::new(start.fov_deg, spring),
            distance: SpringScalar::new(start.focus_distance, spring),
            offset_x: SpringScalar::new(start.subject_screen_offset_x, spring),
            active_transition: None,
        }
    }

    /// Return the current interpolated camera shot snapshot.
    #[must_use]
    pub fn current_shot(&self) -> CameraShot {
        CameraShot {
            orbit_yaw_deg: self.yaw.value,
            pitch_deg: self.pitch.value,
            roll_deg: self.roll.value,
            fov_deg: self.fov.value,
            focus_distance: self.distance.value,
            subject_screen_offset_x: self.offset_x.value,
        }
    }

    /// Return the active transition's wipe angle in degrees (or preset default at rest).
    #[must_use]
    pub fn active_wipe_angle_deg(&self) -> f32 {
        self.active_transition
            .map_or(self.preset.diagonal_split_deg, |tr| tr.spec.wipe_angle_deg)
    }

    /// Returns `true` when the confirm inversion flash should display on this frame.
    #[must_use]
    pub const fn is_flash_inverted(&self) -> bool {
        self.flash_frames_remaining > 0 && !self.motion_mode.is_reduced()
    }

    /// Normalized flash intensity (`0.0` or `1.0`).
    #[must_use]
    pub const fn flash_intensity(&self) -> f32 {
        if self.is_flash_inverted() { 1.0 } else { 0.0 }
    }

    /// Switch theme preset and rebuild the pose table without dropping current position.
    pub fn set_preset(&mut self, preset: KineticThemePreset) {
        self.pose_table = MenuPoseTransitionTable::for_preset(&preset);
        self.preset = preset;
    }

    /// Update motion accessibility mode. Switching to `ReducedMotion` snaps immediately.
    pub fn set_motion_mode(&mut self, motion_mode: MotionMode) {
        self.motion_mode = motion_mode;
        if motion_mode.is_reduced() {
            let target = self.pose_table.landing_shot(self.active_tab);
            self.snap_to_shot(target);
            self.wipe_progress = 1.0;
            self.flash_frames_remaining = 0;
            self.active_transition = None;
        }
    }

    /// Immediately snap all camera channels to `shot` with zero velocity.
    pub fn snap_to_shot(&mut self, shot: CameraShot) {
        self.yaw.snap_to(shot.orbit_yaw_deg);
        self.pitch.snap_to(shot.pitch_deg);
        self.roll.snap_to(shot.roll_deg);
        self.fov.snap_to(shot.fov_deg);
        self.distance.snap_to(shot.focus_distance);
        self.offset_x.snap_to(shot.subject_screen_offset_x);
    }

    /// Request a state-dependent navigation transition to `to_tab`.
    ///
    /// Returns the emitted [`UiSfxEvent`] (and queues a copy for ECS message draining).
    pub fn request_transition(&mut self, to_tab: MenuTabId) -> Option<UiSfxEvent> {
        if to_tab == self.active_tab {
            return None;
        }
        let from_tab = self.active_tab;
        let spec = self.pose_table.lookup(from_tab, to_tab);
        let start_shot = self.current_shot();
        let raw_target = self.pose_table.landing_shot(to_tab);
        let yaw_delta =
            shortest_angle_delta_deg(start_shot.orbit_yaw_deg, raw_target.orbit_yaw_deg);
        let target_shot = CameraShot {
            orbit_yaw_deg: start_shot.orbit_yaw_deg + yaw_delta,
            ..raw_target
        };

        self.previous_tab = from_tab;
        self.active_tab = to_tab;

        let sfx = UiSfxEvent::new(spec.sfx_kind, spec.sfx_pan, spec.sfx_intensity);
        if self.pending_sfx.len() >= MAX_PENDING_SFX {
            let excess = self.pending_sfx.len() - MAX_PENDING_SFX + 1;
            self.pending_sfx.drain(0..excess);
        }
        self.pending_sfx.push(sfx);

        if self.motion_mode.is_reduced() {
            self.snap_to_shot(target_shot);
            self.wipe_progress = 1.0;
            self.flash_frames_remaining = 0;
            self.active_transition = None;
            return Some(sfx);
        }

        self.yaw.params = spec.spring;
        self.pitch.params = spec.spring;
        self.roll.params = spec.spring;
        self.fov.params = spec.spring;
        self.distance.params = spec.spring;
        self.offset_x.params = spec.spring;

        self.yaw
            .set_target(target_shot.orbit_yaw_deg, self.motion_mode);
        self.pitch
            .set_target(target_shot.pitch_deg, self.motion_mode);
        self.roll.set_target(target_shot.roll_deg, self.motion_mode);
        self.fov.set_target(target_shot.fov_deg, self.motion_mode);
        self.distance
            .set_target(target_shot.focus_distance, self.motion_mode);
        self.offset_x
            .set_target(target_shot.subject_screen_offset_x, self.motion_mode);

        self.wipe_progress = 0.0;
        if spec.triggers_flash_invert && self.preset.confirm_flash_frames > 0 {
            self.flash_frames_remaining = self.preset.confirm_flash_frames;
            if self.pending_sfx.len() >= MAX_PENDING_SFX {
                let excess = self.pending_sfx.len() - MAX_PENDING_SFX + 1;
                self.pending_sfx.drain(0..excess);
            }
            self.pending_sfx
                .push(UiSfxEvent::new(UiSfxKind::FlashInvert, 0.0, 0.85));
        }

        self.active_transition = Some(ActiveTransition {
            spec,
            start_shot,
            target_shot,
            elapsed_ms: 0.0,
        });
        Some(sfx)
    }

    /// Advance camera spring or curve choreography and wipe progress by `dt_secs`.
    pub fn tick(&mut self, dt_secs: f32) {
        if dt_secs <= 0.0 || !dt_secs.is_finite() {
            return;
        }
        if self.flash_frames_remaining > 0 {
            self.flash_frames_remaining -= 1;
        }
        if self.motion_mode.is_reduced() {
            let target = self.active_transition.take().map_or_else(
                || self.pose_table.landing_shot(self.active_tab),
                |tr| tr.target_shot,
            );
            self.snap_to_shot(target);
            self.flash_frames_remaining = 0;
            self.wipe_progress = 1.0;
            return;
        }

        let Some(mut tr) = self.active_transition else {
            return;
        };

        tr.elapsed_ms += dt_secs * 1000.0;
        if !tr.elapsed_ms.is_finite() {
            self.wipe_progress = 1.0;
            self.snap_to_shot(tr.target_shot);
            self.active_transition = None;
            return;
        }
        let wipe_t = (tr.elapsed_ms / tr.spec.wipe_duration_ms.max(1.0)).clamp(0.0, 1.0);
        self.wipe_progress = exp_ease_out(wipe_t, 5.0);

        match tr.spec.curve {
            TransitionCurveKind::UnderdampedSpring => {
                let _ = self.yaw.step(dt_secs, self.motion_mode);
                let _ = self.pitch.step(dt_secs, self.motion_mode);
                let _ = self.roll.step(dt_secs, self.motion_mode);
                let _ = self.fov.step(dt_secs, self.motion_mode);
                let _ = self.distance.step(dt_secs, self.motion_mode);
                let _ = self.offset_x.step(dt_secs, self.motion_mode);

                let settled = self.yaw.is_settled(0.05)
                    && self.pitch.is_settled(0.05)
                    && self.roll.is_settled(0.05)
                    && self.fov.is_settled(0.05)
                    && self.distance.is_settled(0.005)
                    && self.offset_x.is_settled(0.002);
                self.active_transition = if settled && wipe_t >= 1.0 {
                    None
                } else {
                    Some(tr)
                };
            }
            TransitionCurveKind::ExpEaseOut { sharpness } => {
                let t = (tr.elapsed_ms / tr.spec.duration_ms.max(1.0)).clamp(0.0, 1.0);
                let w = exp_ease_out(t, sharpness);
                self.apply_lerp(tr.start_shot, tr.target_shot, w);
                self.active_transition = if t >= 1.0 && wipe_t >= 1.0 {
                    None
                } else {
                    Some(tr)
                };
            }
            TransitionCurveKind::CubicBezier { p1x, p1y, p2x, p2y } => {
                let t = (tr.elapsed_ms / tr.spec.duration_ms.max(1.0)).clamp(0.0, 1.0);
                let w = cubic_bezier_eval(t, p1x, p1y, p2x, p2y);
                self.apply_lerp(tr.start_shot, tr.target_shot, w);
                self.active_transition = if t >= 1.0 && wipe_t >= 1.0 {
                    None
                } else {
                    Some(tr)
                };
            }
        }
    }

    fn apply_lerp(&mut self, from: CameraShot, to: CameraShot, weight: f32) {
        let lerp = |a: f32, b: f32| a + (b - a) * weight;
        self.yaw.value = lerp(from.orbit_yaw_deg, to.orbit_yaw_deg);
        self.pitch.value = lerp(from.pitch_deg, to.pitch_deg);
        self.roll.value = lerp(from.roll_deg, to.roll_deg);
        self.fov.value = lerp(from.fov_deg, to.fov_deg);
        self.distance.value = lerp(from.focus_distance, to.focus_distance);
        self.offset_x.value = lerp(from.subject_screen_offset_x, to.subject_screen_offset_x);
    }

    /// Drain queued SFX events produced since the last tick.
    pub fn drain_sfx(&mut self) -> Vec<UiSfxEvent> {
        std::mem::take(&mut self.pending_sfx)
    }

    /// Returns `true` when no transition is actively advancing.
    #[must_use]
    pub const fn is_idle(&self) -> bool {
        self.active_transition.is_none()
    }
}

/// Headless-safe ECS system stepping [`CameraChoreographer`] and emitting queued [`UiSfxEvent`]s.
pub fn advance_camera_choreography(
    time: Option<Res<Time>>,
    mut choreographer: ResMut<CameraChoreographer>,
    mut sfx_writer: MessageWriter<UiSfxEvent>,
) {
    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    choreographer.tick(dt);
    for event in choreographer.drain_sfx() {
        sfx_writer.write(event);
    }
}
