//! GPU uniform ABI, optical configuration, and Bevy `0.20.1` `MaterialExtension`
//! wrapper for `hair_marschner_cards.wesl`.

use bevy::asset::Asset;
use bevy::pbr::MaterialExtension;
use bevy::reflect::Reflect;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical asset URI for `hair_marschner_cards.wesl`.
pub const HAIR_SHADER_ASSET_PATH: &str = "embedded://bevy_wesl_hair/hair_marschner_cards.wesl";

/// Exact GPU uniform byte size matching `naga` reflection of `HairMaterialUniforms`.
///
/// Layout: `mat4x4<f32>` (64 B) + 10 `vec4<f32>` slots (160 B) = 224 bytes.
pub const HAIR_UNIFORM_BYTES: usize = 224;

/// Validation error returned when hair shading parameters violate physical or shader bounds.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum HairParamError {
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

fn check_range(field: &'static str, value: f32, min: f32, max: f32) -> Result<(), HairParamError> {
    if !value.is_finite() {
        return Err(HairParamError::NonFinite { field });
    }
    if value < min || value > max {
        return Err(HairParamError::OutOfRange {
            field,
            value,
            min,
            max,
        });
    }
    Ok(())
}

fn check_rgb(field: &'static str, rgb: [f32; 3], max: f32) -> Result<(), HairParamError> {
    for c in rgb {
        check_range(field, c, 0.0, max)?;
    }
    Ok(())
}

/// Physical and stylized optical parameters governing the dual-lobe Marschner /
/// Kajiya-Kay hair shader and anime angel-ring band.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
pub struct HairOpticalConfig {
    /// Linear RGB albedo at hair roots.
    pub root_color: [f32; 3],
    /// Linear RGB albedo at hair tips.
    pub tip_color: [f32; 3],
    /// Linear RGB dye / secondary-bounce (`TRT` & `TT`) tint.
    pub tint_color: [f32; 3],
    /// Eumelanin concentration (`[0.0, 1.0]`).
    pub melanin: f32,
    /// Pheomelanin warmth (`[0.0, 1.0]`).
    pub pheomelanin: f32,
    /// Multiple-scattering ambient lift weight (`[0.0, 1.0]`).
    pub scatter_weight: f32,
    /// Cuticle scale tilt in radians (`[-0.35, 0.35]`).
    pub cuticle_tilt_rad: f32,
    /// Primary cuticle reflection lobe (`R`) scale.
    pub r_scale: f32,
    /// Primary cuticle reflection lobe (`R`) sharpness exponent.
    pub r_exponent: f32,
    /// Primary cuticle reflection tangent shift.
    pub r_shift: f32,
    /// Secondary internal-bounce lobe (`TRT`) scale.
    pub trt_scale: f32,
    /// Secondary internal-bounce lobe (`TRT`) sharpness exponent.
    pub trt_exponent: f32,
    /// Secondary internal-bounce tangent shift.
    pub trt_shift: f32,
    /// Transmitted forward-scatter lobe (`TT`) scale.
    pub tt_scale: f32,
    /// Transmitted forward-scatter lobe (`TT`) sharpness exponent.
    pub tt_exponent: f32,
    /// Anime angel-ring highlight band intensity.
    pub angel_ring_intensity: f32,
    /// Anime angel-ring highlight tangent shift.
    pub angel_ring_shift: f32,
    /// Anime angel-ring highlight longitudinal exponent.
    pub angel_ring_exponent: f32,
    /// Anime angel-ring view-angle wrap softness (`[0.05, 1.0]`).
    pub angel_ring_wrap: f32,
    /// Flow-map tangent blend weight for card mode (`[0.0, 1.5]`).
    pub flow_strength: f32,
    /// Ribbon half-width expansion base width in meters for volumetric strands.
    pub strand_width_m: f32,
    /// Root-to-tip depth ambient occlusion strength (`[0.0, 1.0]`).
    pub strand_depth_ao: f32,
    /// Card alpha cutout threshold (`[0.0, 1.0]`).
    pub alpha_cutoff: f32,
    /// WebGL2 LDR hue-preserving shoulder limit (`[0.1, 1.0]`).
    pub ldr_shoulder: f32,
    /// Scene exposure multiplier (`[0.05, 8.0]`).
    pub hdr_exposure: f32,
    /// Grazing Fresnel rim boost weight (`[0.0, 4.0]`).
    pub grazing_rim_boost: f32,
    /// Ambient diffuse fill term (`[0.0, 2.0]`).
    pub ambient_fill: f32,
}

impl Default for HairOpticalConfig {
    fn default() -> Self {
        Self {
            root_color: [0.06, 0.035, 0.025],
            tip_color: [0.16, 0.095, 0.06],
            tint_color: [0.42, 0.24, 0.14],
            melanin: 0.72,
            pheomelanin: 0.28,
            scatter_weight: 0.45,
            cuticle_tilt_rad: 0.065,
            r_scale: 0.55,
            r_exponent: 48.0,
            r_shift: -0.06,
            trt_scale: 0.65,
            trt_exponent: 24.0,
            trt_shift: 0.10,
            tt_scale: 0.42,
            tt_exponent: 18.0,
            angel_ring_intensity: 0.52,
            angel_ring_shift: 0.08,
            angel_ring_exponent: 32.0,
            angel_ring_wrap: 0.65,
            flow_strength: 0.85,
            strand_width_m: 0.004,
            strand_depth_ao: 0.62,
            alpha_cutoff: 0.18,
            ldr_shoulder: 0.98,
            hdr_exposure: 1.0,
            grazing_rim_boost: 0.28,
            ambient_fill: 0.18,
        }
    }
}

impl HairOpticalConfig {
    /// Validate all optical parameters against safe physical and shader bounds.
    pub fn validate(&self) -> Result<(), HairParamError> {
        check_rgb("root_color", self.root_color, 4.0)?;
        check_rgb("tip_color", self.tip_color, 4.0)?;
        check_rgb("tint_color", self.tint_color, 4.0)?;
        check_range("melanin", self.melanin, 0.0, 1.0)?;
        check_range("pheomelanin", self.pheomelanin, 0.0, 1.0)?;
        check_range("scatter_weight", self.scatter_weight, 0.0, 1.0)?;
        check_range("cuticle_tilt_rad", self.cuticle_tilt_rad, -0.35, 0.35)?;
        check_range("r_scale", self.r_scale, 0.0, 4.0)?;
        check_range("r_exponent", self.r_exponent, 1.0, 512.0)?;
        check_range("r_shift", self.r_shift, -0.8, 0.8)?;
        check_range("trt_scale", self.trt_scale, 0.0, 4.0)?;
        check_range("trt_exponent", self.trt_exponent, 1.0, 512.0)?;
        check_range("trt_shift", self.trt_shift, -0.8, 0.8)?;
        check_range("tt_scale", self.tt_scale, 0.0, 4.0)?;
        check_range("tt_exponent", self.tt_exponent, 1.0, 512.0)?;
        check_range("angel_ring_intensity", self.angel_ring_intensity, 0.0, 4.0)?;
        check_range("angel_ring_shift", self.angel_ring_shift, -0.8, 0.8)?;
        check_range("angel_ring_exponent", self.angel_ring_exponent, 1.0, 512.0)?;
        check_range("angel_ring_wrap", self.angel_ring_wrap, 0.05, 1.0)?;
        check_range("flow_strength", self.flow_strength, 0.0, 1.5)?;
        check_range("strand_width_m", self.strand_width_m, 0.0005, 0.05)?;
        check_range("strand_depth_ao", self.strand_depth_ao, 0.0, 1.0)?;
        check_range("alpha_cutoff", self.alpha_cutoff, 0.0, 1.0)?;
        check_range("ldr_shoulder", self.ldr_shoulder, 0.1, 1.0)?;
        check_range("hdr_exposure", self.hdr_exposure, 0.05, 8.0)?;
        check_range("grazing_rim_boost", self.grazing_rim_boost, 0.0, 4.0)?;
        check_range("ambient_fill", self.ambient_fill, 0.0, 2.0)?;
        Ok(())
    }
}

/// Packed 16-byte-aligned GPU uniform buffer matching `HairMaterialUniforms` (224 bytes).
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct HairMaterialUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = card alpha cutoff.
    pub camera_pos_alpha_cutoff: [f32; 4],
    /// `xyz` = key light direction, `w` = key light intensity.
    pub light_dir_intensity: [f32; 4],
    /// `rgb` = root linear albedo, `w` = eumelanin concentration.
    pub root_color_melanin: [f32; 4],
    /// `rgb` = tip linear albedo, `w` = pheomelanin warmth.
    pub tip_color_pheomelanin: [f32; 4],
    /// `rgb` = dye/TRT tint linear albedo, `w` = multi-scatter ambient weight.
    pub tint_color_scatter: [f32; 4],
    /// `[r_scale, r_exponent, r_shift, cuticle_tilt_rad]`.
    pub lobe_r_params: [f32; 4],
    /// `[trt_scale, trt_exponent, trt_shift, tt_scale]`.
    pub lobe_trt_params: [f32; 4],
    /// `[angel_ring_intensity, angel_ring_shift, angel_ring_exponent, angel_ring_wrap]`.
    pub angel_ring_params: [f32; 4],
    /// `[flow_strength, strand_width_m, strand_depth_ao, tt_exponent]`.
    pub flow_strand_params: [f32; 4],
    /// `[ldr_shoulder, hdr_exposure, grazing_rim_boost, ambient_fill]`.
    pub tone_and_misc: [f32; 4],
}

impl Default for HairMaterialUniforms {
    fn default() -> Self {
        Self::from_config(
            &HairOpticalConfig::default(),
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            [0.0, 1.4, 2.2],
            [0.35, 0.78, 0.52],
            1.25,
        )
    }
}

impl HairMaterialUniforms {
    /// Pack a [`HairOpticalConfig`] and camera/light state into the exact 224-byte WGSL ABI.
    #[must_use]
    pub const fn from_config(
        cfg: &HairOpticalConfig,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        light_dir: [f32; 3],
        light_intensity: f32,
    ) -> Self {
        Self {
            view_proj,
            camera_pos_alpha_cutoff: [
                camera_pos[0],
                camera_pos[1],
                camera_pos[2],
                cfg.alpha_cutoff,
            ],
            light_dir_intensity: [light_dir[0], light_dir[1], light_dir[2], light_intensity],
            root_color_melanin: [
                cfg.root_color[0],
                cfg.root_color[1],
                cfg.root_color[2],
                cfg.melanin,
            ],
            tip_color_pheomelanin: [
                cfg.tip_color[0],
                cfg.tip_color[1],
                cfg.tip_color[2],
                cfg.pheomelanin,
            ],
            tint_color_scatter: [
                cfg.tint_color[0],
                cfg.tint_color[1],
                cfg.tint_color[2],
                cfg.scatter_weight,
            ],
            lobe_r_params: [
                cfg.r_scale,
                cfg.r_exponent,
                cfg.r_shift,
                cfg.cuticle_tilt_rad,
            ],
            lobe_trt_params: [cfg.trt_scale, cfg.trt_exponent, cfg.trt_shift, cfg.tt_scale],
            angel_ring_params: [
                cfg.angel_ring_intensity,
                cfg.angel_ring_shift,
                cfg.angel_ring_exponent,
                cfg.angel_ring_wrap,
            ],
            flow_strand_params: [
                cfg.flow_strength,
                cfg.strand_width_m,
                cfg.strand_depth_ao,
                cfg.tt_exponent,
            ],
            tone_and_misc: [
                cfg.ldr_shoulder,
                cfg.hdr_exposure,
                cfg.grazing_rim_boost,
                cfg.ambient_fill,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `HairMaterialUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `hair_marschner_cards.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct HairMaterialExtension {
    /// Packed 224-byte shader uniform block bound at slot `100`.
    #[uniform(100)]
    pub uniforms: HairMaterialUniforms,
}

impl HairMaterialExtension {
    /// Build a validated material extension from a [`HairOpticalConfig`].
    pub fn try_new(config: &HairOpticalConfig) -> Result<Self, HairParamError> {
        config.validate()?;
        Ok(Self {
            uniforms: HairMaterialUniforms::from_config(
                config,
                HairMaterialUniforms::default().view_proj,
                [0.0, 1.4, 2.2],
                [0.35, 0.78, 0.52],
                1.25,
            ),
        })
    }
}

impl MaterialExtension for HairMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        HAIR_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        HAIR_SHADER_ASSET_PATH.into()
    }
}
