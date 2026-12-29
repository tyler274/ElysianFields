//! Packed 16-byte-aligned uniform blocks, Bevy `0.20.1` `UiMaterial` descriptors,
//! and CPU reference evaluators matching the three WESL kinetic menu shaders.

use bevy::asset::Asset;
use bevy::reflect::Reflect;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use bevy::ui_render::ui_material::UiMaterial;
use serde::{Deserialize, Serialize};

use crate::theme::{KineticThemePreset, MotionMode};

/// Logical shader asset path for `skewed_trapezoid_panel.wesl`.
pub const SKEWED_PANEL_SHADER_ASSET_PATH: &str = "shaders/skewed_trapezoid_panel.wgsl";

/// Logical shader asset path for `kinetic_wipe_transition.wesl`.
pub const WIPE_TRANSITION_SHADER_ASSET_PATH: &str = "shaders/kinetic_wipe_transition.wgsl";

/// Logical shader asset path for `halftone_ghost_backdrop.wesl`.
pub const HALFTONE_BACKDROP_SHADER_ASSET_PATH: &str = "shaders/halftone_ghost_backdrop.wgsl";

/// Exact ABI byte size of [`SkewedPanelUniforms`] (`7 * 16 = 112` bytes).
pub const SKEWED_PANEL_UNIFORM_BYTES: usize = 112;

/// Exact ABI byte size of [`KineticWipeUniforms`] (`4 * 16 = 64` bytes).
pub const WIPE_TRANSITION_UNIFORM_BYTES: usize = 64;

/// Exact ABI byte size of [`HalftoneBackdropUniforms`] (`5 * 16 = 80` bytes).
pub const HALFTONE_BACKDROP_UNIFORM_BYTES: usize = 80;

/// Speed scaling factor applied under `REDUCED_MOTION`, matching `constants::REDUCED_MOTION_SPEED_SCALE`.
pub const REDUCED_MOTION_SPEED_SCALE: f32 = 0.35;

/// Packed 112-byte uniform block for `skewed_trapezoid_panel.wesl`.
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct SkewedPanelUniforms {
    /// Base panel fill RGBA.
    pub base_color: [f32; 4],
    /// Active sweep/border accent RGBA.
    pub accent_color: [f32; 4],
    /// Offset drop-backing RGBA.
    pub backing_color: [f32; 4],
    /// `x = skew_x`, `y = taper_y`, `z = backing_offset_x`, `w = backing_offset_y`.
    pub geom_params: [f32; 4],
    /// `x = noise_freq`, `y = noise_amp`, `z = sweep_progress`, `w = edge_softness`.
    pub brush_params: [f32; 4],
    /// `x = invert_flash`, `y = border_width`, `z = padding_x`, `w = padding_y`.
    pub flash_params: [f32; 4],
    /// `x = width_px`, `y = height_px`, `z = time_s`, `w = reserved`.
    pub resolution_time: [f32; 4],
}

impl Default for SkewedPanelUniforms {
    fn default() -> Self {
        Self::from_preset(&KineticThemePreset::sticker_orbit())
    }
}

impl SkewedPanelUniforms {
    /// Build uniforms directly from a [`KineticThemePreset`].
    #[must_use]
    pub fn from_preset(preset: &KineticThemePreset) -> Self {
        Self {
            base_color: preset.palette.panel_base,
            accent_color: preset.palette.accent,
            backing_color: preset.palette.backing,
            geom_params: [preset.panel_skew_factor(), 0.04, 0.018, -0.024],
            brush_params: [6.0, 0.012, 0.0, 0.008],
            flash_params: [0.0, 0.014, 0.02, 0.02],
            resolution_time: [1280.0, 720.0, 0.0, 0.0],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `SkewedPanelUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`UiMaterial`] wrapping `skewed_trapezoid_panel.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SkewedTrapezoidPanelMaterial {
    /// Packed 112-byte uniform block bound at `@group(1) @binding(0)`.
    #[uniform(0)]
    pub uniforms: SkewedPanelUniforms,
}

impl UiMaterial for SkewedTrapezoidPanelMaterial {
    fn vertex_shader() -> ShaderRef {
        SKEWED_PANEL_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        SKEWED_PANEL_SHADER_ASSET_PATH.into()
    }
}

/// Packed 64-byte uniform block for `kinetic_wipe_transition.wesl`.
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct KineticWipeUniforms {
    /// Primary wipe body RGBA.
    pub primary_color: [f32; 4],
    /// Leading diagonal shard/slash highlight RGBA.
    pub edge_color: [f32; 4],
    /// `x = progress`, `y = angle_rad`, `z = edge_band`, `w = feather`.
    pub wipe_params: [f32; 4],
    /// `x = invert_flash`, `y = jag_freq`, `z = jag_amp`, `w = direction_sign`.
    pub flash_params: [f32; 4],
}

impl Default for KineticWipeUniforms {
    fn default() -> Self {
        Self::from_preset(&KineticThemePreset::punk_cutout())
    }
}

impl KineticWipeUniforms {
    /// Build wipe uniforms directly from a [`KineticThemePreset`].
    #[must_use]
    pub fn from_preset(preset: &KineticThemePreset) -> Self {
        Self {
            primary_color: preset.palette.backdrop,
            edge_color: preset.palette.accent,
            wipe_params: [0.0, preset.diagonal_split_deg.to_radians(), 0.08, 0.01],
            flash_params: [0.0, 5.0, 0.035, 1.0],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `KineticWipeUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`UiMaterial`] wrapping `kinetic_wipe_transition.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct KineticWipeTransitionMaterial {
    /// Packed 64-byte uniform block bound at `@group(1) @binding(0)`.
    #[uniform(0)]
    pub uniforms: KineticWipeUniforms,
}

impl UiMaterial for KineticWipeTransitionMaterial {
    fn vertex_shader() -> ShaderRef {
        WIPE_TRANSITION_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        WIPE_TRANSITION_SHADER_ASSET_PATH.into()
    }
}

/// Packed 80-byte uniform block for `halftone_ghost_backdrop.wesl`.
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct HalftoneBackdropUniforms {
    /// Backdrop base color RGBA.
    pub base_color: [f32; 4],
    /// Halftone dot and starburst pattern color RGBA.
    pub pattern_color: [f32; 4],
    /// Giant watermark band tint RGBA.
    pub watermark_color: [f32; 4],
    /// `x = dot_density`, `y = dot_angle_rad`, `z = dot_radius`, `w = split_angle_rad`.
    pub grid_params: [f32; 4],
    /// `x = opacity`, `y = scroll_speed`, `z = time_s`, `w = watermark_opacity`.
    pub motion_params: [f32; 4],
}

impl Default for HalftoneBackdropUniforms {
    fn default() -> Self {
        Self::from_preset(&KineticThemePreset::sticker_orbit())
    }
}

impl HalftoneBackdropUniforms {
    /// Build backdrop uniforms directly from a [`KineticThemePreset`].
    #[must_use]
    pub fn from_preset(preset: &KineticThemePreset) -> Self {
        Self {
            base_color: preset.palette.backdrop,
            pattern_color: [
                preset.palette.accent[0],
                preset.palette.accent[1],
                preset.palette.accent[2],
                0.22,
            ],
            watermark_color: preset.palette.watermark,
            grid_params: [
                26.0,
                preset.diagonal_split_deg.to_radians(),
                0.24,
                preset.diagonal_split_deg.to_radians(),
            ],
            motion_params: [0.95, 0.18, 0.0, 0.55],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `HalftoneBackdropUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`UiMaterial`] wrapping `halftone_ghost_backdrop.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct HalftoneGhostBackdropMaterial {
    /// Packed 80-byte uniform block bound at `@group(1) @binding(0)`.
    #[uniform(0)]
    pub uniforms: HalftoneBackdropUniforms,
}

impl UiMaterial for HalftoneGhostBackdropMaterial {
    fn vertex_shader() -> ShaderRef {
        HALFTONE_BACKDROP_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        HALFTONE_BACKDROP_SHADER_ASSET_PATH.into()
    }
}

/// CPU reference matching `skewed_local_uv` in `skewed_trapezoid_panel.wesl`.
#[must_use]
pub fn evaluate_skewed_uv(uv: [f32; 2], skew_x: f32, taper_y: f32) -> [f32; 2] {
    if !uv[0].is_finite() || !uv[1].is_finite() || !skew_x.is_finite() || !taper_y.is_finite() {
        return [0.5, 0.5];
    }
    let cx = uv[0] - 0.5;
    let cy = uv[1] - 0.5;
    let sheared_x = cx + cy * skew_x;
    let taper_scale = (1.0 - cy * taper_y).max(0.25);
    [sheared_x / taper_scale + 0.5, cy + 0.5]
}

/// CPU reference matching `effective_scroll_time` in `halftone_ghost_backdrop.wesl`.
#[must_use]
pub fn evaluate_halftone_drift(time_s: f32, scroll_speed: f32, motion_mode: MotionMode) -> f32 {
    if !time_s.is_finite() || !scroll_speed.is_finite() {
        return 0.0;
    }
    let scale = if motion_mode.is_reduced() {
        REDUCED_MOTION_SPEED_SCALE
    } else {
        1.0
    };
    let drift = time_s * scroll_speed * scale;
    if drift.is_finite() { drift } else { 0.0 }
}

/// CPU reference matching `effective_wipe_progress` in `kinetic_wipe_transition.wesl`.
#[must_use]
pub fn evaluate_wipe_progress(raw_progress: f32, motion_mode: MotionMode) -> f32 {
    if !raw_progress.is_finite() {
        return 0.0;
    }
    let p = raw_progress.clamp(0.0, 1.0);
    if motion_mode.is_reduced() {
        let t = ((p - 0.35) / (0.65 - 0.35)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    } else {
        p
    }
}
