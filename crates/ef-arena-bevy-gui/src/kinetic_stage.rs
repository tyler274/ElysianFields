//! Live 3D kinetic menu stage and `CameraChoreographer` rig integration.
//!
//! Bridges `bevy-kinetic-ui` into `ef-arena-bevy-gui` in a headless-safe,
//! `wasm32`-clean manner with zero impact on the live tabletop UI or
//! decklist-visibility rules.

use std::f32::consts::{PI, TAU};

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::MessageWriter;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Res, ResMut};
use bevy::math::Vec3;
use bevy::time::Time;
use bevy_kinetic_ui::{
    BevyKineticUiPlugin, CameraChoreographer, CameraShot, KineticThemePreset, KineticThemeStyle,
    MenuPoseTransitionTable, MenuTabId, MotionMode, TransitionCurveKind, UiSfxEvent, UiSfxKind,
};
use ef_arena_gui_state::ArenaScreen;
use serde::{Deserialize, Serialize};

use crate::desktop_hub::DesktopHubTab;
use crate::desktop_hub::DesktopModeHubResource;
use crate::plugin::ArenaGuiSessionResource;

/// Number of holographic cards fanned in the hero stage arc.
pub const CARD_FAN_COUNT: usize = 7;

/// Number of deterministic ambient star motes orbiting the centerpiece ring.
pub const STAR_MOTE_COUNT: usize = 24;

/// Number of stylized play-mode monoliths framed by the `PlayModes` shot.
pub const MODE_MONOLITH_COUNT: usize = 3;

/// Low-angle Dutch roll in degrees for `PlayModes` in `StickerOrbit` and `PunkCutout`.
pub const PLAY_MODES_DUTCH_ROLL_DEG: f32 = 7.5;

/// Steep Dutch roll in degrees for `PlayModes` in `PainterlySerif`.
pub const PLAY_MODES_PAINTERLY_ROLL_DEG: f32 = 30.0;

/// Maximum safe frame delta (seconds) accepted by stage rig animation.
const MAX_RIG_DT_SECS: f32 = 0.25;

/// Maximum safe elapsed animation time (seconds) before capping trigonometric evaluation.
const MAX_RIG_ELAPSED_SECS: f32 = 1.0e6;

/// Maximum buffered [`UiSfxEvent`] cues retained if a caller does not drain every tick.
pub const MAX_PENDING_SFX_EVENTS: usize = 256;

/// Pure-data 3D transform suitable for headless checks and `wasm32` serialization.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StageTransform {
    /// World-space translation `[x, y, z]`.
    pub position: [f32; 3],
    /// Intrinsic Euler rotation in degrees `[pitch_x, yaw_y, roll_z]`.
    pub rotation_deg: [f32; 3],
    /// Non-uniform local scale `[sx, sy, sz]`.
    pub scale: [f32; 3],
}

impl Default for StageTransform {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl StageTransform {
    /// Returns `true` when all position, rotation, and scale components are finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.position.iter().all(|v| v.is_finite())
            && self.rotation_deg.iter().all(|v| v.is_finite())
            && self.scale.iter().all(|v| v.is_finite())
    }
}

/// Game screens mapped to kinetic 3D camera choreography destinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MenuStageScreen {
    /// Dramatic hero 3/4 shot framing the hovering crystal and fanned cards.
    #[default]
    Home,
    /// Sweeping side orbit fanning the deck archetype stack.
    Decks,
    /// Low-angle Dutch tilt framing mode monoliths (`7.5 deg` / `30 deg` in `PainterlySerif`).
    PlayModes,
    /// Tight macro close-up orbit centered on the hovering gemstone pedestal.
    Lapidary,
    /// Moody rim-lit profile depth shot for campaign storytelling.
    Story,
    /// Moody rim-lit profile depth shot for limited draft setup.
    Draft,
    /// Unobstructed overhead tabletop framing for active matches.
    InMatch,
}

impl MenuStageScreen {
    /// All seven stage screens in canonical cycle order.
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::Decks,
        Self::PlayModes,
        Self::Lapidary,
        Self::Story,
        Self::Draft,
        Self::InMatch,
    ];

    /// Maps this game screen to its canonical `bevy_kinetic_ui::MenuTabId`.
    #[must_use]
    pub const fn to_menu_tab(self) -> MenuTabId {
        match self {
            Self::Home => MenuTabId::Root,
            Self::Decks => MenuTabId::Equipment,
            Self::PlayModes => MenuTabId::Skills,
            Self::Lapidary => MenuTabId::Stats,
            Self::Story => MenuTabId::Codex,
            Self::Draft => MenuTabId::Inventory,
            Self::InMatch => MenuTabId::Settings,
        }
    }

    /// Maps a `bevy_kinetic_ui::MenuTabId` back to its corresponding stage screen.
    #[must_use]
    pub const fn from_menu_tab(tab: MenuTabId) -> Self {
        match tab {
            MenuTabId::Root => Self::Home,
            MenuTabId::Equipment => Self::Decks,
            MenuTabId::Skills => Self::PlayModes,
            MenuTabId::Stats => Self::Lapidary,
            MenuTabId::Codex => Self::Story,
            MenuTabId::Inventory => Self::Draft,
            MenuTabId::Settings => Self::InMatch,
        }
    }

    /// Derives the target stage screen from the live Arena screen and Hub overlay tab.
    #[must_use]
    pub const fn from_arena_screen(screen: ArenaScreen, hub_tab: DesktopHubTab) -> Self {
        match screen {
            ArenaScreen::MulliganModal | ArenaScreen::LiveTabletop => Self::InMatch,
            ArenaScreen::Deckbuilder => Self::Decks,
            ArenaScreen::MainMenu | ArenaScreen::MultiplayerLobby | ArenaScreen::MatchSummary => {
                match hub_tab {
                    DesktopHubTab::StoryCampaign => Self::Story,
                    DesktopHubTab::DraftSealed => Self::Draft,
                    DesktopHubTab::CosmeticsPlaymats => Self::Lapidary,
                    DesktopHubTab::DeckVaultAndGoldfish
                    | DesktopHubTab::DeckShareAndDiff
                    | DesktopHubTab::ExpansionPacks
                    | DesktopHubTab::SynergyAndCombos => Self::Decks,
                    DesktopHubTab::MatchmakerAndLadder
                    | DesktopHubTab::RoguelikeAndBetrayal
                    | DesktopHubTab::SideboardBo3 => Self::PlayModes,
                    _ => Self::Home,
                }
            }
        }
    }

    /// Stable ASCII label for diagnostics and UI indicators.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Decks => "Decks",
            Self::PlayModes => "PlayModes",
            Self::Lapidary => "Lapidary",
            Self::Story => "Story",
            Self::Draft => "Draft",
            Self::InMatch => "InMatch",
        }
    }
}

/// User-toggleable kinetic theme style preset resource.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct KineticStyleSelection {
    /// Active visual and kinetic archetype (`PunkCutout`, `PainterlySerif`, `StickerOrbit`).
    pub style: KineticThemeStyle,
}

impl KineticStyleSelection {
    /// Creates a new selection starting on `style`.
    #[must_use]
    pub const fn new(style: KineticThemeStyle) -> Self {
        Self { style }
    }

    /// Returns the active [`KineticThemeStyle`].
    #[must_use]
    pub const fn active(self) -> KineticThemeStyle {
        self.style
    }

    /// Returns the full [`KineticThemePreset`] matching the active style.
    #[must_use]
    pub const fn preset(self) -> KineticThemePreset {
        self.style.preset()
    }

    /// Sets the active style explicitly.
    pub fn set(&mut self, style: KineticThemeStyle) {
        self.style = style;
    }

    /// Advances to the next style preset in canonical cycle order.
    pub fn cycle(&mut self) -> KineticThemeStyle {
        self.style = match self.style {
            KineticThemeStyle::PunkCutout => KineticThemeStyle::PainterlySerif,
            KineticThemeStyle::PainterlySerif => KineticThemeStyle::StickerOrbit,
            KineticThemeStyle::StickerOrbit => KineticThemeStyle::PunkCutout,
        };
        self.style
    }
}

/// Accessibility flag controlling instant camera and rig snapping.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct ReducedMotion {
    /// When `true`, camera transitions and rig motion snap cleanly in at most 1 tick.
    pub enabled: bool,
}

impl ReducedMotion {
    /// Creates a new flag with the specified state.
    #[must_use]
    pub const fn new(enabled: bool) -> Self {
        Self { enabled }
    }

    /// Converts this flag into `bevy_kinetic_ui::MotionMode`.
    #[must_use]
    pub const fn to_motion_mode(self) -> MotionMode {
        if self.enabled {
            MotionMode::ReducedMotion
        } else {
            MotionMode::Standard
        }
    }

    /// Toggles reduced motion and returns the new state.
    pub fn toggle(&mut self) -> bool {
        self.enabled = !self.enabled;
        self.enabled
    }
}

/// Role within a classic 3-point studio lighting rig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StudioLightRole {
    /// Primary directional modeling light.
    Key,
    /// Soft shadow-lifting counter light.
    Fill,
    /// Back silhouette rim accent separating subject from backdrop.
    Rim,
}

/// Pure-data specification for a single studio light.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StudioLightSpec {
    /// Light role in the 3-point rig.
    pub role: StudioLightRole,
    /// World-space position `[x, y, z]`.
    pub position: [f32; 3],
    /// Linear normalized RGB color in `[0.0, 1.0]`.
    pub color_rgb: [f32; 3],
    /// Luminous intensity multiplier.
    pub intensity: f32,
}

/// Complete 3-point key/fill/rim studio lighting preset for the menu stage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StudioLightRig {
    /// Primary hero key light.
    pub key: StudioLightSpec,
    /// Soft fill light.
    pub fill: StudioLightSpec,
    /// Silhouette rim light.
    pub rim: StudioLightSpec,
}

impl StudioLightRig {
    /// Returns `true` when all light positions, colors, and intensities are finite and non-negative.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        for light in [self.key, self.fill, self.rim] {
            if !light.position.iter().all(|v| v.is_finite()) {
                return false;
            }
            if !light
                .color_rgb
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
            {
                return false;
            }
            if !light.intensity.is_finite() || light.intensity < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Pure-data descriptor for the hovering faceted centerpiece crystal/gemstone pedestal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CenterpieceGemSpec {
    /// Live animated world-space transform.
    pub transform: StageTransform,
    /// Vertical hover bob amplitude in world units.
    pub hover_amplitude: f32,
    /// Continuous yaw spin rate in degrees per second.
    pub spin_deg_per_sec: f32,
    /// Facet count hint for crystalline geometry (`16` default pavilion/crown cut).
    pub facet_count: u16,
    /// Indicates that framing is locked for an intaglio gemstone preview shader.
    pub intaglio_preview_ready: bool,
}

/// Pure-data descriptor for one card slot in the 7-card holographic fan arc.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CardFanSlotSpec {
    /// Zero-based slot index (`0..CARD_FAN_COUNT`).
    pub index: usize,
    /// Animated world-space transform in the fan arc.
    pub transform: StageTransform,
    /// Spread angle around the stage center in degrees.
    pub arc_angle_deg: f32,
    /// Visual emphasis weight in `[0.0, 1.0]`.
    pub highlight_weight: f32,
}

/// Pure-data descriptor for one ambient star mote in the 24-mote orbital ring.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StarMoteSpec {
    /// Zero-based mote index (`0..STAR_MOTE_COUNT`).
    pub index: usize,
    /// Animated world-space position `[x, y, z]`.
    pub position: [f32; 3],
    /// Uniform particle scale.
    pub scale: f32,
    /// Normalized glow intensity in `[0.0, 1.0]`.
    pub luminance: f32,
}

/// Complete pure-data 3D stage rig snapshot for a given screen, style, and elapsed time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuStageRigSpec {
    /// Hovering faceted centerpiece crystal ready for live intaglio preview.
    pub centerpiece_gem: CenterpieceGemSpec,
    /// Holographic 7-card fan arc transforms.
    pub card_fan: [CardFanSlotSpec; CARD_FAN_COUNT],
    /// 3-point key/fill/rim studio lighting preset.
    pub studio_lights: StudioLightRig,
    /// Deterministic 24-mote ambient orbital ring.
    pub star_motes: [StarMoteSpec; STAR_MOTE_COUNT],
    /// Number of stylized mode monoliths visible in the `PlayModes` framing.
    pub monolith_count: usize,
    /// Stage backdrop opacity (`0.0` during active match for zero obstruction).
    pub backdrop_opacity: f32,
}

impl MenuStageRigSpec {
    /// Returns `true` when every transform, light, and mote is finite and valid.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        if !self.centerpiece_gem.transform.is_finite()
            || !self.centerpiece_gem.hover_amplitude.is_finite()
            || !self.centerpiece_gem.spin_deg_per_sec.is_finite()
        {
            return false;
        }
        if !self.studio_lights.is_valid() {
            return false;
        }
        if !self.backdrop_opacity.is_finite() || !(0.0..=1.0).contains(&self.backdrop_opacity) {
            return false;
        }
        if self
            .card_fan
            .iter()
            .any(|slot| !slot.transform.is_finite() || !slot.highlight_weight.is_finite())
        {
            return false;
        }
        if self.star_motes.iter().any(|mote| {
            !mote.position.iter().all(|v| v.is_finite())
                || !mote.scale.is_finite()
                || !mote.luminance.is_finite()
        }) {
            return false;
        }
        true
    }
}

/// Deterministic camera + rig snapshot emitted for both Bevy `Update` and headless tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MenuStageFrameState {
    /// Active stage screen.
    pub screen: MenuStageScreen,
    /// Mapped `bevy_kinetic_ui::MenuTabId`.
    pub mapped_tab: MenuTabId,
    /// Active theme archetype.
    pub style: KineticThemeStyle,
    /// Whether reduced motion was active when computing this frame.
    pub reduced_motion: bool,
    /// Cumulative elapsed animation time in seconds.
    pub elapsed_secs: f32,
    /// Parametric camera framing shot from `CameraChoreographer`.
    pub camera_shot: CameraShot,
    /// Derived world-space camera position `[x, y, z]`.
    pub camera_position: [f32; 3],
    /// Derived world-space camera look-at target `[x, y, z]`.
    pub camera_target: [f32; 3],
    /// Camera Dutch roll angle in degrees.
    pub camera_roll_deg: f32,
    /// Vertical field of view in degrees.
    pub camera_fov_deg: f32,
    /// Diagonal screen wipe progress in `[0.0, 1.0]`.
    pub wipe_progress: f32,
    /// Active wipe angle in degrees.
    pub wipe_angle_deg: f32,
    /// Confirm inversion flash intensity (`0.0` or `1.0`).
    pub flash_intensity: f32,
    /// `true` when camera choreography is completely settled.
    pub is_settled: bool,
    /// `true` when live Arena tabletop should be fully visible and unobstructed.
    pub tabletop_visible: bool,
    /// Pure-data 3D rig snapshot matching this frame.
    pub rig: MenuStageRigSpec,
    /// SFX cues emitted during this frame step.
    pub sfx_emitted: Vec<UiSfxEvent>,
}

impl MenuStageFrameState {
    /// Returns `true` when all camera vectors, angles, and rig data are finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        let shot = self.camera_shot;
        shot.orbit_yaw_deg.is_finite()
            && shot.pitch_deg.is_finite()
            && shot.roll_deg.is_finite()
            && shot.fov_deg.is_finite()
            && shot.focus_distance.is_finite()
            && shot.subject_screen_offset_x.is_finite()
            && self.camera_position.iter().all(|v| v.is_finite())
            && self.camera_target.iter().all(|v| v.is_finite())
            && self.camera_roll_deg.is_finite()
            && self.camera_fov_deg.is_finite()
            && self.wipe_progress.is_finite()
            && self.wipe_angle_deg.is_finite()
            && self.flash_intensity.is_finite()
            && self.rig.is_valid()
    }

    /// Euclidean distance between this frame's camera position and another frame's.
    #[must_use]
    pub fn camera_position_delta(&self, other: &Self) -> f32 {
        Vec3::from_array(self.camera_position).distance(Vec3::from_array(other.camera_position))
    }
}

/// Headless-safe ECS resource wrapping [`CameraChoreographer`] and the 3D stage rig state.
#[derive(Resource, Debug, Clone)]
pub struct MenuStageCameraState {
    /// Underlying `bevy-kinetic-ui` camera choreographer.
    pub choreographer: CameraChoreographer,
    /// Active game menu stage screen.
    pub active_screen: MenuStageScreen,
    /// Previous stage screen before the most recent switch.
    pub previous_screen: MenuStageScreen,
    /// Active theme archetype tracked for table rebuilds.
    pub active_style: KineticThemeStyle,
    /// Active motion mode tracked for accessibility snaps.
    pub active_motion_mode: MotionMode,
    /// Cumulative elapsed rig time in seconds.
    pub elapsed_secs: f32,
    /// Latest computed frame state.
    pub last_frame: MenuStageFrameState,
    /// Pending SFX events awaiting ECS message drain.
    pending_sfx: Vec<UiSfxEvent>,
    /// Cumulative count of SFX events emitted over the lifetime of this resource.
    pub total_sfx_emitted: u64,
    /// Last `(ArenaScreen, DesktopHubTab)` observed during automatic syncing.
    last_synced_arena_key: Option<(ArenaScreen, DesktopHubTab)>,
}

impl Default for MenuStageCameraState {
    fn default() -> Self {
        Self::new(KineticThemeStyle::StickerOrbit, false)
    }
}

impl MenuStageCameraState {
    /// Constructs a new stage camera state positioned at [`MenuStageScreen::Home`].
    #[must_use]
    pub fn new(style: KineticThemeStyle, reduced_motion: bool) -> Self {
        let motion_mode = if reduced_motion {
            MotionMode::ReducedMotion
        } else {
            MotionMode::Standard
        };
        let choreographer = build_stage_choreographer(style, motion_mode);
        let initial_frame = snapshot_from_choreographer(
            &choreographer,
            MenuStageScreen::Home,
            style,
            reduced_motion,
            0.0,
            Vec::new(),
        );
        Self {
            choreographer,
            active_screen: MenuStageScreen::Home,
            previous_screen: MenuStageScreen::Home,
            active_style: style,
            active_motion_mode: motion_mode,
            elapsed_secs: 0.0,
            last_frame: initial_frame,
            pending_sfx: Vec::new(),
            total_sfx_emitted: 0,
            last_synced_arena_key: None,
        }
    }

    /// Synchronizes theme preset and accessibility mode before stepping.
    pub fn apply_preferences(&mut self, style: KineticThemeStyle, reduced_motion: bool) {
        let target_mode = if reduced_motion {
            MotionMode::ReducedMotion
        } else {
            MotionMode::Standard
        };
        if style != self.active_style {
            let preset = style.preset();
            self.choreographer.set_preset(preset);
            self.choreographer.pose_table = build_stage_pose_table(&preset);
            self.active_style = style;
            let shot = self
                .choreographer
                .pose_table
                .landing_shot(self.active_screen.to_menu_tab());
            if target_mode.is_reduced() {
                self.choreographer.snap_to_shot(shot);
            }
        }
        if target_mode != self.active_motion_mode {
            self.choreographer.set_motion_mode(target_mode);
            self.active_motion_mode = target_mode;
        }
    }

    /// Requests a kinetic transition to `screen`, queuing emitted [`UiSfxEvent`]s.
    pub fn request_screen(&mut self, screen: MenuStageScreen) -> Vec<UiSfxEvent> {
        if screen == self.active_screen {
            return Vec::new();
        }
        self.previous_screen = self.active_screen;
        self.active_screen = screen;

        let _primary = self.choreographer.request_transition(screen.to_menu_tab());
        let mut emitted = self.choreographer.drain_sfx();
        if emitted.is_empty() {
            // Defensive guarantee: every distinct screen switch emits a bounded SFX cue.
            let pan = UiSfxEvent::pan_from_yaw_delta(
                self.choreographer
                    .pose_table
                    .landing_shot(screen.to_menu_tab())
                    .orbit_yaw_deg,
            );
            emitted.push(UiSfxEvent::new(UiSfxKind::TabWhip, pan, 0.7));
        }
        self.total_sfx_emitted = self.total_sfx_emitted.saturating_add(emitted.len() as u64);
        self.push_pending_sfx(emitted.iter().copied());
        if self.active_motion_mode.is_reduced() {
            self.last_frame = snapshot_from_choreographer(
                &self.choreographer,
                self.active_screen,
                self.active_style,
                true,
                self.elapsed_secs,
                emitted.clone(),
            );
        }
        emitted
    }

    /// Advances choreography and rig animation by `dt_secs` and returns the frame snapshot.
    pub fn step_frame(
        &mut self,
        style: KineticThemeStyle,
        reduced_motion: bool,
        dt_secs: f32,
    ) -> MenuStageFrameState {
        self.apply_preferences(style, reduced_motion);
        let safe_dt = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(MAX_RIG_DT_SECS)
        } else {
            0.0
        };
        if !self.elapsed_secs.is_finite() || self.elapsed_secs < 0.0 {
            self.elapsed_secs = 0.0;
        }
        if !reduced_motion {
            self.elapsed_secs = (self.elapsed_secs + safe_dt).min(MAX_RIG_ELAPSED_SECS);
        }
        self.choreographer.tick(safe_dt);
        let extra_sfx = self.choreographer.drain_sfx();
        if !extra_sfx.is_empty() {
            self.total_sfx_emitted = self
                .total_sfx_emitted
                .saturating_add(extra_sfx.len() as u64);
            self.push_pending_sfx(extra_sfx);
        }
        let sfx = self.drain_sfx();
        let frame = snapshot_from_choreographer(
            &self.choreographer,
            self.active_screen,
            self.active_style,
            reduced_motion,
            self.elapsed_secs,
            sfx,
        );
        self.last_frame = frame.clone();
        frame
    }

    /// Returns the current camera shot snapshot from the wrapped [`CameraChoreographer`].
    #[must_use]
    pub fn current_shot(&self) -> CameraShot {
        self.choreographer.current_shot()
    }

    /// Drains all queued [`UiSfxEvent`]s since the last drain.
    pub fn drain_sfx(&mut self) -> Vec<UiSfxEvent> {
        std::mem::take(&mut self.pending_sfx)
    }

    fn push_pending_sfx(&mut self, events: impl IntoIterator<Item = UiSfxEvent>) {
        self.pending_sfx.extend(events);
        if self.pending_sfx.len() > MAX_PENDING_SFX_EVENTS {
            let overflow = self.pending_sfx.len() - MAX_PENDING_SFX_EVENTS;
            let _ = self.pending_sfx.drain(..overflow);
        }
    }

    /// Clears internal Arena screen tracking so the next sync re-evaluates immediately.
    pub fn reset_arena_sync_key(&mut self) {
        self.last_synced_arena_key = None;
    }
}

/// Builds a tuned [`MenuPoseTransitionTable`] implementing the 3D Menu Stage shots.
#[must_use]
pub fn build_stage_pose_table(preset: &KineticThemePreset) -> MenuPoseTransitionTable {
    let mut table = MenuPoseTransitionTable::for_preset(preset);

    let play_modes_roll = if preset.style == KineticThemeStyle::PainterlySerif {
        PLAY_MODES_PAINTERLY_ROLL_DEG
    } else {
        PLAY_MODES_DUTCH_ROLL_DEG
    };

    // Home: dramatic hero 3/4 shot framing hovering crystal and fanned cards.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::Home.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: 18.0,
            pitch_deg: 7.0,
            roll_deg: preset.root_camera_roll_deg,
            fov_deg: 42.0,
            focus_distance: 3.8,
            subject_screen_offset_x: preset.subject_screen_offset_x,
        },
    );

    // Decks: sweeping side orbit fanning the deck archetype stack.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::Decks.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: preset.equipment_orbit_yaw_deg,
            pitch_deg: 10.0,
            roll_deg: -2.5,
            fov_deg: 39.0,
            focus_distance: 3.15,
            subject_screen_offset_x: -0.18,
        },
    );

    // PlayModes: low-angle Dutch tilt (7.5 deg, or 30 deg in PainterlySerif) framing monoliths.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::PlayModes.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: -18.0,
            pitch_deg: -11.0,
            roll_deg: play_modes_roll,
            fov_deg: 36.0,
            focus_distance: 2.65,
            subject_screen_offset_x: 0.26,
        },
    );

    // Lapidary: tight macro close-up orbit centered on the hovering gemstone pedestal.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::Lapidary.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: 26.0,
            pitch_deg: 12.0,
            roll_deg: 0.0,
            fov_deg: 28.0,
            focus_distance: 1.45,
            subject_screen_offset_x: 0.04,
        },
    );

    // Story: moody rim-lit profile depth shot.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::Story.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: 54.0,
            pitch_deg: 4.0,
            roll_deg: -2.0,
            fov_deg: 36.0,
            focus_distance: 3.05,
            subject_screen_offset_x: 0.38,
        },
    );

    // Draft: moody rim-lit profile depth shot angled opposite Story.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::Draft.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: -56.0,
            pitch_deg: 6.5,
            roll_deg: 2.0,
            fov_deg: 40.0,
            focus_distance: 3.35,
            subject_screen_offset_x: -0.30,
        },
    );

    // InMatch: crisp readable MTG Arena tabletop view with zero obstruction.
    let _prev = table.landing_shots.insert(
        MenuStageScreen::InMatch.to_menu_tab(),
        CameraShot {
            orbit_yaw_deg: 0.0,
            pitch_deg: 58.0,
            roll_deg: 0.0,
            fov_deg: 42.0,
            focus_distance: 5.8,
            subject_screen_offset_x: 0.0,
        },
    );

    // Ensure Lapidary macro close-up and InMatch tabletop snap use crisp non-distracting curves.
    let _prev = table.transitions.insert(
        (
            MenuStageScreen::Home.to_menu_tab(),
            MenuStageScreen::Lapidary.to_menu_tab(),
        ),
        bevy_kinetic_ui::PoseTransitionSpec {
            from: MenuStageScreen::Home.to_menu_tab(),
            to: MenuStageScreen::Lapidary.to_menu_tab(),
            curve: TransitionCurveKind::CubicBezier {
                p1x: 0.14,
                p1y: 0.96,
                p2x: 0.28,
                p2y: 1.0,
            },
            duration_ms: preset.orbit_duration_ms.max(180.0),
            spring: table.default_spring,
            wipe_angle_deg: preset.diagonal_split_deg,
            wipe_duration_ms: preset.wipe_duration_ms,
            sfx_kind: UiSfxKind::ConfirmSlash,
            sfx_pan: 0.18,
            sfx_intensity: 0.78,
            triggers_flash_invert: preset.confirm_flash_frames > 0,
        },
    );

    table
}

/// Builds a [`CameraChoreographer`] initialized to the `Home` stage landing shot.
#[must_use]
pub fn build_stage_choreographer(
    style: KineticThemeStyle,
    motion_mode: MotionMode,
) -> CameraChoreographer {
    let preset = style.preset();
    let mut choreographer = CameraChoreographer::new(preset, motion_mode);
    let table = build_stage_pose_table(&preset);
    let home_shot = table.landing_shot(MenuStageScreen::Home.to_menu_tab());
    choreographer.pose_table = table;
    choreographer.snap_to_shot(home_shot);
    choreographer
}

/// Computes the deterministic 3-point studio lighting preset for `(screen, style)`.
#[must_use]
pub fn compute_studio_lights(screen: MenuStageScreen, style: KineticThemeStyle) -> StudioLightRig {
    let palette = style.preset().palette;
    let accent = [palette.accent[0], palette.accent[1], palette.accent[2]];
    let rim_tint = match style {
        KineticThemeStyle::PunkCutout => [0.98, 0.22, 0.26],
        KineticThemeStyle::PainterlySerif => [0.88, 0.92, 0.28],
        KineticThemeStyle::StickerOrbit => [0.74, 0.98, 0.22],
    };

    match screen {
        MenuStageScreen::Home => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: [3.6, 4.4, 3.8],
                color_rgb: [1.0, 0.96, 0.90],
                intensity: 3.2,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [-3.8, 2.2, 2.6],
                color_rgb: [0.58, 0.72, 0.96],
                intensity: 1.15,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: [-1.4, 3.6, -4.2],
                color_rgb: rim_tint,
                intensity: 2.3,
            },
        },
        MenuStageScreen::Decks => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: [-4.0, 3.8, 2.8],
                color_rgb: [0.98, 0.94, 0.88],
                intensity: 2.9,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [3.2, 2.0, 3.0],
                color_rgb: [0.62, 0.76, 0.98],
                intensity: 1.35,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: [2.6, 3.0, -3.8],
                color_rgb: accent,
                intensity: 2.5,
            },
        },
        MenuStageScreen::PlayModes => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: [2.4, 5.2, 2.6],
                color_rgb: [1.0, 0.93, 0.84],
                intensity: 3.4,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [-4.2, 1.4, 2.2],
                color_rgb: [0.46, 0.56, 0.86],
                intensity: 0.95,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: [0.0, 2.8, -4.5],
                color_rgb: rim_tint,
                intensity: 2.9,
            },
        },
        MenuStageScreen::Lapidary => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: [1.8, 2.6, 2.0],
                color_rgb: [1.0, 0.99, 0.96],
                intensity: 3.8,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [-2.0, 1.2, 1.6],
                color_rgb: [0.76, 0.86, 1.0],
                intensity: 1.6,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: [-0.6, 2.2, -2.1],
                color_rgb: [0.95, 0.98, 1.0],
                intensity: 2.8,
            },
        },
        MenuStageScreen::Story | MenuStageScreen::Draft => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: if screen == MenuStageScreen::Story {
                    [3.0, 2.8, 1.8]
                } else {
                    [-3.0, 3.0, 1.8]
                },
                color_rgb: [0.94, 0.88, 0.80],
                intensity: 2.1,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [0.0, 1.4, 3.4],
                color_rgb: [0.32, 0.40, 0.64],
                intensity: 0.65,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: if screen == MenuStageScreen::Story {
                    [-3.4, 3.2, -3.2]
                } else {
                    [3.4, 3.2, -3.2]
                },
                color_rgb: rim_tint,
                intensity: 3.1,
            },
        },
        MenuStageScreen::InMatch => StudioLightRig {
            key: StudioLightSpec {
                role: StudioLightRole::Key,
                position: [0.0, 6.5, 2.5],
                color_rgb: [1.0, 0.98, 0.95],
                intensity: 2.4,
            },
            fill: StudioLightSpec {
                role: StudioLightRole::Fill,
                position: [-3.5, 4.5, 0.5],
                color_rgb: [0.85, 0.90, 0.98],
                intensity: 1.5,
            },
            rim: StudioLightSpec {
                role: StudioLightRole::Rim,
                position: [3.5, 4.0, -3.0],
                color_rgb: [0.90, 0.92, 1.0],
                intensity: 1.1,
            },
        },
    }
}

/// Computes the deterministic pure-data 3D stage rig snapshot for `(screen, style, elapsed_secs)`.
#[must_use]
pub fn compute_stage_rig(
    screen: MenuStageScreen,
    style: KineticThemeStyle,
    reduced_motion: bool,
    elapsed_secs: f32,
) -> MenuStageRigSpec {
    let safe_t = if reduced_motion || !elapsed_secs.is_finite() || elapsed_secs < 0.0 {
        0.0
    } else {
        elapsed_secs.min(MAX_RIG_ELAPSED_SECS)
    };

    let spin_deg_per_sec = match screen {
        MenuStageScreen::Lapidary => 28.0,
        MenuStageScreen::InMatch => 0.0,
        _ => 14.0,
    };
    let hover_amplitude = match screen {
        MenuStageScreen::Lapidary => 0.04,
        MenuStageScreen::InMatch => 0.0,
        _ => 0.11,
    };
    let bob_y = (safe_t * 1.45).sin() * hover_amplitude;
    let gem_scale = match screen {
        MenuStageScreen::Lapidary => 1.15,
        MenuStageScreen::InMatch => 0.0,
        _ => 1.0,
    };

    let centerpiece_gem = CenterpieceGemSpec {
        transform: StageTransform {
            position: [0.0, 1.05 + bob_y, 0.0],
            rotation_deg: [12.0, (safe_t * spin_deg_per_sec).rem_euclid(360.0), 0.0],
            scale: [gem_scale, gem_scale, gem_scale],
        },
        hover_amplitude,
        spin_deg_per_sec,
        facet_count: 16,
        intaglio_preview_ready: screen == MenuStageScreen::Lapidary,
    };

    let fan_spread_deg = match screen {
        MenuStageScreen::Decks => 84.0,
        MenuStageScreen::Draft => 72.0,
        MenuStageScreen::Home => 58.0,
        _ => 42.0,
    };
    let fan_radius = match screen {
        MenuStageScreen::Decks => 2.25,
        MenuStageScreen::Lapidary => 2.6,
        _ => 1.95,
    };
    let card_scale = match screen {
        MenuStageScreen::InMatch => 0.0,
        MenuStageScreen::Lapidary => 0.72,
        MenuStageScreen::Decks => 1.08,
        _ => 0.96,
    };

    let card_fan = std::array::from_fn(|index| {
        let centered = index as f32 - (CARD_FAN_COUNT as f32 - 1.0) * 0.5;
        let norm = centered / ((CARD_FAN_COUNT as f32 - 1.0) * 0.5);
        let arc_angle_deg = norm * (fan_spread_deg * 0.5);
        let rad = arc_angle_deg.to_radians();
        let flutter = (safe_t * 1.1 + index as f32 * 0.65).sin() * 0.035;
        let y_arch = (1.0 - norm * norm) * 0.28;
        let z_offset = -fan_radius * rad.cos() + 0.35;
        let x_offset = fan_radius * rad.sin();
        let highlight_weight = if screen == MenuStageScreen::Decks {
            (1.0 - norm.abs() * 0.45).clamp(0.0, 1.0)
        } else {
            (1.0 - norm.abs() * 0.7).clamp(0.0, 1.0)
        };
        CardFanSlotSpec {
            index,
            transform: StageTransform {
                position: [x_offset, 0.72 + y_arch + flutter, z_offset],
                rotation_deg: [-4.0 + norm.abs() * 3.0, -arc_angle_deg * 0.65, -norm * 5.0],
                scale: [card_scale, card_scale, card_scale],
            },
            arc_angle_deg,
            highlight_weight,
        }
    });

    let ring_radius = match screen {
        MenuStageScreen::Lapidary => 1.35,
        MenuStageScreen::InMatch => 5.5,
        _ => 3.1,
    };
    let star_motes = std::array::from_fn(|index| {
        let base_angle = (index as f32 / STAR_MOTE_COUNT as f32) * TAU;
        let orbit_angle = base_angle + safe_t * (0.18 + (index % 3) as f32 * 0.04);
        let wave = (safe_t * 0.9 + base_angle * 2.0).sin();
        let y = 0.85 + wave * 0.55 + ((index % 4) as f32 - 1.5) * 0.14;
        let scale = if screen == MenuStageScreen::InMatch {
            0.0
        } else {
            0.025 + (index % 5) as f32 * 0.006
        };
        let luminance = if screen == MenuStageScreen::InMatch {
            0.0
        } else {
            (0.45 + 0.5 * ((wave + 1.0) * 0.5)).clamp(0.0, 1.0)
        };
        StarMoteSpec {
            index,
            position: [
                ring_radius * orbit_angle.cos(),
                y,
                ring_radius * orbit_angle.sin(),
            ],
            scale,
            luminance,
        }
    });

    let backdrop_opacity = if screen == MenuStageScreen::InMatch {
        0.0
    } else {
        1.0
    };

    MenuStageRigSpec {
        centerpiece_gem,
        card_fan,
        studio_lights: compute_studio_lights(screen, style),
        star_motes,
        monolith_count: MODE_MONOLITH_COUNT,
        backdrop_opacity,
    }
}

/// Converts a parametric [`CameraShot`] into world-space `[position, target]` vectors.
#[must_use]
pub fn camera_shot_to_world_pose(shot: CameraShot) -> ([f32; 3], [f32; 3]) {
    let safe_yaw = if shot.orbit_yaw_deg.is_finite() {
        shot.orbit_yaw_deg.rem_euclid(360.0)
    } else {
        0.0
    };
    let safe_pitch = if shot.pitch_deg.is_finite() {
        shot.pitch_deg.clamp(-85.0, 85.0)
    } else {
        0.0
    };
    let dist = if shot.focus_distance.is_finite() {
        shot.focus_distance.clamp(0.25, 1_000.0)
    } else {
        0.25
    };
    let offset_x = if shot.subject_screen_offset_x.is_finite() {
        shot.subject_screen_offset_x.clamp(-10.0, 10.0)
    } else {
        0.0
    };

    let yaw = safe_yaw * (PI / 180.0);
    let pitch = safe_pitch * (PI / 180.0);

    let target = [offset_x * 1.15, 1.0, 0.0];
    let horiz = dist * pitch.cos();
    let position = [
        target[0] + horiz * yaw.sin(),
        target[1] + dist * pitch.sin(),
        target[2] + horiz * yaw.cos(),
    ];
    (position, target)
}

fn snapshot_from_choreographer(
    choreographer: &CameraChoreographer,
    screen: MenuStageScreen,
    style: KineticThemeStyle,
    reduced_motion: bool,
    elapsed_secs: f32,
    sfx_emitted: Vec<UiSfxEvent>,
) -> MenuStageFrameState {
    let shot = choreographer.current_shot();
    let (camera_position, camera_target) = camera_shot_to_world_pose(shot);
    let rig = compute_stage_rig(screen, style, reduced_motion, elapsed_secs);
    let is_settled = choreographer.is_idle();
    let tabletop_visible = screen == MenuStageScreen::InMatch;
    MenuStageFrameState {
        screen,
        mapped_tab: screen.to_menu_tab(),
        style,
        reduced_motion,
        elapsed_secs,
        camera_shot: shot,
        camera_position,
        camera_target,
        camera_roll_deg: shot.roll_deg,
        camera_fov_deg: shot.fov_deg,
        wipe_progress: choreographer.wipe_progress,
        wipe_angle_deg: choreographer.active_wipe_angle_deg(),
        flash_intensity: choreographer.flash_intensity(),
        is_settled,
        tabletop_visible,
        rig,
        sfx_emitted,
    }
}

/// Deterministic pure-function stage evaluator for headless unit/QA tests and Bevy `Update`.
///
/// Evaluates transitioning from [`MenuStageScreen::Home`] to `screen` under `(style, reduced_motion)`
/// and advancing by `dt_secs`.
#[must_use]
pub fn compute_stage_frame_state(
    screen: MenuStageScreen,
    style: KineticThemeStyle,
    reduced_motion: bool,
    dt_secs: f32,
) -> MenuStageFrameState {
    compute_stage_transition_frame(
        MenuStageScreen::Home,
        screen,
        style,
        reduced_motion,
        dt_secs,
    )
}

/// Deterministic pure-function transition evaluator between any two [`MenuStageScreen`]s.
#[must_use]
pub fn compute_stage_transition_frame(
    from: MenuStageScreen,
    to: MenuStageScreen,
    style: KineticThemeStyle,
    reduced_motion: bool,
    dt_secs: f32,
) -> MenuStageFrameState {
    let mut state = MenuStageCameraState::new(style, reduced_motion);
    if from != MenuStageScreen::Home {
        let from_shot = state
            .choreographer
            .pose_table
            .landing_shot(from.to_menu_tab());
        state.choreographer.snap_to_shot(from_shot);
        state.choreographer.active_tab = from.to_menu_tab();
        state.choreographer.previous_tab = from.to_menu_tab();
        state.active_screen = from;
        state.previous_screen = from;
    }
    let _switch_sfx = state.request_screen(to);
    state.step_frame(style, reduced_motion, dt_secs)
}

/// Headless-safe Bevy `0.20.1` plugin wiring `bevy-kinetic-ui` into `ef-arena-bevy-gui`.
#[derive(Debug, Clone, Copy)]
pub struct KineticMenuStagePlugin {
    /// Initial theme archetype preset.
    pub initial_style: KineticThemeStyle,
    /// Initial reduced-motion accessibility state.
    pub reduced_motion: bool,
}

impl Default for KineticMenuStagePlugin {
    fn default() -> Self {
        Self {
            initial_style: KineticThemeStyle::StickerOrbit,
            reduced_motion: false,
        }
    }
}

impl Plugin for KineticMenuStagePlugin {
    fn build(&self, app: &mut App) {
        let motion_mode = if self.reduced_motion {
            MotionMode::ReducedMotion
        } else {
            MotionMode::Standard
        };

        if !app.is_plugin_added::<BevyKineticUiPlugin>() {
            app.add_plugins(BevyKineticUiPlugin {
                style: self.initial_style,
                motion_mode,
            });
        }

        app.insert_resource(KineticStyleSelection::new(self.initial_style))
            .insert_resource(ReducedMotion::new(self.reduced_motion))
            .insert_resource(MenuStageCameraState::new(
                self.initial_style,
                self.reduced_motion,
            ))
            .insert_resource(crate::kinetic_foreground::KineticForegroundState::new(
                self.initial_style,
                self.reduced_motion,
            ))
            .add_systems(
                Update,
                (
                    sync_kinetic_menu_stage,
                    crate::kinetic_foreground::sync_kinetic_foreground_state,
                    crate::kinetic_foreground::sync_kinetic_spring_controls,
                ),
            );
    }
}

/// Headless-safe `Update` system stepping the 3D menu stage camera & rig and emitting `UiSfxEvent`.
pub fn sync_kinetic_menu_stage(
    time: Option<Res<Time>>,
    style: Res<KineticStyleSelection>,
    reduced_motion: Res<ReducedMotion>,
    session: Option<Res<ArenaGuiSessionResource>>,
    hub: Option<Res<DesktopModeHubResource>>,
    mut stage: ResMut<MenuStageCameraState>,
    mut sfx_writer: MessageWriter<UiSfxEvent>,
) {
    if let Some(session_res) = session.as_deref() {
        let hub_tab = hub.as_deref().map_or(DesktopHubTab::None, |h| h.active_tab);
        let key = (session_res.gui.screen, hub_tab);
        if stage.last_synced_arena_key != Some(key) {
            stage.last_synced_arena_key = Some(key);
            let mapped = MenuStageScreen::from_arena_screen(key.0, key.1);
            let _emitted = stage.request_screen(mapped);
        }
    }

    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    let frame = stage.step_frame(style.active(), reduced_motion.enabled, dt);
    for event in frame.sfx_emitted {
        sfx_writer.write(event);
    }
}
