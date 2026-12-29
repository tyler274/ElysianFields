//! Kinetic foreground menu screens, spring-driven controls, wipe transitions,
//! layered ghost typography, brushstroke slash plates, and audio cue bridging.
//!
//! Built strictly from Bevy `0.20.1` UI nodes and `UiTransform` + `bevy-kinetic-ui`
//! math so every screen stays `#![forbid(unsafe_code)]`, headless-safe,
//! `wasm32-unknown-unknown`-clean, and hue-preserving in WebGL2 LDR.

use bevy::color::{Alpha, Color};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::query::{Has, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::math::{Rot2, Vec2};
use bevy::text::{TextColor, TextFont};
use bevy::time::Time;
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, FlexWrap, JustifyContent,
    Node, Overflow, PositionType, Pressed, UiRect, UiTransform, Val, Val2, ZIndex,
};
use bevy_kinetic_ui::{
    HalftoneBackdropUniforms, KineticThemePreset, KineticThemeStyle, KineticWipeUniforms,
    MotionMode, SkewedPanelUniforms, SpringParams, SpringScalar, UiSfxEvent, UiSfxKind,
    evaluate_halftone_drift, evaluate_wipe_progress, exp_ease_out,
};
use ef_arena_gui_state::ArenaScreen;
use ef_stem_mixer_hud::StemChannel;
use serde::{Deserialize, Serialize};

use crate::desktop_hub::{DesktopHubTab, DesktopModeHubResource};
use crate::kinetic_stage::{KineticStyleSelection, ReducedMotion};
use crate::plugin::ArenaGuiSessionResource;
use crate::ui::{ArenaButtonAction, ArenaButtonStyle};

/// Minimum supported desktop viewport width (px).
pub const KINETIC_VIEWPORT_WIDTH_MIN: f32 = 1280.0;

/// Minimum supported desktop viewport height (px).
pub const KINETIC_VIEWPORT_HEIGHT_MIN: f32 = 720.0;

/// Full-HD reference desktop viewport width (px).
pub const KINETIC_VIEWPORT_WIDTH_FHD: f32 = 1920.0;

/// Full-HD reference desktop viewport height (px).
pub const KINETIC_VIEWPORT_HEIGHT_FHD: f32 = 1080.0;

/// Upper bound for spring-driven control scale pops.
pub const MAX_KINETIC_SPRING_SCALE: f32 = 1.12;

/// Lower bound for spring-driven control press squash.
pub const MIN_KINETIC_SPRING_SCALE: f32 = 0.90;

/// Maximum safe horizontal translation offset in pixels for foreground controls.
pub const MAX_KINETIC_OFFSET_PX: f32 = 18.0;

/// Maximum safe tilt/rotation angle in degrees for foreground cutout overlays.
pub const MAX_KINETIC_ROTATION_DEG: f32 = 18.0;

/// `PunkCutout` crimson accent (`#E60023`).
pub const P5_CRIMSON: Color = Color::srgb(230.0 / 255.0, 0.0, 35.0 / 255.0);
/// `PunkCutout` deep obsidian surface (`#0D0D12`).
pub const P5_OBSIDIAN: Color = Color::srgb(13.0 / 255.0, 13.0 / 255.0, 18.0 / 255.0);
/// `PunkCutout` high-contrast ivory ink (`#F7F3EA`).
pub const P5_IVORY: Color = Color::srgb(247.0 / 255.0, 243.0 / 255.0, 234.0 / 255.0);
/// `PunkCutout` / `PainterlySerif` brushed-gold trim (`#D4AF37`).
pub const P5_GOLD: Color = Color::srgb(212.0 / 255.0, 175.0 / 255.0, 55.0 / 255.0);
/// Canonical diagonal slant angle (degrees) for `PunkCutout` menu cards.
pub const P5_SLANT_DEG: f32 = -6.0;

/// Computes high-contrast foreground menu colors for the active [`KineticThemeStyle`],
/// giving `PunkCutout` bold crimson/obsidian/ivory styling while keeping
/// `PainterlySerif` and `StickerOrbit` visually distinct on zero-restart switches.
#[must_use]
pub fn p5_menu_palette(style: KineticThemeStyle) -> KineticPaletteColors {
    match style {
        KineticThemeStyle::PunkCutout => KineticPaletteColors {
            backdrop: P5_OBSIDIAN,
            panel_base: Color::srgb(22.0 / 255.0, 18.0 / 255.0, 24.0 / 255.0),
            backing: P5_CRIMSON,
            accent: P5_CRIMSON,
            edge_highlight: P5_IVORY,
            ink: P5_IVORY,
            watermark: Color::srgba(230.0 / 255.0, 0.0, 35.0 / 255.0, 0.28),
            slash_tint: Color::srgba(230.0 / 255.0, 0.0, 35.0 / 255.0, 0.34),
        },
        KineticThemeStyle::PainterlySerif | KineticThemeStyle::StickerOrbit => {
            KineticPaletteColors::from_preset(&style.preset())
        }
    }
}

/// Marker component tagging the `PunkCutout` slanted callout rail on Main Menu.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticCalloutRailMarker;

/// Marker component tagging the halftone/starburst diagonal accent divider strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticStarburstStripMarker;

/// Marker component tagging a slanted mode launcher cutout card inside the callout rail.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticModeCardMarker(pub u8);

/// Maximum safe frame delta accepted by foreground spring/wipe stepping.
const MAX_FG_DT_SECS: f32 = 0.25;

/// Maximum pending [`UiSfxEvent`] messages retained before oldest entries drop.
pub const MAX_PENDING_SFX: usize = 64;

#[inline]
fn clamp_unit_finite(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Hue-preserving LDR clamp keeping normalized RGBA channels strictly in `[0.0, 1.0]`.
#[must_use]
pub fn preset_color_to_bevy_ldr(rgba: [f32; 4]) -> Color {
    let r = if rgba[0].is_finite() {
        rgba[0].max(0.0)
    } else {
        0.0
    };
    let g = if rgba[1].is_finite() {
        rgba[1].max(0.0)
    } else {
        0.0
    };
    let b = if rgba[2].is_finite() {
        rgba[2].max(0.0)
    } else {
        0.0
    };
    let a = if rgba[3].is_finite() {
        rgba[3].clamp(0.0, 1.0)
    } else {
        1.0
    };
    let max_rgb = r.max(g).max(b);
    let inv = if max_rgb > 1.0 { 1.0 / max_rgb } else { 1.0 };
    Color::srgba(
        (r * inv).clamp(0.0, 1.0),
        (g * inv).clamp(0.0, 1.0),
        (b * inv).clamp(0.0, 1.0),
        a,
    )
}

/// Hue-preserving LDR Bevy UI colors derived from a [`KineticThemePreset`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KineticPaletteColors {
    /// Deep canvas backdrop tint.
    pub backdrop: Color,
    /// Primary foreground panel surface.
    pub panel_base: Color,
    /// Offset cutout backing accent color.
    pub backing: Color,
    /// Active selection or slash sweep accent.
    pub accent: Color,
    /// Crisp edge highlight color.
    pub edge_highlight: Color,
    /// Primary readable ink color.
    pub ink: Color,
    /// Subtle repeating watermark / ghost typography color.
    pub watermark: Color,
    /// Soft translucent slash plate fill.
    pub slash_tint: Color,
}

impl KineticPaletteColors {
    /// Converts a [`KineticThemePreset`] palette into LDR-clamped Bevy colors.
    #[must_use]
    pub fn from_preset(preset: &KineticThemePreset) -> Self {
        let p = &preset.palette;
        Self {
            backdrop: preset_color_to_bevy_ldr(p.backdrop),
            panel_base: preset_color_to_bevy_ldr(p.panel_base),
            backing: preset_color_to_bevy_ldr(p.backing),
            accent: preset_color_to_bevy_ldr(p.accent),
            edge_highlight: preset_color_to_bevy_ldr(p.edge_highlight),
            ink: preset_color_to_bevy_ldr(p.ink),
            watermark: preset_color_to_bevy_ldr(p.watermark),
            slash_tint: preset_color_to_bevy_ldr([p.accent[0], p.accent[1], p.accent[2], 0.24]),
        }
    }
}

/// Semantic role for a skewed cutout foreground panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KineticPanelRole {
    /// Outer shell of the Main Menu screen.
    MainMenuShell,
    /// Top horizontal navigation bar on the Main Menu.
    TopNavBar,
    /// All-Modes Hub panel embedded in the Main Menu.
    PlayModeHub,
    /// Header strip on the Deckbuilder screen.
    DeckbuilderHeader,
    /// Format selector tab row on the Deckbuilder screen.
    DeckbuilderFormatTabs,
    /// Outer shell of the Multiplayer Lobby screen.
    LobbyShell,
    /// Lobby navigation and Rule-0 action controls row.
    LobbyControlsBar,
    /// Theme/motion/skip settings strip inside foreground chrome.
    SettingsBar,
}

/// Semantic role for an interactive spring-animated control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KineticControlRole {
    /// Top navigation tab item.
    NavTab,
    /// Primary glowing ember call-to-action button.
    PrimaryCta,
    /// Standard foreground action button.
    ActionButton,
    /// Mode launcher tile inside the Play-Mode Hub.
    ModeHubTile,
    /// Format pill inside the Deckbuilder tab bar.
    FormatTab,
    /// Theme switcher / motion / skip pill.
    ThemePill,
    /// Lobby control action pill.
    LobbyControl,
    /// Starter deck selector card.
    DeckCard,
}

impl KineticControlRole {
    /// Base resting hover pop scale multiplier for this control role.
    #[must_use]
    pub const fn hover_scale(self) -> f32 {
        match self {
            Self::PrimaryCta => 1.08,
            Self::NavTab | Self::FormatTab | Self::ThemePill => 1.05,
            Self::ModeHubTile | Self::LobbyControl | Self::ActionButton => 1.04,
            Self::DeckCard => 1.03,
        }
    }

    /// Pressed squash scale multiplier for this control role.
    #[must_use]
    pub const fn press_scale(self) -> f32 {
        match self {
            Self::PrimaryCta => 0.94,
            Self::DeckCard => 0.97,
            _ => 0.95,
        }
    }

    /// Horizontal kick shift (px) applied on hover/active focus.
    #[must_use]
    pub const fn hover_shift_x_px(self) -> f32 {
        match self {
            Self::PrimaryCta => 6.0,
            Self::NavTab | Self::FormatTab => 3.5,
            Self::ModeHubTile | Self::LobbyControl | Self::ActionButton => 4.0,
            Self::ThemePill => 2.0,
            Self::DeckCard => 2.5,
        }
    }
}

/// Cumulative counts of emitted [`UiSfxEvent`] messages by cue family.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KineticSfxCounts {
    /// Count of `UiSfxKind::HoverTick` events emitted.
    pub hover_tick: u64,
    /// Count of `UiSfxKind::TabWhip` events emitted.
    pub tab_whip: u64,
    /// Count of `UiSfxKind::ConfirmSlash` events emitted.
    pub confirm_slash: u64,
    /// Count of `UiSfxKind::BackCancel` events emitted.
    pub back_cancel: u64,
    /// Count of `UiSfxKind::FlashInvert` events emitted.
    pub flash_invert: u64,
}

impl KineticSfxCounts {
    /// Records one emitted [`UiSfxKind`] into the appropriate bucket.
    pub fn record(&mut self, kind: UiSfxKind) {
        match kind {
            UiSfxKind::HoverTick => self.hover_tick = self.hover_tick.saturating_add(1),
            UiSfxKind::TabWhip => self.tab_whip = self.tab_whip.saturating_add(1),
            UiSfxKind::ConfirmSlash => self.confirm_slash = self.confirm_slash.saturating_add(1),
            UiSfxKind::BackCancel => self.back_cancel = self.back_cancel.saturating_add(1),
            UiSfxKind::FlashInvert => self.flash_invert = self.flash_invert.saturating_add(1),
        }
    }

    /// Total count of all emitted kinetic UI audio cues.
    #[must_use]
    pub const fn total(&self) -> u64 {
        self.hover_tick
            .saturating_add(self.tab_whip)
            .saturating_add(self.confirm_slash)
            .saturating_add(self.back_cancel)
            .saturating_add(self.flash_invert)
    }
}

/// Audio bridge descriptor translating [`UiSfxEvent`] to `ef-audio-playback-bridge` terms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KineticAudioCueSpec {
    /// Stable ASCII cue identifier.
    pub cue_id: String,
    /// Target stem mixer bus (`StemChannel::Sfx`).
    pub channel: StemChannel,
    /// Normalized stereo pan in `[-1.0, 1.0]`.
    pub pan: f32,
    /// Normalized linear gain in `[0.0, 1.0]`.
    pub linear_gain: f32,
}

/// Canonical ASCII cue identifier for a [`UiSfxKind`].
#[must_use]
pub const fn kinetic_sfx_cue_id(kind: UiSfxKind) -> &'static str {
    match kind {
        UiSfxKind::HoverTick => "ui.kinetic.hover_tick",
        UiSfxKind::TabWhip => "ui.kinetic.tab_whip",
        UiSfxKind::ConfirmSlash => "ui.kinetic.confirm_slash",
        UiSfxKind::BackCancel => "ui.kinetic.back_cancel",
        UiSfxKind::FlashInvert => "ui.kinetic.flash_invert",
    }
}

/// Maps a [`UiSfxEvent`] into a sanitized [`KineticAudioCueSpec`] targeting `StemChannel::Sfx`.
#[must_use]
pub fn kinetic_sfx_to_audio_cue_spec(event: UiSfxEvent) -> KineticAudioCueSpec {
    let pan = if event.pan.is_finite() {
        event.pan.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let linear_gain = if event.intensity.is_finite() {
        event.intensity.clamp(0.0, 1.0)
    } else {
        0.0
    };
    KineticAudioCueSpec {
        cue_id: kinetic_sfx_cue_id(event.kind).to_owned(),
        channel: StemChannel::Sfx,
        pan,
        linear_gain,
    }
}

/// Pure-data viewport fit report ensuring zero clipping or transform overflow.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KineticViewportCheck {
    /// Checked viewport width in pixels.
    pub viewport_w: f32,
    /// Checked viewport height in pixels.
    pub viewport_h: f32,
    /// True when the viewport meets the minimum horizontal fit budget.
    pub fits_horizontally: bool,
    /// True when the viewport meets the minimum vertical fit budget.
    pub fits_vertically: bool,
    /// Peak absolute scale observed across active controls.
    pub max_transform_scale: f32,
    /// Peak absolute horizontal offset (px) observed across active controls.
    pub max_offset_px: f32,
    /// Peak absolute rotation/tilt (deg) observed across active overlays.
    pub max_rotation_deg: f32,
    /// True when every observed transform scalar is finite and within hard limits.
    pub all_finite: bool,
}

impl KineticViewportCheck {
    /// Returns `true` when the viewport fits cleanly with bounded finite transforms.
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.fits_horizontally
            && self.fits_vertically
            && self.all_finite
            && self.max_transform_scale <= MAX_KINETIC_SPRING_SCALE + 1.0e-3
            && self.max_offset_px <= MAX_KINETIC_OFFSET_PX + 1.0e-3
            && self.max_rotation_deg <= MAX_KINETIC_ROTATION_DEG + 1.0e-3
    }
}

/// Evaluates whether active kinetic foreground transforms stay within viewport bounds.
#[must_use]
pub fn evaluate_kinetic_viewport_fit(
    viewport_w: f32,
    viewport_h: f32,
    preset: &KineticThemePreset,
    controls: &[&KineticSpringControl],
) -> KineticViewportCheck {
    let mut max_scale = 1.0_f32;
    let mut max_offset = 0.0_f32;
    let mut max_rot = preset.title_tilt_deg.abs().min(MAX_KINETIC_ROTATION_DEG);
    let mut all_finite = viewport_w.is_finite()
        && viewport_h.is_finite()
        && preset.panel_skew_deg.is_finite()
        && preset.title_tilt_deg.is_finite();

    for ctrl in controls {
        if !ctrl.is_finite() {
            all_finite = false;
            continue;
        }
        let s = ctrl
            .scale
            .value
            .clamp(MIN_KINETIC_SPRING_SCALE, MAX_KINETIC_SPRING_SCALE);
        let ox = ctrl
            .offset_x
            .value
            .clamp(-MAX_KINETIC_OFFSET_PX, MAX_KINETIC_OFFSET_PX)
            .abs();
        let rot = ctrl
            .tilt_deg
            .value
            .clamp(-MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_ROTATION_DEG)
            .abs();
        max_scale = max_scale.max(s);
        max_offset = max_offset.max(ox);
        max_rot = max_rot.max(rot);
    }

    KineticViewportCheck {
        viewport_w,
        viewport_h,
        fits_horizontally: viewport_w >= KINETIC_VIEWPORT_WIDTH_MIN,
        fits_vertically: viewport_h >= KINETIC_VIEWPORT_HEIGHT_MIN,
        max_transform_scale: max_scale,
        max_offset_px: max_offset,
        max_rotation_deg: max_rot,
        all_finite,
    }
}

/// Global foreground kinetic choreography state synchronized with `bevy-kinetic-ui`.
#[derive(Resource, Debug, Clone)]
pub struct KineticForegroundState {
    /// Active kinetic theme archetype.
    pub style: KineticThemeStyle,
    /// Global reduced-motion flag (`true` clamps drift and snaps transitions in 0 ms).
    pub reduced_motion: bool,
    /// Unclamped linear wipe elapsed ratio in `[0.0, 1.0]`.
    pub wipe_raw_progress: f32,
    /// Curve-evaluated wipe progress in `[0.0, 1.0]`.
    pub wipe_progress: f32,
    /// Wipe transition duration in milliseconds.
    pub wipe_duration_ms: f32,
    /// Diagonal wipe slant angle in degrees.
    pub wipe_angle_deg: f32,
    /// Packed shader uniform snapshot for the transition wipe.
    pub wipe_uniforms: KineticWipeUniforms,
    /// Packed shader uniform snapshot for skewed cutout panels.
    pub panel_uniforms: SkewedPanelUniforms,
    /// Packed shader uniform snapshot for halftone/starburst ghost backdrop drift.
    pub backdrop_uniforms: HalftoneBackdropUniforms,
    /// Active brushstroke/slash highlight sweep progress in `[0.0, 1.0]`.
    pub slash_sweep_progress: f32,
    /// Elapsed animation time (seconds) for drift calculations.
    pub elapsed_secs: f32,
    /// Remaining frames for confirm inversion flash (`0` when settled or reduced).
    pub flash_frames_remaining: u8,
    /// Last synced Arena screen.
    pub active_screen: Option<ArenaScreen>,
    /// Last synced Desktop Mode Hub overlay tab.
    pub active_hub_tab: DesktopHubTab,
    /// Cumulative SFX counts emitted across foreground interactions.
    pub sfx_counts: KineticSfxCounts,
    /// Pending [`UiSfxEvent`] messages waiting to be flushed into ECS.
    pending_sfx: Vec<UiSfxEvent>,
    /// Number of times `0 ms` instant skip was invoked.
    pub skip_count: u64,
    /// Number of theme style switches applied.
    pub style_switch_count: u64,
    /// Monotonic counter bumped when spring controls should snap immediately.
    pub snap_epoch: u64,
}

impl Default for KineticForegroundState {
    fn default() -> Self {
        Self::new(KineticThemeStyle::StickerOrbit, false)
    }
}

impl KineticForegroundState {
    /// Creates a new foreground kinetic state initialized at rest.
    #[must_use]
    pub fn new(style: KineticThemeStyle, reduced_motion: bool) -> Self {
        let preset = style.preset();
        let mut panel_uniforms = SkewedPanelUniforms::from_preset(&preset);
        panel_uniforms.brush_params[2] = 1.0;
        let mut wipe_uniforms = KineticWipeUniforms::from_preset(&preset);
        wipe_uniforms.wipe_params[0] = 1.0;
        let backdrop_uniforms = HalftoneBackdropUniforms::from_preset(&preset);
        Self {
            style,
            reduced_motion,
            wipe_raw_progress: 1.0,
            wipe_progress: 1.0,
            wipe_duration_ms: preset.wipe_duration_ms,
            wipe_angle_deg: preset.diagonal_split_deg,
            wipe_uniforms,
            panel_uniforms,
            backdrop_uniforms,
            slash_sweep_progress: 1.0,
            elapsed_secs: 0.0,
            flash_frames_remaining: 0,
            active_screen: None,
            active_hub_tab: DesktopHubTab::None,
            sfx_counts: KineticSfxCounts::default(),
            pending_sfx: Vec::new(),
            skip_count: 0,
            style_switch_count: 0,
            snap_epoch: 0,
        }
    }

    /// Returns the active [`KineticThemePreset`].
    #[must_use]
    pub const fn preset(&self) -> KineticThemePreset {
        self.style.preset()
    }

    /// Returns the active [`MotionMode`].
    #[must_use]
    pub const fn motion_mode(&self) -> MotionMode {
        if self.reduced_motion {
            MotionMode::ReducedMotion
        } else {
            MotionMode::Standard
        }
    }

    /// Returns hue-preserving LDR Bevy UI colors matching the active style.
    #[must_use]
    pub fn palette_colors(&self) -> KineticPaletteColors {
        let preset = self.preset();
        KineticPaletteColors::from_preset(&preset)
    }

    /// Switches the active theme preset, refreshes uniform snapshots, and triggers a transition wipe.
    pub fn set_style(&mut self, style: KineticThemeStyle) {
        if style == self.style {
            return;
        }
        self.style = style;
        self.style_switch_count = self.style_switch_count.saturating_add(1);
        let preset = style.preset();
        self.wipe_duration_ms = preset.wipe_duration_ms;
        self.wipe_angle_deg = preset.diagonal_split_deg;
        self.panel_uniforms = SkewedPanelUniforms::from_preset(&preset);
        self.wipe_uniforms = KineticWipeUniforms::from_preset(&preset);
        self.backdrop_uniforms = HalftoneBackdropUniforms::from_preset(&preset);
        self.trigger_transition_internal(UiSfxKind::ConfirmSlash, 0.0, 0.78, true);
    }

    /// Cycles to the next [`KineticThemeStyle`] preset in canonical order.
    pub fn cycle_style(&mut self) -> KineticThemeStyle {
        let next = match self.style {
            KineticThemeStyle::PunkCutout => KineticThemeStyle::PainterlySerif,
            KineticThemeStyle::PainterlySerif => KineticThemeStyle::StickerOrbit,
            KineticThemeStyle::StickerOrbit => KineticThemeStyle::PunkCutout,
        };
        self.set_style(next);
        next
    }

    /// Enables or disables reduced motion; enabling snaps all active transitions immediately.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        if self.reduced_motion == enabled {
            return;
        }
        self.reduced_motion = enabled;
        if enabled {
            self.skip_transition();
        }
    }

    /// Triggers a diagonal wipe, slash sweep, and audio cue for screen/tab navigation.
    pub fn trigger_navigation_wipe(
        &mut self,
        screen: ArenaScreen,
        hub_tab: DesktopHubTab,
        sfx_kind: UiSfxKind,
        pan: f32,
    ) {
        self.active_screen = Some(screen);
        self.active_hub_tab = hub_tab;
        let allow_flash = matches!(sfx_kind, UiSfxKind::ConfirmSlash);
        let intensity = match sfx_kind {
            UiSfxKind::HoverTick => 0.35,
            UiSfxKind::TabWhip => 0.74,
            UiSfxKind::ConfirmSlash => 0.85,
            UiSfxKind::BackCancel => 0.62,
            UiSfxKind::FlashInvert => 0.80,
        };
        self.trigger_transition_internal(sfx_kind, pan, intensity, allow_flash);
    }

    /// Emits a sanitized hover tick audio event.
    pub fn trigger_hover_sfx(&mut self, pan: f32) {
        self.enqueue_sfx(UiSfxKind::HoverTick, pan, 0.32);
    }

    /// Emits a sanitized confirm slash event (and flash invert on `PunkCutout` when motion is enabled).
    pub fn trigger_confirm_sfx(&mut self, pan: f32) {
        self.enqueue_sfx(UiSfxKind::ConfirmSlash, pan, 0.82);
        if !self.reduced_motion && self.preset().confirm_flash_frames > 0 {
            self.flash_frames_remaining = self.preset().confirm_flash_frames;
            self.enqueue_sfx(UiSfxKind::FlashInvert, 0.0, 0.75);
        }
    }

    /// Emits a sanitized back/cancel sweep event.
    pub fn trigger_back_sfx(&mut self, pan: f32) {
        self.enqueue_sfx(UiSfxKind::BackCancel, pan, 0.60);
    }

    /// Immediately completes active wipe, slash sweep, flash, and signals spring controls to snap (`0 ms`).
    pub fn skip_transition(&mut self) {
        self.wipe_raw_progress = 1.0;
        self.wipe_progress = 1.0;
        self.slash_sweep_progress = 1.0;
        self.flash_frames_remaining = 0;
        self.wipe_uniforms.wipe_params[0] = 1.0;
        self.wipe_uniforms.flash_params[0] = 0.0;
        self.panel_uniforms.brush_params[2] = 1.0;
        self.panel_uniforms.flash_params[0] = 0.0;
        self.skip_count = self.skip_count.saturating_add(1);
        self.snap_epoch = self.snap_epoch.saturating_add(1);
    }

    /// Evaluates halftone backdrop drift matching `bevy_kinetic_ui::evaluate_halftone_drift`.
    #[must_use]
    pub fn halftone_drift_now(&self) -> f32 {
        evaluate_halftone_drift(
            self.elapsed_secs,
            self.backdrop_uniforms.motion_params[1],
            self.motion_mode(),
        )
    }

    /// Returns `true` when both wipe and slash sweep have finished settling.
    #[must_use]
    pub fn is_wipe_settled(&self) -> bool {
        self.wipe_progress >= 0.999 && self.slash_sweep_progress >= 0.999
    }

    /// Returns `true` when a confirm inversion flash should render on this frame.
    #[must_use]
    pub const fn is_flash_active(&self) -> bool {
        self.flash_frames_remaining > 0 && !self.reduced_motion
    }

    /// Returns `true` when all progress values and uniform floats are finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.wipe_raw_progress.is_finite()
            && self.wipe_progress.is_finite()
            && self.wipe_duration_ms.is_finite()
            && self.wipe_angle_deg.is_finite()
            && self.slash_sweep_progress.is_finite()
            && self.elapsed_secs.is_finite()
            && self.wipe_uniforms.wipe_params.iter().all(|v| v.is_finite())
            && self
                .panel_uniforms
                .brush_params
                .iter()
                .all(|v| v.is_finite())
            && self
                .backdrop_uniforms
                .motion_params
                .iter()
                .all(|v| v.is_finite())
    }

    /// Advances wipe transition, slash highlight sweep, and flash timer by `dt_secs`.
    pub fn tick(&mut self, dt_secs: f32) {
        let safe_dt = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(MAX_FG_DT_SECS)
        } else {
            0.0
        };
        if !self.elapsed_secs.is_finite() || self.elapsed_secs < 0.0 {
            self.elapsed_secs = 0.0;
        }
        if !self.wipe_raw_progress.is_finite() {
            self.wipe_raw_progress = 1.0;
        }
        if !self.wipe_progress.is_finite() {
            self.wipe_progress = 1.0;
        }
        if !self.slash_sweep_progress.is_finite() {
            self.slash_sweep_progress = 1.0;
        }
        if !self.wipe_angle_deg.is_finite() {
            self.wipe_angle_deg = 0.0;
        }
        if self.flash_frames_remaining > 0 {
            self.flash_frames_remaining -= 1;
        }
        self.elapsed_secs += safe_dt;
        self.backdrop_uniforms.motion_params[2] = self.elapsed_secs;

        if self.reduced_motion {
            self.wipe_raw_progress = 1.0;
            self.wipe_progress = evaluate_wipe_progress(1.0, MotionMode::ReducedMotion);
            self.slash_sweep_progress = 1.0;
            self.flash_frames_remaining = 0;
            self.wipe_uniforms.wipe_params[0] = 1.0;
            self.wipe_uniforms.flash_params[0] = 0.0;
            self.panel_uniforms.brush_params[2] = 1.0;
            self.panel_uniforms.flash_params[0] = 0.0;
            return;
        }

        let preset = self.preset();
        let dt_ms = safe_dt * 1000.0;
        if self.wipe_raw_progress < 1.0 {
            let dur = preset.wipe_duration_ms.max(1.0);
            self.wipe_raw_progress = (self.wipe_raw_progress + dt_ms / dur).clamp(0.0, 1.0);
            let eased = exp_ease_out(self.wipe_raw_progress, 4.8);
            self.wipe_progress = evaluate_wipe_progress(eased, MotionMode::Standard);
        }
        if self.slash_sweep_progress < 1.0 {
            let dur = preset.brush_sweep_ms.max(1.0);
            self.slash_sweep_progress = (self.slash_sweep_progress + dt_ms / dur).clamp(0.0, 1.0);
        }

        let flash_f = if self.is_flash_active() { 1.0 } else { 0.0 };
        self.wipe_uniforms.wipe_params[0] = self.wipe_progress;
        self.wipe_uniforms.flash_params[0] = flash_f;
        self.panel_uniforms.brush_params[2] = exp_ease_out(self.slash_sweep_progress, 4.5);
        self.panel_uniforms.flash_params[0] = flash_f;
    }

    /// Drains pending [`UiSfxEvent`]s queued since the last flush.
    pub fn drain_sfx(&mut self) -> Vec<UiSfxEvent> {
        std::mem::take(&mut self.pending_sfx)
    }

    fn trigger_transition_internal(
        &mut self,
        sfx_kind: UiSfxKind,
        pan: f32,
        intensity: f32,
        allow_flash: bool,
    ) {
        self.enqueue_sfx(sfx_kind, pan, intensity);
        let preset = self.preset();
        self.wipe_duration_ms = preset.wipe_duration_ms;
        self.wipe_angle_deg = preset.diagonal_split_deg;

        if self.reduced_motion {
            self.wipe_raw_progress = 1.0;
            self.wipe_progress = 1.0;
            self.slash_sweep_progress = 1.0;
            self.flash_frames_remaining = 0;
            self.wipe_uniforms.wipe_params[0] = 1.0;
            self.wipe_uniforms.flash_params[0] = 0.0;
            self.panel_uniforms.brush_params[2] = 1.0;
            self.panel_uniforms.flash_params[0] = 0.0;
            self.snap_epoch = self.snap_epoch.saturating_add(1);
            return;
        }

        self.wipe_raw_progress = 0.0;
        self.wipe_progress = 0.0;
        self.slash_sweep_progress = 0.0;
        self.wipe_uniforms.wipe_params[0] = 0.0;
        self.panel_uniforms.brush_params[2] = 0.0;

        if allow_flash && preset.confirm_flash_frames > 0 {
            self.flash_frames_remaining = preset.confirm_flash_frames;
            self.enqueue_sfx(UiSfxKind::FlashInvert, 0.0, 0.78);
        }
    }

    fn enqueue_sfx(&mut self, kind: UiSfxKind, pan: f32, intensity: f32) {
        let ev = UiSfxEvent::new(kind, pan, intensity);
        self.sfx_counts.record(ev.kind);
        self.pending_sfx.push(ev);
        let overflow = self.pending_sfx.len().saturating_sub(MAX_PENDING_SFX);
        if overflow > 0 {
            self.pending_sfx.drain(..overflow);
        }
    }
}

/// Component describing a skewed cutout foreground panel backed by `SkewedPanelUniforms`.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct KineticSkewedPanel {
    /// Semantic panel role.
    pub role: KineticPanelRole,
    /// Horizontal panel skew angle in degrees.
    pub skew_deg: f32,
    /// Cutout drop-backing offset `[dx, dy]` in pixels.
    pub backing_offset_px: [f32; 2],
    /// Packed shader uniform descriptor for GPU-capable backends.
    pub uniforms: SkewedPanelUniforms,
}

impl KineticSkewedPanel {
    /// Constructs a skewed panel descriptor derived from the active [`KineticThemePreset`].
    #[must_use]
    pub fn from_preset(role: KineticPanelRole, preset: &KineticThemePreset) -> Self {
        let scale = match role {
            KineticPanelRole::TopNavBar | KineticPanelRole::SettingsBar => 0.35,
            KineticPanelRole::MainMenuShell | KineticPanelRole::LobbyShell => 0.25,
            KineticPanelRole::PlayModeHub => 0.55,
            KineticPanelRole::DeckbuilderHeader | KineticPanelRole::DeckbuilderFormatTabs => 0.65,
            KineticPanelRole::LobbyControlsBar => 0.50,
        };
        let skew_deg = (preset.panel_skew_deg * scale)
            .clamp(-MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_ROTATION_DEG);
        let uniforms = SkewedPanelUniforms::from_preset(preset);
        Self {
            role,
            skew_deg,
            backing_offset_px: [
                (uniforms.geom_params[2] * 180.0).clamp(-8.0, 8.0),
                (uniforms.geom_params[3] * 180.0).clamp(-8.0, 8.0),
            ],
            uniforms,
        }
    }
}

/// Component marking a brushstroke / slash highlight stripe plate.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct KineticSlashPlate {
    /// Semantic panel role hosting this plate.
    pub role: KineticPanelRole,
    /// Current sweep completion in `[0.0, 1.0]`.
    pub sweep_progress: f32,
    /// Sweep animation duration in milliseconds.
    pub duration_ms: f32,
    /// Slash slant angle in degrees.
    pub angle_deg: f32,
    /// True when the associated panel/tab is currently active.
    pub active: bool,
}

/// Component marking a decorative layered ghost typography watermark.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct KineticGhostTypography {
    /// Semantic panel role hosting this ghost text.
    pub role: KineticPanelRole,
    /// Pure-ASCII watermark string rendered behind the header.
    pub text: String,
    /// Offset `[dx, dy]` in pixels relative to the host container.
    pub offset_px: [f32; 2],
    /// Display tilt angle in degrees (collapsed to `0.0` under reduced motion).
    pub tilt_deg: f32,
    /// Watermark opacity in `[0.0, 1.0]`.
    pub opacity: f32,
}

/// Marker component tagging the non-blocking diagonal transition wipe overlay.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticWipeOverlayMarker;

/// Marker component tagging the theme switcher / motion / skip controls bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticThemeSwitcherBarMarker;

/// Marker component tagging a specific theme preset switcher pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticThemePillMarker(pub KineticThemeStyle);

/// Marker component tagging the reduced-motion accessibility toggle pill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticReducedMotionToggleMarker;

/// Marker component tagging the `0 ms` instant transition skip button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticSkipTransitionButtonMarker;

/// Marker component tagging the kinetic foreground root container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticForegroundRootMarker;

/// Marker component tagging a cutout offset backing strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct KineticCutoutBackingMarker;

/// Analytical spring controller attached to kinetic foreground interactive controls.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct KineticSpringControl {
    /// Control archetype governing resting hover/press feel.
    pub role: KineticControlRole,
    /// Subtle resting tilt/skew hint derived from the active theme preset.
    pub base_skew_deg: f32,
    /// Target scale multiplier on hover.
    pub hover_pop_scale: f32,
    /// Target scale multiplier while pressed.
    pub press_scale: f32,
    /// Target horizontal kick shift (px) on hover/active state.
    pub shift_x_px: f32,
    /// Stereo pan in `[-1.0, 1.0]` used when emitting hover/confirm SFX.
    pub pan: f32,
    /// True when this control represents an active/selected tab or preset.
    pub is_active: bool,
    /// Previous frame hover state for rising-edge SFX emission.
    pub was_hovered: bool,
    /// Previous frame pressed state for rising-edge SFX emission.
    pub was_pressed: bool,
    /// Last synced global `snap_epoch`.
    pub last_snap_epoch: u64,
    /// Analytical spring driving uniform button scale.
    pub scale: SpringScalar,
    /// Analytical spring driving horizontal nudge offset (px).
    pub offset_x: SpringScalar,
    /// Analytical spring driving tilt/rotation accent (deg).
    pub tilt_deg: SpringScalar,
}

impl KineticSpringControl {
    /// Constructs a spring control tuned to `preset`.
    #[must_use]
    pub fn for_preset(
        role: KineticControlRole,
        preset: &KineticThemePreset,
        is_active: bool,
        pan: f32,
    ) -> Self {
        let params = SpringParams::from_overshoot_and_settle_ms(
            preset.target_overshoot_ratio,
            preset.brush_sweep_ms.clamp(120.0, 320.0),
        );
        let safe_pan = if pan.is_finite() {
            pan.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let rest_shift = if is_active {
            role.hover_shift_x_px() * 0.5
        } else {
            0.0
        };
        let base_skew_deg = (preset.tab_skew_deg * 0.14).clamp(-3.0, 3.0);
        Self {
            role,
            base_skew_deg,
            hover_pop_scale: role.hover_scale().min(MAX_KINETIC_SPRING_SCALE),
            press_scale: role.press_scale().max(MIN_KINETIC_SPRING_SCALE),
            shift_x_px: role.hover_shift_x_px().min(MAX_KINETIC_OFFSET_PX),
            pan: safe_pan,
            is_active,
            was_hovered: false,
            was_pressed: false,
            last_snap_epoch: 0,
            scale: SpringScalar::new(1.0, params),
            offset_x: SpringScalar::new(rest_shift, params),
            tilt_deg: SpringScalar::new(if is_active { base_skew_deg } else { 0.0 }, params),
        }
    }

    /// Re-tunes spring oscillator parameters when the active theme preset changes.
    pub fn sync_preset(&mut self, preset: &KineticThemePreset) {
        let params = SpringParams::from_overshoot_and_settle_ms(
            preset.target_overshoot_ratio,
            preset.brush_sweep_ms.clamp(120.0, 320.0),
        );
        self.scale.params = params;
        self.offset_x.params = params;
        self.tilt_deg.params = params;
        self.base_skew_deg = (preset.tab_skew_deg * 0.14).clamp(-3.0, 3.0);
    }

    /// Feeds hover/pressed state into spring targets and returns any rising-edge SFX cue.
    pub fn apply_interaction(
        &mut self,
        hovered: bool,
        pressed: bool,
        motion_mode: MotionMode,
    ) -> Option<UiSfxKind> {
        let mut sfx = None;
        if pressed && !self.was_pressed {
            sfx = Some(UiSfxKind::ConfirmSlash);
        } else if hovered && !self.was_hovered {
            sfx = Some(UiSfxKind::HoverTick);
        }
        self.was_hovered = hovered;
        self.was_pressed = pressed;

        let target_scale = if pressed {
            self.press_scale
        } else if hovered {
            self.hover_pop_scale
        } else {
            1.0
        };
        let target_offset = if pressed {
            self.shift_x_px * 0.25
        } else if hovered {
            self.shift_x_px
        } else if self.is_active {
            self.shift_x_px * 0.5
        } else {
            0.0
        };
        let target_tilt = if motion_mode.is_reduced() {
            0.0
        } else if hovered || self.is_active {
            self.base_skew_deg
        } else {
            0.0
        };

        self.scale.set_target(target_scale, motion_mode);
        self.offset_x.set_target(target_offset, motion_mode);
        self.tilt_deg.set_target(target_tilt, motion_mode);
        sfx
    }

    /// Snaps all spring channels directly to their current resting targets (`0 ms` skip).
    pub fn snap_to_rest(&mut self) {
        let ts = if self.scale.target.is_finite() {
            self.scale
                .target
                .clamp(MIN_KINETIC_SPRING_SCALE, MAX_KINETIC_SPRING_SCALE)
        } else {
            1.0
        };
        let ox = if self.offset_x.target.is_finite() {
            self.offset_x
                .target
                .clamp(-MAX_KINETIC_OFFSET_PX, MAX_KINETIC_OFFSET_PX)
        } else {
            0.0
        };
        let rot = if self.tilt_deg.target.is_finite() {
            self.tilt_deg
                .target
                .clamp(-MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_ROTATION_DEG)
        } else {
            0.0
        };
        self.scale.snap_to(ts);
        self.offset_x.snap_to(ox);
        self.tilt_deg.snap_to(rot);
    }

    /// Steps all three analytical harmonic springs by `dt_secs`.
    pub fn step(&mut self, dt_secs: f32, motion_mode: MotionMode) {
        let safe_dt = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs.min(MAX_FG_DT_SECS)
        } else {
            0.0
        };
        let _ = self.scale.step(safe_dt, motion_mode);
        let _ = self.offset_x.step(safe_dt, motion_mode);
        let _ = self.tilt_deg.step(safe_dt, motion_mode);
    }

    /// Projects current spring state into a safe, bounded, finite Bevy [`UiTransform`].
    #[must_use]
    pub fn to_ui_transform(&self, motion_mode: MotionMode) -> UiTransform {
        let s = if self.scale.value.is_finite() {
            self.scale
                .value
                .clamp(MIN_KINETIC_SPRING_SCALE, MAX_KINETIC_SPRING_SCALE)
        } else {
            1.0
        };
        let ox = if self.offset_x.value.is_finite() {
            self.offset_x
                .value
                .clamp(-MAX_KINETIC_OFFSET_PX, MAX_KINETIC_OFFSET_PX)
        } else {
            0.0
        };
        let rot_deg = if motion_mode.is_reduced() || !self.tilt_deg.value.is_finite() {
            0.0
        } else {
            self.tilt_deg
                .value
                .clamp(-MAX_KINETIC_ROTATION_DEG, MAX_KINETIC_ROTATION_DEG)
        };
        UiTransform {
            translation: Val2::px(ox, 0.0),
            scale: Vec2::splat(s),
            rotation: Rot2::degrees(rot_deg),
        }
    }

    /// Returns `true` when all spring channels have settled near rest.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.scale.is_settled(0.002)
            && self.offset_x.is_settled(0.05)
            && self.tilt_deg.is_settled(0.05)
    }

    /// Returns `true` when every spring value and velocity is finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.scale.value.is_finite()
            && self.scale.velocity.is_finite()
            && self.offset_x.value.is_finite()
            && self.offset_x.velocity.is_finite()
            && self.tilt_deg.value.is_finite()
            && self.tilt_deg.velocity.is_finite()
    }
}

/// Spawns compact theme switcher (`PunkCutout` / `PainterlySerif` / `StickerOrbit`),
/// `Reduced Motion`, and `0 ms` `Skip` pills safe at `1280x720` and `1920x1080`.
#[allow(deprecated)]
pub fn spawn_kinetic_theme_controls(
    parent: &mut ChildSpawnerCommands,
    fg: &KineticForegroundState,
) {
    let preset = fg.preset();
    let colors = fg.palette_colors();
    let motion_mode = fg.motion_mode();

    parent
        .spawn((
            KineticThemeSwitcherBarMarker,
            KineticSkewedPanel::from_preset(KineticPanelRole::SettingsBar, &preset),
            Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                row_gap: Val::Px(2.0),
                flex_shrink: 1.0,
                ..Default::default()
            },
        ))
        .with_children(|bar| {
            for (idx, style) in KineticThemeStyle::ALL.into_iter().enumerate() {
                let active = fg.style == style;
                let pan = (idx as f32 - 1.0) * 0.35;
                let ctrl = KineticSpringControl::for_preset(
                    KineticControlRole::ThemePill,
                    &preset,
                    active,
                    pan,
                );
                let tf = ctrl.to_ui_transform(motion_mode);
                bar.spawn((
                    KineticThemePillMarker(style),
                    ArenaButtonAction::KineticSelectStyle(style),
                    Interaction::default(),
                    ctrl,
                    tf,
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(if active { 1.5 } else { 1.0 })),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(if active {
                        colors.accent
                    } else {
                        colors.panel_base
                    }),
                    BorderColor::all(if active {
                        colors.edge_highlight
                    } else {
                        colors.watermark
                    }),
                ))
                .with_children(|pill| {
                    pill.spawn((
                        Text::new(style.display_name()),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.0),
                            ..Default::default()
                        },
                        TextColor(if active { colors.backdrop } else { colors.ink }),
                    ));
                });
            }

            let rm_active = fg.reduced_motion;
            let rm_ctrl = KineticSpringControl::for_preset(
                KineticControlRole::ThemePill,
                &preset,
                rm_active,
                0.55,
            );
            let rm_tf = rm_ctrl.to_ui_transform(motion_mode);
            bar.spawn((
                KineticReducedMotionToggleMarker,
                ArenaButtonAction::KineticToggleReducedMotion,
                Interaction::default(),
                rm_ctrl,
                rm_tf,
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(if rm_active {
                    colors.edge_highlight
                } else {
                    colors.panel_base
                }),
                BorderColor::all(colors.accent),
            ))
            .with_children(|pill| {
                pill.spawn((
                    Text::new(if rm_active {
                        "Motion: Reduced"
                    } else {
                        "Motion: Full"
                    }),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(if rm_active {
                        colors.backdrop
                    } else {
                        colors.ink
                    }),
                ));
            });

            let skip_ctrl = KineticSpringControl::for_preset(
                KineticControlRole::ThemePill,
                &preset,
                false,
                0.75,
            );
            let skip_tf = skip_ctrl.to_ui_transform(motion_mode);
            bar.spawn((
                KineticSkipTransitionButtonMarker,
                ArenaButtonAction::KineticSkipTransition,
                Interaction::default(),
                skip_ctrl,
                skip_tf,
                Node {
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    flex_shrink: 0.0,
                    ..Default::default()
                },
                BackgroundColor(colors.panel_base),
                BorderColor::all(colors.edge_highlight),
            ))
            .with_children(|pill| {
                pill.spawn((
                    Text::new("Skip 0ms"),
                    TextFont {
                        font_size: bevy::text::FontSize::Px(10.0),
                        ..Default::default()
                    },
                    TextColor(colors.ink),
                ));
            });
        });
}

/// Computed anchor, font size, offset, and opacity cap for a ghost typography watermark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KineticGhostPlacement {
    /// Horizontal start anchor from the left edge, if left-anchored.
    pub left_px: Option<f32>,
    /// Horizontal end anchor from the right edge, if right-anchored.
    pub right_px: Option<f32>,
    /// Vertical anchor relative to the container top edge, if top-anchored.
    pub top_px: Option<f32>,
    /// Vertical anchor relative to the container bottom edge, if bottom-anchored.
    pub bottom_px: Option<f32>,
    /// Additional `UiTransform` translation offset in logical pixels.
    pub offset_px: [f32; 2],
    /// Font size in logical pixels.
    pub font_size_px: f32,
    /// Maximum allowed watermark alpha for this role.
    pub max_opacity: f32,
}

/// Returns the deterministic layout placement for a ghost watermark role.
///
/// `LobbyShell` and `DeckbuilderHeader` anchor to the bottom-right corner of
/// their full-height shell container with a lower opacity ceiling so slanted
/// watermarks stay completely clear of both the top-left header titles and the
/// top-right action buttons (`Import / Export`, `Motion: Full`, `Skip 0ms`).
#[must_use]
pub const fn kinetic_ghost_placement(role: KineticPanelRole) -> KineticGhostPlacement {
    match role {
        KineticPanelRole::MainMenuShell => KineticGhostPlacement {
            left_px: Some(12.0),
            right_px: None,
            top_px: Some(-4.0),
            bottom_px: None,
            offset_px: [12.0, -4.0],
            font_size_px: 42.0,
            max_opacity: 0.16,
        },
        KineticPanelRole::LobbyShell => KineticGhostPlacement {
            left_px: None,
            right_px: Some(18.0),
            top_px: None,
            bottom_px: Some(14.0),
            offset_px: [0.0, 0.0],
            font_size_px: 26.0,
            max_opacity: 0.08,
        },
        KineticPanelRole::DeckbuilderHeader => KineticGhostPlacement {
            left_px: None,
            right_px: Some(18.0),
            top_px: None,
            bottom_px: Some(14.0),
            offset_px: [0.0, 0.0],
            font_size_px: 24.0,
            max_opacity: 0.08,
        },
        _ => KineticGhostPlacement {
            left_px: Some(12.0),
            right_px: None,
            top_px: Some(-4.0),
            bottom_px: None,
            offset_px: [12.0, -4.0],
            font_size_px: 22.0,
            max_opacity: 0.16,
        },
    }
}

/// Spawns a non-interactive clipped layered ghost typography watermark behind a header.
pub fn spawn_kinetic_ghost_layer(
    parent: &mut ChildSpawnerCommands,
    role: KineticPanelRole,
    text: impl Into<String>,
    fg: &KineticForegroundState,
) {
    let preset = fg.preset();
    let colors = fg.palette_colors();
    let raw_tilt = if preset.title_tilt_deg.is_finite() {
        preset.title_tilt_deg.clamp(-12.0, 12.0)
    } else {
        0.0
    };
    let tilt_deg = if fg.reduced_motion { 0.0 } else { raw_tilt };
    let label = text.into();
    let placement = kinetic_ghost_placement(role);
    let max_alpha = if placement.max_opacity.is_finite() {
        placement.max_opacity.clamp(0.03, 0.16)
    } else {
        0.08
    };
    let opacity = if preset.palette.watermark[3].is_finite() {
        preset.palette.watermark[3].clamp(0.03, max_alpha)
    } else {
        0.03
    };
    let watermark_color = colors.watermark.with_alpha(opacity);

    parent.spawn((
        KineticGhostTypography {
            role,
            text: label.clone(),
            offset_px: placement.offset_px,
            tilt_deg,
            opacity,
        },
        Node {
            position_type: PositionType::Absolute,
            left: placement.left_px.map_or(Val::Auto, Val::Px),
            right: placement.right_px.map_or(Val::Auto, Val::Px),
            top: placement.top_px.map_or(Val::Auto, Val::Px),
            bottom: placement.bottom_px.map_or(Val::Auto, Val::Px),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        UiTransform {
            translation: Val2::px(placement.offset_px[0], placement.offset_px[1]),
            scale: Vec2::ONE,
            rotation: Rot2::degrees(tilt_deg),
        },
        ZIndex(0),
        Text::new(label),
        TextFont {
            font_size: bevy::text::FontSize::Px(placement.font_size_px),
            ..Default::default()
        },
        TextColor(watermark_color),
    ));
}

/// Spawns a thin clipped brushstroke/slash highlight accent plate along a header or active tab.
pub fn spawn_kinetic_slash_plate(
    parent: &mut ChildSpawnerCommands,
    role: KineticPanelRole,
    fg: &KineticForegroundState,
    active: bool,
) {
    let preset = fg.preset();
    let colors = fg.palette_colors();
    let angle_deg = if fg.reduced_motion {
        0.0
    } else {
        (preset.diagonal_split_deg * 0.25).clamp(-8.0, 8.0)
    };
    let width_pct =
        (clamp_unit_finite(fg.slash_sweep_progress) * 100.0).max(if active { 28.0 } else { 0.0 });

    parent.spawn((
        KineticSlashPlate {
            role,
            sweep_progress: fg.slash_sweep_progress,
            duration_ms: preset.brush_sweep_ms,
            angle_deg,
            active,
        },
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            bottom: Val::Px(0.0),
            width: Val::Percent(width_pct),
            height: Val::Px(if active { 3.0 } else { 2.0 }),
            overflow: Overflow::clip(),
            ..Default::default()
        },
        UiTransform {
            translation: Val2::ZERO,
            scale: Vec2::ONE,
            rotation: Rot2::degrees(angle_deg * 0.15),
        },
        BackgroundColor(if active {
            colors.accent
        } else {
            colors.slash_tint
        }),
    ));
}

/// Spawns a subtle clipped cutout backing accent bar at the edge of a skewed panel.
pub fn spawn_kinetic_cutout_backing(
    parent: &mut ChildSpawnerCommands,
    fg: &KineticForegroundState,
) {
    let colors = fg.palette_colors();
    parent.spawn((
        KineticCutoutBackingMarker,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Px(4.0),
            height: Val::Percent(100.0),
            ..Default::default()
        },
        BackgroundColor(colors.accent),
    ));
}

/// Spawns a crisp halftone/starburst diagonal accent divider strip across a hero header.
/// All child segments carry explicit non-zero pixel heights so visual QA reports zero
/// degenerate nodes.
pub fn spawn_kinetic_starburst_strip(
    parent: &mut ChildSpawnerCommands,
    fg: &KineticForegroundState,
) {
    let colors = p5_menu_palette(fg.style);
    let tilt = if fg.reduced_motion {
        0.0
    } else {
        P5_SLANT_DEG * 0.5
    };
    parent
        .spawn((
            KineticStarburstStripMarker,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(8.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..Default::default()
            },
            BackgroundColor(colors.backdrop),
        ))
        .with_children(|strip| {
            for idx in 0..9u8 {
                let seg_color = match idx % 3 {
                    0 => colors.accent,
                    1 => colors.edge_highlight,
                    _ => P5_GOLD,
                };
                strip.spawn((
                    Node {
                        width: Val::Px(if idx == 4 { 84.0 } else { 42.0 }),
                        height: Val::Px(4.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    UiTransform {
                        translation: Val2::ZERO,
                        scale: Vec2::ONE,
                        rotation: Rot2::degrees(tilt),
                    },
                    BackgroundColor(seg_color),
                ));
            }
        });
}

/// Spawns the diagonal `-6 deg` slanted `PunkCutout` callout rail containing prominent
/// spring-animated cards for Commander, Deckbuilder, Lobby & Rule-0, Lapidary Forge,
/// Story & Roguelike, Live Settings, and Downloads.
pub fn spawn_kinetic_callout_rail(parent: &mut ChildSpawnerCommands, fg: &KineticForegroundState) {
    let preset = fg.preset();
    let colors = p5_menu_palette(fg.style);
    let motion_mode = fg.motion_mode();
    let slant_deg = if fg.reduced_motion { 0.0 } else { P5_SLANT_DEG };

    let entries: [(u8, &str, &str, ArenaButtonAction); 7] = [
        (0, "COMMANDER", "4p Pod", ArenaButtonAction::PlaySoloVsBots),
        (
            1,
            "DECKBUILDER",
            "100-Card",
            ArenaButtonAction::OpenDeckbuilder,
        ),
        (
            2,
            "LOBBY & RULE-0",
            "Privacy",
            ArenaButtonAction::OpenLobbyBrowser,
        ),
        (
            3,
            "LAPIDARY FORGE",
            "Gems",
            ArenaButtonAction::HubOpenTab(DesktopHubTab::DeckVaultAndGoldfish),
        ),
        (
            4,
            "STORY & ROGUELIKE",
            "Campaign",
            ArenaButtonAction::HubOpenTab(DesktopHubTab::RoguelikeAndBetrayal),
        ),
        (
            5,
            "LIVE SETTINGS",
            "0-Restart",
            ArenaButtonAction::HubOpenTab(DesktopHubTab::PerfHud),
        ),
        (
            6,
            "DOWNLOADS",
            "5-Plat",
            ArenaButtonAction::HubOpenTab(DesktopHubTab::ExpansionPacks),
        ),
    ];

    parent
        .spawn((
            KineticCalloutRailMarker,
            KineticSkewedPanel::from_preset(KineticPanelRole::PlayModeHub, &preset),
            Node {
                width: Val::Percent(98.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(2.0)),
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..Default::default()
            },
            BackgroundColor(colors.backdrop),
            BorderColor::all(colors.accent),
        ))
        .with_children(|rail| {
            for (idx, title, subtitle, action) in entries {
                let is_primary = idx == 0;
                let pan = (idx as f32 - 3.0) * 0.22;
                let mut ctrl = KineticSpringControl::for_preset(
                    KineticControlRole::ModeHubTile,
                    &preset,
                    is_primary,
                    pan,
                );
                ctrl.base_skew_deg = slant_deg;
                ctrl.tilt_deg = SpringScalar::new(
                    slant_deg,
                    SpringParams::from_overshoot_and_settle_ms(
                        preset.target_overshoot_ratio,
                        preset.brush_sweep_ms.clamp(120.0, 320.0),
                    ),
                );
                let tf = ctrl.to_ui_transform(motion_mode);

                let card_bg = if is_primary {
                    colors.accent
                } else {
                    colors.panel_base
                };
                let card_hover = if is_primary {
                    colors.edge_highlight
                } else {
                    colors.accent
                };
                let card_pressed = if is_primary {
                    P5_GOLD
                } else {
                    colors.edge_highlight
                };
                let card_border = if is_primary {
                    colors.edge_highlight
                } else {
                    P5_GOLD
                };
                let text_fg = if is_primary { P5_IVORY } else { colors.ink };

                #[allow(deprecated)]
                rail.spawn((
                    KineticModeCardMarker(idx),
                    action,
                    Interaction::default(),
                    ArenaButtonStyle {
                        normal: card_bg,
                        hover: card_hover,
                        pressed: card_pressed,
                    },
                    ctrl,
                    tf,
                    Node {
                        min_width: Val::Px(132.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                        border: UiRect {
                            left: Val::Px(4.0),
                            right: Val::Px(1.5),
                            top: Val::Px(1.5),
                            bottom: Val::Px(2.5),
                        },
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(1.0),
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(card_bg),
                    BorderColor::all(card_border),
                ))
                .with_children(|card| {
                    card.spawn((
                        Text::new(title),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(10.5),
                            ..Default::default()
                        },
                        TextColor(text_fg),
                    ));
                    card.spawn((
                        Text::new(subtitle),
                        TextFont {
                            font_size: bevy::text::FontSize::Px(9.0),
                            ..Default::default()
                        },
                        TextColor(if is_primary { P5_OBSIDIAN } else { P5_GOLD }),
                    ));
                });
            }
        });
}

/// Spawns the non-blocking diagonal transition wipe overlay (hidden once settled).
pub fn spawn_kinetic_wipe_overlay(parent: &mut ChildSpawnerCommands, fg: &KineticForegroundState) {
    let colors = fg.palette_colors();
    let active = !fg.is_wipe_settled() || fg.is_flash_active();
    let wipe_progress = clamp_unit_finite(fg.wipe_progress);
    let remaining_pct = ((1.0 - wipe_progress) * 100.0).clamp(0.0, 100.0);
    let bg = if fg.is_flash_active() {
        colors.edge_highlight
    } else {
        preset_color_to_bevy_ldr([
            fg.preset().palette.accent[0],
            fg.preset().palette.accent[1],
            fg.preset().palette.accent[2],
            (0.28 * (1.0 - wipe_progress)).clamp(0.0, 0.28),
        ])
    };
    parent.spawn((
        KineticWipeOverlayMarker,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            top: Val::Px(0.0),
            width: Val::Percent(if fg.is_flash_active() {
                100.0
            } else {
                remaining_pct
            }),
            height: Val::Percent(100.0),
            display: if active { Display::Flex } else { Display::None },
            overflow: Overflow::clip(),
            ..Default::default()
        },
        UiTransform {
            translation: Val2::ZERO,
            scale: Vec2::ONE,
            rotation: Rot2::degrees(if fg.reduced_motion {
                0.0
            } else {
                (fg.wipe_angle_deg * 0.1).clamp(-4.0, 4.0)
            }),
        },
        BackgroundColor(bg),
        ZIndex(90),
    ));
}

/// Headless-safe `Update` system stepping foreground wipes, slashes, ghost tilts, and SFX events.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_kinetic_foreground_state(
    time: Option<Res<Time>>,
    style: Res<KineticStyleSelection>,
    reduced_motion: Res<ReducedMotion>,
    session: Option<Res<ArenaGuiSessionResource>>,
    hub: Option<Res<DesktopModeHubResource>>,
    mut fg: ResMut<KineticForegroundState>,
    mut sfx_writer: MessageWriter<UiSfxEvent>,
    mut wipe_q: Query<
        (&mut Node, &mut BackgroundColor, &mut UiTransform),
        With<KineticWipeOverlayMarker>,
    >,
    mut slash_q: Query<
        (&mut KineticSlashPlate, &mut Node, &mut UiTransform),
        (With<KineticSlashPlate>, Without<KineticWipeOverlayMarker>),
    >,
    mut ghost_q: Query<
        (&mut KineticGhostTypography, &mut UiTransform),
        (
            With<KineticGhostTypography>,
            Without<KineticWipeOverlayMarker>,
            Without<KineticSlashPlate>,
        ),
    >,
) {
    fg.set_style(style.active());
    fg.set_reduced_motion(reduced_motion.enabled);

    if let Some(session_res) = session.as_deref() {
        let hub_tab = hub.as_deref().map_or(DesktopHubTab::None, |h| h.active_tab);
        let screen = session_res.gui.screen;
        if fg.active_screen != Some(screen) || fg.active_hub_tab != hub_tab {
            let kind = if screen == ArenaScreen::MainMenu && fg.active_screen.is_some() {
                UiSfxKind::BackCancel
            } else if fg.active_screen.is_none() {
                UiSfxKind::HoverTick
            } else {
                UiSfxKind::TabWhip
            };
            let pan = match screen {
                ArenaScreen::Deckbuilder => 0.35,
                ArenaScreen::MultiplayerLobby => -0.25,
                ArenaScreen::LiveTabletop => 0.0,
                _ => -0.15,
            };
            if fg.active_screen.is_none() {
                fg.active_screen = Some(screen);
                fg.active_hub_tab = hub_tab;
            } else {
                fg.trigger_navigation_wipe(screen, hub_tab, kind, pan);
            }
        }
    }

    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    fg.tick(dt);

    for event in fg.drain_sfx() {
        sfx_writer.write(event);
    }

    let colors = fg.palette_colors();
    let wipe_active = !fg.is_wipe_settled() || fg.is_flash_active();
    let wipe_progress = clamp_unit_finite(fg.wipe_progress);
    let remaining_pct = ((1.0 - wipe_progress) * 100.0).clamp(0.0, 100.0);
    let wipe_rot = if fg.reduced_motion || !fg.wipe_angle_deg.is_finite() {
        0.0
    } else {
        (fg.wipe_angle_deg * 0.1).clamp(-4.0, 4.0)
    };
    let wipe_bg = if fg.is_flash_active() {
        colors.edge_highlight
    } else {
        preset_color_to_bevy_ldr([
            fg.preset().palette.accent[0],
            fg.preset().palette.accent[1],
            fg.preset().palette.accent[2],
            (0.28 * (1.0 - wipe_progress)).clamp(0.0, 0.28),
        ])
    };
    for (mut node, mut bg, mut tf) in &mut wipe_q {
        node.display = if wipe_active {
            Display::Flex
        } else {
            Display::None
        };
        node.width = Val::Percent(if fg.is_flash_active() {
            100.0
        } else {
            remaining_pct
        });
        bg.0 = wipe_bg;
        tf.rotation = Rot2::degrees(wipe_rot);
    }

    let sweep = exp_ease_out(clamp_unit_finite(fg.slash_sweep_progress), 4.5);
    for (mut plate, mut node, mut tf) in &mut slash_q {
        plate.sweep_progress = sweep;
        plate.angle_deg = if fg.reduced_motion {
            0.0
        } else {
            (fg.preset().diagonal_split_deg * 0.25).clamp(-8.0, 8.0)
        };
        node.width = Val::Percent((sweep * 100.0).max(if plate.active { 28.0 } else { 0.0 }));
        tf.rotation = Rot2::degrees(plate.angle_deg * 0.15);
    }

    let target_tilt = if fg.reduced_motion {
        0.0
    } else {
        fg.preset().title_tilt_deg.clamp(-12.0, 12.0)
    };
    for (mut ghost, mut tf) in &mut ghost_q {
        ghost.tilt_deg = target_tilt;
        tf.rotation = Rot2::degrees(target_tilt);
    }
}

#[allow(deprecated)]
type KineticSpringControlQuery<'a> = (
    &'a mut KineticSpringControl,
    &'a mut UiTransform,
    Option<&'a Interaction>,
    Has<Pressed>,
    Has<KineticModeCardMarker>,
);

/// Headless-safe `Update` system stepping analytical springs on all foreground controls.
#[allow(deprecated)]
pub fn sync_kinetic_spring_controls(
    time: Option<Res<Time>>,
    style: Res<KineticStyleSelection>,
    reduced_motion: Res<ReducedMotion>,
    mut fg: ResMut<KineticForegroundState>,
    mut sfx_writer: MessageWriter<UiSfxEvent>,
    mut query: Query<KineticSpringControlQuery<'_>>,
) {
    let dt = time.map_or(1.0 / 60.0, |t| t.delta_secs());
    let preset = style.preset();
    let motion_mode = if reduced_motion.enabled {
        MotionMode::ReducedMotion
    } else {
        MotionMode::Standard
    };
    let snap_epoch = fg.snap_epoch;

    for (mut ctrl, mut tf, interaction, is_pressed_marker, is_mode_card) in &mut query {
        ctrl.sync_preset(&preset);
        if is_mode_card {
            ctrl.base_skew_deg = if reduced_motion.enabled {
                0.0
            } else {
                P5_SLANT_DEG
            };
        }
        let hovered = matches!(interaction, Some(Interaction::Hovered));
        let pressed = is_pressed_marker || matches!(interaction, Some(Interaction::Pressed));

        if let Some(sfx_kind) = ctrl.apply_interaction(hovered, pressed, motion_mode) {
            let intensity = match sfx_kind {
                UiSfxKind::HoverTick => 0.30,
                UiSfxKind::ConfirmSlash => 0.78,
                _ => 0.60,
            };
            let ev = UiSfxEvent::new(sfx_kind, ctrl.pan, intensity);
            fg.sfx_counts.record(ev.kind);
            sfx_writer.write(ev);
        }

        if ctrl.last_snap_epoch != snap_epoch {
            ctrl.last_snap_epoch = snap_epoch;
            ctrl.snap_to_rest();
        } else {
            ctrl.step(dt, motion_mode);
        }

        *tf = ctrl.to_ui_transform(motion_mode);
    }
}

#[cfg(test)]
mod ghost_watermark_tests {
    use super::*;

    #[test]
    fn lobby_and_deckbuilder_watermarks_clear_top_bar_buttons_and_cap_opacity() {
        let menu = kinetic_ghost_placement(KineticPanelRole::MainMenuShell);
        assert_eq!(menu.left_px, Some(12.0));
        assert_eq!(menu.right_px, None);
        assert_eq!(menu.top_px, Some(-4.0));
        assert_eq!(menu.bottom_px, None);
        assert_eq!(menu.font_size_px, 42.0);

        for role in [
            KineticPanelRole::LobbyShell,
            KineticPanelRole::DeckbuilderHeader,
        ] {
            let p = kinetic_ghost_placement(role);
            assert_eq!(p.left_px, None, "role={role:?} must not anchor top-left");
            assert_eq!(
                p.top_px, None,
                "role={role:?} must not sit in the top header button band"
            );
            assert!(p.right_px.is_some_and(|r| r >= 16.0));
            assert!(p.bottom_px.is_some_and(|b| b >= 12.0));
            assert_eq!(p.offset_px, [0.0, 0.0]);
            assert!(p.max_opacity <= 0.09);
        }
    }

    #[test]
    fn spawn_kinetic_ghost_layer_applies_clamped_opacity_and_bottom_right_anchor() {
        let mut world = bevy::ecs::world::World::new();
        let fg = KineticForegroundState::new(KineticThemeStyle::PunkCutout, false);
        let root = world.spawn(Node::default()).id();
        world.commands().entity(root).with_children(|parent| {
            spawn_kinetic_ghost_layer(
                parent,
                KineticPanelRole::DeckbuilderHeader,
                "DECKBUILDER",
                &fg,
            );
            spawn_kinetic_ghost_layer(parent, KineticPanelRole::LobbyShell, "POD LOBBY", &fg);
        });
        world.flush();

        let mut q = world.query::<(&KineticGhostTypography, &Node, &TextColor)>();
        let items: Vec<_> = q.iter(&world).collect();
        assert_eq!(items.len(), 2);
        for (ghost, node, color) in items {
            assert_eq!(node.left, Val::Auto);
            assert_eq!(node.top, Val::Auto);
            assert_eq!(node.right, Val::Px(18.0));
            assert_eq!(node.bottom, Val::Px(14.0));
            assert!(ghost.opacity >= 0.03 && ghost.opacity <= 0.08);
            assert!((color.0.alpha() - ghost.opacity).abs() < 1e-5);
        }
    }
}
