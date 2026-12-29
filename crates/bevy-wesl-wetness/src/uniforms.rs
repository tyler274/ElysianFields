//! GPU uniform ABI, optical configurations, and Bevy `0.20.1` `MaterialExtension`
//! wrappers for `character_wetness_rivulets.wesl`, `wet_ground_puddles.wesl`,
//! and `rain_streaks_lightning.wesl`.

#[cfg(feature = "bevy-plugin")]
use bevy::asset::Asset;
#[cfg(feature = "bevy-plugin")]
use bevy::pbr::MaterialExtension;
#[cfg(feature = "bevy-plugin")]
use bevy::reflect::Reflect;
#[cfg(feature = "bevy-plugin")]
use bevy::render::render_resource::{AsBindGroup, ShaderType};
#[cfg(feature = "bevy-plugin")]
use bevy::shader::ShaderRef;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical asset URI for `character_wetness_rivulets.wesl`.
pub const WETNESS_SHADER_ASSET_PATH: &str =
    "embedded://bevy_wesl_wetness/character_wetness_rivulets.wesl";

/// Canonical asset URI for `wet_ground_puddles.wesl`.
pub const PUDDLE_SHADER_ASSET_PATH: &str = "embedded://bevy_wesl_wetness/wet_ground_puddles.wesl";

/// Canonical asset URI for `rain_streaks_lightning.wesl`.
pub const WEATHER_FX_SHADER_ASSET_PATH: &str =
    "embedded://bevy_wesl_wetness/rain_streaks_lightning.wesl";

/// Exact GPU uniform byte size matching `naga` reflection of `WetnessMaterialUniforms`.
///
/// Layout: `mat4x4<f32>` (64 B) + 12 `vec4<f32>` slots (192 B) = 256 bytes.
pub const WETNESS_UNIFORM_BYTES: usize = 256;

/// Exact GPU uniform byte size matching `naga` reflection of `PuddleUniforms`.
///
/// Layout: `mat4x4<f32>` (64 B) + 6 `vec4<f32>` slots (96 B) = 160 bytes.
pub const PUDDLE_UNIFORM_BYTES: usize = 160;

/// Exact GPU uniform byte size matching `naga` reflection of `WeatherFxUniforms`.
///
/// Layout: `mat4x4<f32>` (64 B) + 4 `vec4<f32>` slots (64 B) = 128 bytes.
pub const WEATHER_FX_UNIFORM_BYTES: usize = 128;

/// Standard identity matrix in column-major order.
pub const IDENTITY_MAT4: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// Validation error returned when wetness or weather parameters violate safe bounds.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum WetnessParamError {
    /// Numeric parameter fell outside its inclusive valid domain.
    #[error("parameter '{field}' value {value} is outside valid range [{min}, {max}]")]
    OutOfRange {
        /// Field name.
        field: &'static str,
        /// Rejected value.
        value: f32,
        /// Inclusive lower bound.
        min: f32,
        /// Inclusive upper bound.
        max: f32,
    },
    /// Non-finite floating-point value (`NaN` or infinity) was provided.
    #[error("parameter '{field}' must be finite")]
    NonFinite {
        /// Field name.
        field: &'static str,
    },
}

fn check_range(
    field: &'static str,
    value: f32,
    min: f32,
    max: f32,
) -> Result<(), WetnessParamError> {
    if !value.is_finite() {
        return Err(WetnessParamError::NonFinite { field });
    }
    if value < min || value > max {
        return Err(WetnessParamError::OutOfRange {
            field,
            value,
            min,
            max,
        });
    }
    Ok(())
}

fn check_rgb(field: &'static str, rgb: [f32; 3], max: f32) -> Result<(), WetnessParamError> {
    for c in rgb {
        check_range(field, c, 0.0, max)?;
    }
    Ok(())
}

/// Physical and stylized optical parameters governing character wetness,
/// anime-face-preserving clearcoat, gravity rivulets, Lagarde porous cloth,
/// and vertical satin boning ribs.
#[cfg_attr(feature = "bevy-plugin", derive(Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WetnessOpticalConfig {
    /// Linear RGB base albedo.
    pub base_albedo: [f32; 3],
    /// Global surface wetness (`[0.0, 1.0]`).
    pub global_wetness: f32,
    /// Clearcoat water film index of refraction (`[1.0, 2.5]`, default `1.333`).
    pub clearcoat_ior: f32,
    /// Base water film GGX roughness (`[0.025, 0.9]`).
    pub film_roughness: f32,
    /// Effective clearcoat film thickness factor (`[0.0, 2.0]`).
    pub film_thickness: f32,
    /// Anime-face wetness suppression factor (`[0.0, 1.0]`).
    pub face_suppression: f32,
    /// Rivulet downward scroll speed (`[0.0, 8.0]`).
    pub rivulet_speed: f32,
    /// Rivulet horizontal lane density (`[1.0, 64.0]`).
    pub rivulet_density: f32,
    /// Droplet bead radius inside a lane (`[0.05, 0.48]`).
    pub droplet_size: f32,
    /// Trailing wake clearcoat roughness (`[0.02, 0.5]`).
    pub wake_roughness: f32,
    /// Clavicle concavity pooling strength (`[0.0, 2.0]`).
    pub clavicle_pool_strength: f32,
    /// Cleavage channel pooling strength (`[0.0, 2.0]`).
    pub cleavage_channel_strength: f32,
    /// Neckline drip handoff transfer gain into garment below (`[0.0, 2.0]`).
    pub neckline_drip_handoff: f32,
    /// Micro-normal breakup strength on wet curved skin (`[0.0, 0.35]`).
    pub micro_normal_strength: f32,
    /// Lagarde cloth porosity (`[0.0, 1.0]`).
    pub porosity: f32,
    /// Minimum diffuse albedo multiplier when fully soaked (`[0.12, 1.0]`).
    pub darkening_floor: f32,
    /// Chromatic saturation boost factor on wet porous fabric (`[0.0, 1.5]`).
    pub saturation_boost: f32,
    /// Soft damp grazing sheen strength on wet cloth (`[0.0, 2.0]`).
    pub damp_sheen_strength: f32,
    /// Vertical boning rib frequency across satin corset UV (`[1.0, 48.0]`).
    pub boning_rib_freq: f32,
    /// Specular clearcoat intensity on wet satin/leather boning (`[0.0, 4.0]`).
    pub boning_spec_intensity: f32,
    /// Satin boning roughness (`[0.03, 0.5]`).
    pub boning_roughness: f32,
    /// Exponent sharpening vertical seam/boning ribs (`[1.0, 24.0]`).
    pub seam_sharpness: f32,
    /// Optional sheer transmission boost hook compatible with hosiery optics (`[0.0, 1.0]`).
    pub sheer_transmission_boost: f32,
    /// WebGL2 LDR hue-preserving shoulder limit (`[0.1, 1.0]`).
    pub ldr_shoulder: f32,
    /// Scene exposure multiplier (`[0.05, 8.0]`).
    pub hdr_exposure: f32,
    /// Ambient diffuse fill term (`[0.0, 2.0]`).
    pub ambient_fill: f32,
    /// World gravity direction vector (normalized on shader/CPU).
    pub gravity_dir: [f32; 3],
    /// Gravity projection intensity (`[0.0, 2.0]`).
    pub gravity_strength: f32,
    /// Wet highlight / overcast reflection tint.
    pub env_tint: [f32; 3],
    /// Grazing Fresnel rim boost (`[0.0, 4.0]`).
    pub grazing_rim_boost: f32,
    /// Center V coordinate of the face region mask (`[0.0, 1.0]`).
    pub face_mask_center_v: f32,
    /// Half-span V of the face region mask (`[0.02, 0.5]`).
    pub face_mask_half_span: f32,
    /// V coordinate of the neckline drip handoff seam (`[0.0, 1.0]`).
    pub neckline_v: f32,
    /// Softness band width across the neckline handoff seam (`[0.02, 0.35]`).
    pub handoff_band: f32,
}

impl Default for WetnessOpticalConfig {
    fn default() -> Self {
        Self {
            base_albedo: [0.84, 0.68, 0.60],
            global_wetness: 0.78,
            clearcoat_ior: 1.333,
            film_roughness: 0.085,
            film_thickness: 1.0,
            face_suppression: 0.85,
            rivulet_speed: 0.65,
            rivulet_density: 12.0,
            droplet_size: 0.24,
            wake_roughness: 0.045,
            clavicle_pool_strength: 0.90,
            cleavage_channel_strength: 0.85,
            neckline_drip_handoff: 0.95,
            micro_normal_strength: 0.14,
            porosity: 0.68,
            darkening_floor: 0.38,
            saturation_boost: 0.42,
            damp_sheen_strength: 0.52,
            boning_rib_freq: 10.0,
            boning_spec_intensity: 1.35,
            boning_roughness: 0.09,
            seam_sharpness: 6.0,
            sheer_transmission_boost: 0.25,
            ldr_shoulder: 0.98,
            hdr_exposure: 1.0,
            ambient_fill: 0.18,
            gravity_dir: [0.0, -1.0, 0.0],
            gravity_strength: 1.0,
            env_tint: [0.76, 0.84, 0.96],
            grazing_rim_boost: 0.32,
            face_mask_center_v: 0.14,
            face_mask_half_span: 0.12,
            neckline_v: 0.42,
            handoff_band: 0.08,
        }
    }
}

impl WetnessOpticalConfig {
    /// Validate all parameters against physical and shader bounds.
    pub fn validate(&self) -> Result<(), WetnessParamError> {
        check_rgb("base_albedo", self.base_albedo, 4.0)?;
        check_range("global_wetness", self.global_wetness, 0.0, 1.0)?;
        check_range("clearcoat_ior", self.clearcoat_ior, 1.0, 2.5)?;
        check_range("film_roughness", self.film_roughness, 0.025, 0.9)?;
        check_range("film_thickness", self.film_thickness, 0.0, 2.0)?;
        check_range("face_suppression", self.face_suppression, 0.0, 1.0)?;
        check_range("rivulet_speed", self.rivulet_speed, 0.0, 8.0)?;
        check_range("rivulet_density", self.rivulet_density, 1.0, 64.0)?;
        check_range("droplet_size", self.droplet_size, 0.05, 0.48)?;
        check_range("wake_roughness", self.wake_roughness, 0.02, 0.5)?;
        check_range(
            "clavicle_pool_strength",
            self.clavicle_pool_strength,
            0.0,
            2.0,
        )?;
        check_range(
            "cleavage_channel_strength",
            self.cleavage_channel_strength,
            0.0,
            2.0,
        )?;
        check_range(
            "neckline_drip_handoff",
            self.neckline_drip_handoff,
            0.0,
            2.0,
        )?;
        check_range(
            "micro_normal_strength",
            self.micro_normal_strength,
            0.0,
            0.35,
        )?;
        check_range("porosity", self.porosity, 0.0, 1.0)?;
        check_range("darkening_floor", self.darkening_floor, 0.12, 1.0)?;
        check_range("saturation_boost", self.saturation_boost, 0.0, 1.5)?;
        check_range("damp_sheen_strength", self.damp_sheen_strength, 0.0, 2.0)?;
        check_range("boning_rib_freq", self.boning_rib_freq, 1.0, 48.0)?;
        check_range(
            "boning_spec_intensity",
            self.boning_spec_intensity,
            0.0,
            4.0,
        )?;
        check_range("boning_roughness", self.boning_roughness, 0.03, 0.5)?;
        check_range("seam_sharpness", self.seam_sharpness, 1.0, 24.0)?;
        check_range(
            "sheer_transmission_boost",
            self.sheer_transmission_boost,
            0.0,
            1.0,
        )?;
        check_range("ldr_shoulder", self.ldr_shoulder, 0.1, 1.0)?;
        check_range("hdr_exposure", self.hdr_exposure, 0.05, 8.0)?;
        check_range("ambient_fill", self.ambient_fill, 0.0, 2.0)?;
        for c in self.gravity_dir {
            check_range("gravity_dir", c, -2.0, 2.0)?;
        }
        check_range("gravity_strength", self.gravity_strength, 0.0, 2.0)?;
        check_rgb("env_tint", self.env_tint, 4.0)?;
        check_range("grazing_rim_boost", self.grazing_rim_boost, 0.0, 4.0)?;
        check_range("face_mask_center_v", self.face_mask_center_v, 0.0, 1.0)?;
        check_range("face_mask_half_span", self.face_mask_half_span, 0.02, 0.5)?;
        check_range("neckline_v", self.neckline_v, 0.0, 1.0)?;
        check_range("handoff_band", self.handoff_band, 0.02, 0.35)?;
        Ok(())
    }
}

/// Packed 256-byte GPU uniform block matching `WetnessMaterialUniforms` in WGSL.
#[cfg_attr(feature = "bevy-plugin", derive(ShaderType, Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct WetnessMaterialUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = elapsed time in seconds.
    pub camera_pos_time: [f32; 4],
    /// `xyz` = key light direction, `w` = key light intensity.
    pub light_dir_intensity: [f32; 4],
    /// `rgb` = linear base albedo, `w` = global wetness.
    pub base_albedo_wetness: [f32; 4],
    /// `[clearcoat_ior, film_roughness, film_thickness, face_suppression]`.
    pub coat_params: [f32; 4],
    /// `[rivulet_speed, rivulet_density, droplet_size, wake_roughness]`.
    pub rivulet_params: [f32; 4],
    /// `[clavicle_pool, cleavage_channel, neckline_handoff, micro_normal_strength]`.
    pub anatomy_params: [f32; 4],
    /// `[porosity, darkening_floor, saturation_boost, damp_sheen_strength]`.
    pub cloth_params: [f32; 4],
    /// `[boning_rib_freq, boning_spec_intensity, boning_roughness, seam_sharpness]`.
    pub satin_params: [f32; 4],
    /// `[sheer_transmission_boost, ldr_shoulder, hdr_exposure, ambient_fill]`.
    pub sheer_and_tone: [f32; 4],
    /// `xyz` = gravity direction, `w` = gravity strength.
    pub gravity_dir_strength: [f32; 4],
    /// `rgb` = wet env/scatter tint, `w` = grazing rim boost.
    pub tint_and_rim: [f32; 4],
    /// `[face_mask_center_v, face_mask_half_span, neckline_v, handoff_band]`.
    pub face_bounds_and_neckline: [f32; 4],
}

impl Default for WetnessMaterialUniforms {
    fn default() -> Self {
        Self::from_config(
            &WetnessOpticalConfig::default(),
            IDENTITY_MAT4,
            [0.0, 1.4, 2.2],
            0.0,
            [0.35, 0.78, 0.52],
            1.4,
        )
    }
}

impl WetnessMaterialUniforms {
    /// Pack a [`WetnessOpticalConfig`] into the exact 256-byte WGSL uniform ABI.
    #[must_use]
    pub const fn from_config(
        cfg: &WetnessOpticalConfig,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        time_secs: f32,
        light_dir: [f32; 3],
        light_intensity: f32,
    ) -> Self {
        Self {
            view_proj,
            camera_pos_time: [camera_pos[0], camera_pos[1], camera_pos[2], time_secs],
            light_dir_intensity: [light_dir[0], light_dir[1], light_dir[2], light_intensity],
            base_albedo_wetness: [
                cfg.base_albedo[0],
                cfg.base_albedo[1],
                cfg.base_albedo[2],
                cfg.global_wetness,
            ],
            coat_params: [
                cfg.clearcoat_ior,
                cfg.film_roughness,
                cfg.film_thickness,
                cfg.face_suppression,
            ],
            rivulet_params: [
                cfg.rivulet_speed,
                cfg.rivulet_density,
                cfg.droplet_size,
                cfg.wake_roughness,
            ],
            anatomy_params: [
                cfg.clavicle_pool_strength,
                cfg.cleavage_channel_strength,
                cfg.neckline_drip_handoff,
                cfg.micro_normal_strength,
            ],
            cloth_params: [
                cfg.porosity,
                cfg.darkening_floor,
                cfg.saturation_boost,
                cfg.damp_sheen_strength,
            ],
            satin_params: [
                cfg.boning_rib_freq,
                cfg.boning_spec_intensity,
                cfg.boning_roughness,
                cfg.seam_sharpness,
            ],
            sheer_and_tone: [
                cfg.sheer_transmission_boost,
                cfg.ldr_shoulder,
                cfg.hdr_exposure,
                cfg.ambient_fill,
            ],
            gravity_dir_strength: [
                cfg.gravity_dir[0],
                cfg.gravity_dir[1],
                cfg.gravity_dir[2],
                cfg.gravity_strength,
            ],
            tint_and_rim: [
                cfg.env_tint[0],
                cfg.env_tint[1],
                cfg.env_tint[2],
                cfg.grazing_rim_boost,
            ],
            face_bounds_and_neckline: [
                cfg.face_mask_center_v,
                cfg.face_mask_half_span,
                cfg.neckline_v,
                cfg.handoff_band,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `WetnessMaterialUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `character_wetness_rivulets.wesl`.
#[cfg(feature = "bevy-plugin")]
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct WetnessMaterialExtension {
    /// Packed 256-byte shader uniform block bound at slot `100`.
    #[uniform(100)]
    pub uniforms: WetnessMaterialUniforms,
}

#[cfg(feature = "bevy-plugin")]
impl WetnessMaterialExtension {
    /// Build a validated material extension from a [`WetnessOpticalConfig`].
    pub fn try_new(config: &WetnessOpticalConfig) -> Result<Self, WetnessParamError> {
        config.validate()?;
        Ok(Self {
            uniforms: WetnessMaterialUniforms::from_config(
                config,
                IDENTITY_MAT4,
                [0.0, 1.4, 2.2],
                0.0,
                [0.35, 0.78, 0.52],
                1.4,
            ),
        })
    }
}

#[cfg(feature = "bevy-plugin")]
impl MaterialExtension for WetnessMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        WETNESS_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        WETNESS_SHADER_ASSET_PATH.into()
    }
}

/// Optical configuration for wet cobblestone streets and Voronoi raindrop puddles.
#[cfg_attr(feature = "bevy-plugin", derive(Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PuddleOpticalConfig {
    /// Dry linear cobblestone albedo.
    pub cobble_albedo: [f32; 3],
    /// Ground wetness (`[0.0, 1.0]`).
    pub wetness: f32,
    /// Overcast sky / street lamp reflection tint.
    pub sky_lamp_tint: [f32; 3],
    /// Exponential distance fog density (`[0.0, 0.5]`).
    pub fog_density: f32,
    /// Height threshold below which puddles pool (`[0.0, 1.0]`).
    pub puddle_height_threshold: f32,
    /// Smooth transition width around puddle shoreline (`[0.01, 0.5]`).
    pub puddle_edge_softness: f32,
    /// Water puddle IOR (`[1.0, 2.5]`, default `1.333`).
    pub puddle_ior: f32,
    /// Cobblestone porosity for Lagarde darkening (`[0.0, 1.0]`).
    pub cobble_porosity: f32,
    /// Voronoi raindrop impact cell frequency (`[1.0, 32.0]`).
    pub ripple_freq: f32,
    /// Voronoi ripple expansion speed (`[0.0, 6.0]`).
    pub ripple_speed: f32,
    /// Ripple normal perturbation amplitude (`[0.0, 1.0]`).
    pub ripple_amp: f32,
    /// WebGL2 LDR hue-preserving shoulder limit (`[0.1, 1.0]`).
    pub ldr_shoulder: f32,
}

impl Default for PuddleOpticalConfig {
    fn default() -> Self {
        Self {
            cobble_albedo: [0.22, 0.23, 0.26],
            wetness: 0.88,
            sky_lamp_tint: [0.68, 0.74, 0.86],
            fog_density: 0.045,
            puddle_height_threshold: 0.42,
            puddle_edge_softness: 0.09,
            puddle_ior: 1.333,
            cobble_porosity: 0.76,
            ripple_freq: 6.5,
            ripple_speed: 1.35,
            ripple_amp: 0.52,
            ldr_shoulder: 0.98,
        }
    }
}

impl PuddleOpticalConfig {
    /// Validate all puddle parameters against physical and shader bounds.
    pub fn validate(&self) -> Result<(), WetnessParamError> {
        check_rgb("cobble_albedo", self.cobble_albedo, 4.0)?;
        check_range("wetness", self.wetness, 0.0, 1.0)?;
        check_rgb("sky_lamp_tint", self.sky_lamp_tint, 4.0)?;
        check_range("fog_density", self.fog_density, 0.0, 0.5)?;
        check_range(
            "puddle_height_threshold",
            self.puddle_height_threshold,
            0.0,
            1.0,
        )?;
        check_range("puddle_edge_softness", self.puddle_edge_softness, 0.01, 0.5)?;
        check_range("puddle_ior", self.puddle_ior, 1.0, 2.5)?;
        check_range("cobble_porosity", self.cobble_porosity, 0.0, 1.0)?;
        check_range("ripple_freq", self.ripple_freq, 1.0, 32.0)?;
        check_range("ripple_speed", self.ripple_speed, 0.0, 6.0)?;
        check_range("ripple_amp", self.ripple_amp, 0.0, 1.0)?;
        check_range("ldr_shoulder", self.ldr_shoulder, 0.1, 1.0)?;
        Ok(())
    }
}

/// Packed 160-byte GPU uniform block matching `PuddleUniforms` in WGSL.
#[cfg_attr(feature = "bevy-plugin", derive(ShaderType, Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct PuddleUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = elapsed time in seconds.
    pub camera_pos_time: [f32; 4],
    /// `xyz` = key light direction, `w` = key light intensity.
    pub light_dir_intensity: [f32; 4],
    /// `rgb` = dry cobblestone albedo, `w` = wetness.
    pub cobble_albedo_wetness: [f32; 4],
    /// `rgb` = overcast sky/lamp tint, `w` = fog density.
    pub sky_lamp_tint_fog: [f32; 4],
    /// `[puddle_height_threshold, puddle_edge_softness, puddle_ior, cobble_porosity]`.
    pub puddle_params: [f32; 4],
    /// `[ripple_freq, ripple_speed, ripple_amp, ldr_shoulder]`.
    pub ripple_and_tone: [f32; 4],
}

impl Default for PuddleUniforms {
    fn default() -> Self {
        Self::from_config(
            &PuddleOpticalConfig::default(),
            IDENTITY_MAT4,
            [0.0, 1.7, 3.8],
            0.0,
            [0.25, 0.85, 0.45],
            1.2,
        )
    }
}

impl PuddleUniforms {
    /// Pack a [`PuddleOpticalConfig`] into the exact 160-byte WGSL ABI.
    #[must_use]
    pub const fn from_config(
        cfg: &PuddleOpticalConfig,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        time_secs: f32,
        light_dir: [f32; 3],
        light_intensity: f32,
    ) -> Self {
        Self {
            view_proj,
            camera_pos_time: [camera_pos[0], camera_pos[1], camera_pos[2], time_secs],
            light_dir_intensity: [light_dir[0], light_dir[1], light_dir[2], light_intensity],
            cobble_albedo_wetness: [
                cfg.cobble_albedo[0],
                cfg.cobble_albedo[1],
                cfg.cobble_albedo[2],
                cfg.wetness,
            ],
            sky_lamp_tint_fog: [
                cfg.sky_lamp_tint[0],
                cfg.sky_lamp_tint[1],
                cfg.sky_lamp_tint[2],
                cfg.fog_density,
            ],
            puddle_params: [
                cfg.puddle_height_threshold,
                cfg.puddle_edge_softness,
                cfg.puddle_ior,
                cfg.cobble_porosity,
            ],
            ripple_and_tone: [
                cfg.ripple_freq,
                cfg.ripple_speed,
                cfg.ripple_amp,
                cfg.ldr_shoulder,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `PuddleUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `wet_ground_puddles.wesl`.
#[cfg(feature = "bevy-plugin")]
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct PuddleMaterialExtension {
    /// Packed 160-byte shader uniform block bound at slot `100`.
    #[uniform(100)]
    pub uniforms: PuddleUniforms,
}

#[cfg(feature = "bevy-plugin")]
impl PuddleMaterialExtension {
    /// Build a validated material extension from a [`PuddleOpticalConfig`].
    pub fn try_new(config: &PuddleOpticalConfig) -> Result<Self, WetnessParamError> {
        config.validate()?;
        Ok(Self {
            uniforms: PuddleUniforms::from_config(
                config,
                IDENTITY_MAT4,
                [0.0, 1.7, 3.8],
                0.0,
                [0.25, 0.85, 0.45],
                1.2,
            ),
        })
    }
}

#[cfg(feature = "bevy-plugin")]
impl MaterialExtension for PuddleMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        PUDDLE_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        PUDDLE_SHADER_ASSET_PATH.into()
    }
}

/// Optical configuration for slanted rain streaks and HDR branching lightning bolts.
#[cfg_attr(feature = "bevy-plugin", derive(Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WeatherFxOpticalConfig {
    /// Wind slant direction vector.
    pub wind_dir: [f32; 3],
    /// Rain streak opacity/density (`[0.0, 2.0]`).
    pub rain_density: f32,
    /// Linear RGB tint for rain streaks or lightning corona.
    pub tint: [f32; 3],
    /// Emissive intensity multiplier (`[0.0, 24.0]`).
    pub emissive_intensity: f32,
    /// Motion-blurred streak length (`[0.05, 4.0]`).
    pub streak_length: f32,
    /// Cross-section softness for rain or lightning core/corona (`[0.02, 1.0]`).
    pub streak_softness: f32,
    /// Lightning flash envelope phase (`[0.0, 1.0]`).
    pub bolt_flash_phase: f32,
    /// WebGL2 LDR hue-preserving shoulder limit (`[0.1, 1.0]`).
    pub ldr_shoulder: f32,
}

impl Default for WeatherFxOpticalConfig {
    fn default() -> Self {
        Self {
            wind_dir: [0.22, -0.96, 0.08],
            rain_density: 0.72,
            tint: [0.76, 0.84, 0.96],
            emissive_intensity: 1.15,
            streak_length: 0.85,
            streak_softness: 0.34,
            bolt_flash_phase: 0.0,
            ldr_shoulder: 0.98,
        }
    }
}

impl WeatherFxOpticalConfig {
    /// Validate all weather FX parameters against safe shader bounds.
    pub fn validate(&self) -> Result<(), WetnessParamError> {
        for c in self.wind_dir {
            check_range("wind_dir", c, -4.0, 4.0)?;
        }
        check_range("rain_density", self.rain_density, 0.0, 2.0)?;
        check_rgb("tint", self.tint, 4.0)?;
        check_range("emissive_intensity", self.emissive_intensity, 0.0, 24.0)?;
        check_range("streak_length", self.streak_length, 0.05, 4.0)?;
        check_range("streak_softness", self.streak_softness, 0.02, 1.0)?;
        check_range("bolt_flash_phase", self.bolt_flash_phase, 0.0, 1.0)?;
        check_range("ldr_shoulder", self.ldr_shoulder, 0.1, 1.0)?;
        Ok(())
    }
}

/// Packed 128-byte GPU uniform block matching `WeatherFxUniforms` in WGSL.
#[cfg_attr(feature = "bevy-plugin", derive(ShaderType, Reflect))]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct WeatherFxUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = elapsed time in seconds.
    pub camera_pos_time: [f32; 4],
    /// `xyz` = wind slant vector, `w` = rain density.
    pub wind_dir_rain_density: [f32; 4],
    /// `rgb` = linear tint, `w` = emissive intensity.
    pub tint_and_intensity: [f32; 4],
    /// `[streak_length, streak_softness, bolt_flash_phase, ldr_shoulder]`.
    pub fx_params: [f32; 4],
}

impl Default for WeatherFxUniforms {
    fn default() -> Self {
        Self::from_config(
            &WeatherFxOpticalConfig::default(),
            IDENTITY_MAT4,
            [0.0, 1.6, 3.0],
            0.0,
        )
    }
}

impl WeatherFxUniforms {
    /// Pack a [`WeatherFxOpticalConfig`] into the exact 128-byte WGSL ABI.
    #[must_use]
    pub const fn from_config(
        cfg: &WeatherFxOpticalConfig,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        time_secs: f32,
    ) -> Self {
        Self {
            view_proj,
            camera_pos_time: [camera_pos[0], camera_pos[1], camera_pos[2], time_secs],
            wind_dir_rain_density: [
                cfg.wind_dir[0],
                cfg.wind_dir[1],
                cfg.wind_dir[2],
                cfg.rain_density,
            ],
            tint_and_intensity: [
                cfg.tint[0],
                cfg.tint[1],
                cfg.tint[2],
                cfg.emissive_intensity,
            ],
            fx_params: [
                cfg.streak_length,
                cfg.streak_softness,
                cfg.bolt_flash_phase,
                cfg.ldr_shoulder,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `WeatherFxUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `rain_streaks_lightning.wesl`.
#[cfg(feature = "bevy-plugin")]
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct WeatherFxMaterialExtension {
    /// Packed 128-byte shader uniform block bound at slot `100`.
    #[uniform(100)]
    pub uniforms: WeatherFxUniforms,
}

#[cfg(feature = "bevy-plugin")]
impl WeatherFxMaterialExtension {
    /// Build a validated material extension from a [`WeatherFxOpticalConfig`].
    pub fn try_new(config: &WeatherFxOpticalConfig) -> Result<Self, WetnessParamError> {
        config.validate()?;
        Ok(Self {
            uniforms: WeatherFxUniforms::from_config(config, IDENTITY_MAT4, [0.0, 1.6, 3.0], 0.0),
        })
    }
}

#[cfg(feature = "bevy-plugin")]
impl MaterialExtension for WeatherFxMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        WEATHER_FX_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        WEATHER_FX_SHADER_ASSET_PATH.into()
    }
}
