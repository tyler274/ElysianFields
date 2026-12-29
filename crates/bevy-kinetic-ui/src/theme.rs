//! Clean-room 3-style kinetic menu theme presets and accessibility motion modes.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Global motion preference used to enforce instant-snap accessibility behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MotionMode {
    /// Full harmonic spring physics, camera choreography, and wipe sweeps.
    #[default]
    Standard,
    /// Instant-snap transitions, clamped shader drift, and flash suppression.
    ReducedMotion,
}

impl MotionMode {
    /// Returns `true` when reduced motion is active.
    #[must_use]
    pub const fn is_reduced(self) -> bool {
        matches!(self, Self::ReducedMotion)
    }
}

/// Three neutral clean-room visual and kinetic design archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum KineticThemeStyle {
    /// Sharp comic silhouette collage with hard cuts, tilted titles, and invert flashes.
    PunkCutout,
    /// Brushstroke diorama framing with steep root Dutch roll and serif typography.
    PainterlySerif,
    /// State-driven 3D camera orbit with skewed parallelogram tabs and spring overshoot.
    #[default]
    StickerOrbit,
}

impl KineticThemeStyle {
    /// All three built-in kinetic menu design styles.
    pub const ALL: [Self; 3] = [Self::PunkCutout, Self::PainterlySerif, Self::StickerOrbit];

    /// Construct the canonical preset for this style.
    #[must_use]
    pub const fn preset(self) -> KineticThemePreset {
        match self {
            Self::PunkCutout => KineticThemePreset::punk_cutout(),
            Self::PainterlySerif => KineticThemePreset::painterly_serif(),
            Self::StickerOrbit => KineticThemePreset::sticker_orbit(),
        }
    }

    /// Neutral display name suitable for UI labels and logs.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::PunkCutout => "PunkCutout",
            Self::PainterlySerif => "PainterlySerif",
            Self::StickerOrbit => "StickerOrbit",
        }
    }
}

/// Color palette (linear-friendly normalized RGBA `[0.0, 1.0]`) for a theme preset.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KineticPalette {
    /// Deep canvas or card backdrop color.
    pub backdrop: [f32; 4],
    /// Primary foreground panel surface.
    pub panel_base: [f32; 4],
    /// Crisp drop-backing or silhouette shadow offset color.
    pub backing: [f32; 4],
    /// High-visibility active selection or brushstroke sweep accent.
    pub accent: [f32; 4],
    /// Secondary slash/edge or border highlight color.
    pub edge_highlight: [f32; 4],
    /// Primary readable foreground ink color.
    pub ink: [f32; 4],
    /// Subtle repeating halftone or ghost watermark tint.
    pub watermark: [f32; 4],
}

/// Quantitative layout, camera, timing, and spring parameters for a kinetic menu style.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KineticThemePreset {
    /// Archetype identifier.
    pub style: KineticThemeStyle,
    /// Diagonal screen split / wipe slant in degrees.
    pub diagonal_split_deg: f32,
    /// Trapezoid or parallelogram panel horizontal skew angle in degrees.
    pub panel_skew_deg: f32,
    /// Display title tilt angle in degrees.
    pub title_tilt_deg: f32,
    /// Root pause screen camera Dutch roll in degrees.
    pub root_camera_roll_deg: f32,
    /// Low-angle skill inspection camera Dutch roll in degrees.
    pub skill_shot_roll_deg: f32,
    /// Horizontal screen-space framing anchor for the live 3D subject (`0.0` center, `+0.55` right).
    pub subject_screen_offset_x: f32,
    /// Rear/side equipment orbit yaw sweep in degrees.
    pub equipment_orbit_yaw_deg: f32,
    /// Primary screen wipe transition duration in milliseconds.
    pub wipe_duration_ms: f32,
    /// Active brushstroke sweep highlight duration in milliseconds.
    pub brush_sweep_ms: f32,
    /// Primary camera orbit settle duration in milliseconds.
    pub orbit_duration_ms: f32,
    /// Desired underdamped step-response overshoot ratio (`0.0` for critical damping).
    pub target_overshoot_ratio: f32,
    /// Number of rendered frames for confirm inversion flash (`0` disables flash).
    pub confirm_flash_frames: u8,
    /// Skew angle in degrees for tab pills (`StickerOrbit` uses `-15..-18 deg`).
    pub tab_skew_deg: f32,
    /// Theme color palette.
    pub palette: KineticPalette,
}

/// Validation errors returned when a custom preset violates numeric safety bounds.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum ThemeValidationError {
    /// A timing field was non-positive or non-finite.
    #[error("theme timing '{field}' must be finite and positive, got {value}")]
    InvalidTiming {
        /// Name of the invalid timing field.
        field: &'static str,
        /// Rejected value.
        value: f32,
    },
    /// Overshoot ratio fell outside `[0.0, 0.5]`.
    #[error("target_overshoot_ratio must be in [0.0, 0.5], got {0}")]
    InvalidOvershoot(f32),
    /// Skew angle exceeded safe shear limits `(-45.0, 45.0)`.
    #[error("skew angle '{field}' must be in (-45.0, 45.0) degrees, got {value}")]
    InvalidSkew {
        /// Name of the invalid skew field.
        field: &'static str,
        /// Rejected value.
        value: f32,
    },
}

impl KineticThemePreset {
    /// Sharp comic silhouette collage preset:
    /// - diagonal split `21.5 deg` (`18..=25`)
    /// - panel skew `-9.0 deg` (`-12..=-6`)
    /// - ransom-note title tilt `-11.0 deg` (`-14..=-8`)
    /// - 1-frame white/black confirm inversion flash
    /// - crisp `150 ms` exponential ease-out wipe (`120..=180`)
    #[must_use]
    pub const fn punk_cutout() -> Self {
        Self {
            style: KineticThemeStyle::PunkCutout,
            diagonal_split_deg: 21.5,
            panel_skew_deg: -9.0,
            title_tilt_deg: -11.0,
            root_camera_roll_deg: -4.0,
            skill_shot_roll_deg: 6.0,
            subject_screen_offset_x: 0.35,
            equipment_orbit_yaw_deg: 120.0,
            wipe_duration_ms: 150.0,
            brush_sweep_ms: 140.0,
            orbit_duration_ms: 170.0,
            target_overshoot_ratio: 0.0,
            confirm_flash_frames: 1,
            tab_skew_deg: -9.0,
            palette: KineticPalette {
                backdrop: [0.05, 0.05, 0.06, 1.0],
                panel_base: [0.07, 0.07, 0.09, 0.96],
                backing: [0.97, 0.96, 0.93, 1.0],
                accent: [0.89, 0.12, 0.14, 1.0],
                edge_highlight: [0.99, 0.98, 0.95, 1.0],
                ink: [0.98, 0.97, 0.95, 1.0],
                watermark: [0.96, 0.95, 0.92, 0.10],
            },
        }
    }

    /// Painterly brushstroke diorama preset:
    /// - root pause Dutch camera roll `30.0 deg` (`25..=35`), subject framed on right `55%`
    /// - diagonal slash `28.0 deg`
    /// - organic ragged brushstroke sweep highlight `210 ms` (`180..=240`)
    /// - bone-white serif foreground over deep burgundy/charcoal with chartreuse/crimson accent
    #[must_use]
    pub const fn painterly_serif() -> Self {
        Self {
            style: KineticThemeStyle::PainterlySerif,
            diagonal_split_deg: 28.0,
            panel_skew_deg: -7.5,
            title_tilt_deg: -3.5,
            root_camera_roll_deg: 30.0,
            skill_shot_roll_deg: 12.0,
            subject_screen_offset_x: 0.55,
            equipment_orbit_yaw_deg: 130.0,
            wipe_duration_ms: 210.0,
            brush_sweep_ms: 210.0,
            orbit_duration_ms: 240.0,
            target_overshoot_ratio: 0.015,
            confirm_flash_frames: 0,
            tab_skew_deg: -8.0,
            palette: KineticPalette {
                backdrop: [0.14, 0.05, 0.08, 1.0],
                panel_base: [0.11, 0.09, 0.11, 0.94],
                backing: [0.22, 0.04, 0.08, 0.95],
                accent: [0.76, 0.89, 0.14, 1.0],
                edge_highlight: [0.80, 0.14, 0.22, 1.0],
                ink: [0.95, 0.92, 0.84, 1.0],
                watermark: [0.94, 0.90, 0.82, 0.08],
            },
        }
    }

    /// State-driven 3D camera orbit & skewed sticker HUD preset:
    /// - skewed parallelogram tabs `-16.5 deg` (`-18..=-15`)
    /// - low-angle skill shot Dutch roll `7.5 deg` (`5..=10`)
    /// - `142.5 deg` spring-overshoot rear/side equipment orbit (`135..=150`)
    /// - `290 ms` orbit duration (`260..=320`) with `6.5%` overshoot (`5..=8%`)
    /// - matte obsidian cards with high-visibility acid-lime active pill
    #[must_use]
    pub const fn sticker_orbit() -> Self {
        Self {
            style: KineticThemeStyle::StickerOrbit,
            diagonal_split_deg: 18.0,
            panel_skew_deg: -16.5,
            title_tilt_deg: -6.0,
            root_camera_roll_deg: 0.0,
            skill_shot_roll_deg: 7.5,
            subject_screen_offset_x: 0.22,
            equipment_orbit_yaw_deg: 142.5,
            wipe_duration_ms: 175.0,
            brush_sweep_ms: 165.0,
            orbit_duration_ms: 290.0,
            target_overshoot_ratio: 0.065,
            confirm_flash_frames: 0,
            tab_skew_deg: -16.5,
            palette: KineticPalette {
                backdrop: [0.06, 0.06, 0.07, 1.0],
                panel_base: [0.10, 0.10, 0.12, 0.95],
                backing: [0.02, 0.02, 0.03, 0.92],
                accent: [0.74, 0.98, 0.18, 1.0],
                edge_highlight: [0.95, 0.96, 0.92, 1.0],
                ink: [0.96, 0.97, 0.95, 1.0],
                watermark: [0.74, 0.98, 0.18, 0.07],
            },
        }
    }

    /// Validate timing, overshoot, and skew angle bounds.
    pub fn validate(&self) -> Result<(), ThemeValidationError> {
        for (field, value) in [
            ("wipe_duration_ms", self.wipe_duration_ms),
            ("brush_sweep_ms", self.brush_sweep_ms),
            ("orbit_duration_ms", self.orbit_duration_ms),
        ] {
            if !value.is_finite() || value <= 0.0 {
                return Err(ThemeValidationError::InvalidTiming { field, value });
            }
        }
        if !self.target_overshoot_ratio.is_finite()
            || !(0.0..=0.5).contains(&self.target_overshoot_ratio)
        {
            return Err(ThemeValidationError::InvalidOvershoot(
                self.target_overshoot_ratio,
            ));
        }
        for (field, value) in [
            ("panel_skew_deg", self.panel_skew_deg),
            ("tab_skew_deg", self.tab_skew_deg),
            ("title_tilt_deg", self.title_tilt_deg),
        ] {
            if !value.is_finite() || value <= -45.0 || value >= 45.0 {
                return Err(ThemeValidationError::InvalidSkew { field, value });
            }
        }
        Ok(())
    }

    /// Convert `panel_skew_deg` to tangent shear factor `skew_x` for shader uniforms.
    #[must_use]
    pub fn panel_skew_factor(&self) -> f32 {
        self.panel_skew_deg.to_radians().tan()
    }

    /// Convert `tab_skew_deg` to tangent shear factor `skew_x` for shader uniforms.
    #[must_use]
    pub fn tab_skew_factor(&self) -> f32 {
        self.tab_skew_deg.to_radians().tan()
    }
}
