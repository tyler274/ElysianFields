//! Sheer hosiery, fishnet, lace, wet-cloth, and garter-strap skindentation material
//! extension plus deterministic CPU reference evaluators matching `hosiery_skindentation.wesl`.

use std::f32::consts::PI;

use bevy::asset::Asset;
use bevy::pbr::MaterialExtension;
use bevy::reflect::Reflect;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical asset URI for the modular hosiery and skindentation WESL shader.
pub const HOSIERY_SHADER_ASSET_PATH: &str =
    "embedded://bevy_wesl_hosiery/hosiery_skindentation.wesl";

/// Exact GPU uniform byte span matching `HosierySkindentationUniforms` (14 vec4 slots = 224 bytes).
pub const HOSIERY_UNIFORM_BYTES: usize = 224;

/// Validation error emitted by hosiery or abyssal material parameters.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum MaterialParamError {
    /// Numeric parameter fell outside its physical or shader-safe domain.
    #[error("parameter '{field}' value {value} is outside valid range [{min}, {max}]")]
    OutOfRange {
        /// Parameter name.
        field: &'static str,
        /// Provided value.
        value: f32,
        /// Inclusive lower bound.
        min: f32,
        /// Inclusive upper bound.
        max: f32,
    },
    /// Non-finite floating-point input (`NaN` or `Inf`) rejected.
    #[error("parameter '{field}' must be finite")]
    NonFinite {
        /// Parameter name.
        field: &'static str,
    },
}

fn check_range(
    field: &'static str,
    value: f32,
    min: f32,
    max: f32,
) -> Result<(), MaterialParamError> {
    if !value.is_finite() {
        return Err(MaterialParamError::NonFinite { field });
    }
    if value < min || value > max {
        return Err(MaterialParamError::OutOfRange {
            field,
            value,
            min,
            max,
        });
    }
    Ok(())
}

/// Surface knit and lattice pattern modes supported by `hosiery_skindentation.wesl`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Reflect)]
#[repr(u32)]
pub enum HosieryPatternKind {
    /// Continuous solid sheer or opaque nylon knit.
    #[default]
    SolidSheer = 0,
    /// 45-degree rotated diamond fishnet SDF with `fwidth` anti-moire mip fade.
    DiamondFishnet = 1,
    /// Three-axis hexagonal fishnet SDF with `fwidth` anti-moire mip fade.
    HexFishnet = 2,
    /// Periodic scalloped lace trim with inner eyelet SDF.
    ScallopedLace = 3,
}

impl HosieryPatternKind {
    /// Shader-side integer discriminant encoded into `stretch_and_mode.z`.
    #[must_use]
    pub const fn as_f32(self) -> f32 {
        match self {
            Self::SolidSheer => 0.0,
            Self::DiamondFishnet => 1.0,
            Self::HexFishnet => 2.0,
            Self::ScallopedLace => 3.0,
        }
    }
}

/// Physical parameters governing garter-strap / cuff SDF skindentation and blood-compression SSS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
pub struct SkindentationParams {
    /// Strap center coordinate in normalized cuff V space.
    pub strap_center_v: f32,
    /// Strap half-width in normalized cuff V space (`> 0.001`).
    pub strap_half_width: f32,
    /// Dimensionless contact pressure (`[0.0, 1.0]`).
    pub contact_pressure: f32,
    /// Volume conservation multiplier for adjacent flesh bulge crests (`1.0` preserves exact area).
    pub bulge_ratio: f32,
    /// Vertex displacement scale in meters when `SKINDENTATION_DISPLACE` is enabled.
    pub displace_scale_m: f32,
}

impl Default for SkindentationParams {
    fn default() -> Self {
        Self {
            strap_center_v: 0.5,
            strap_half_width: 0.08,
            contact_pressure: 0.65,
            bulge_ratio: 1.0,
            displace_scale_m: 0.006,
        }
    }
}

impl SkindentationParams {
    /// Validate that all skindentation parameters are finite and within safe physical bounds.
    pub fn validate(&self) -> Result<(), MaterialParamError> {
        check_range("strap_center_v", self.strap_center_v, -10.0, 10.0)?;
        check_range("strap_half_width", self.strap_half_width, 0.001, 5.0)?;
        check_range("contact_pressure", self.contact_pressure, 0.0, 1.0)?;
        check_range("bulge_ratio", self.bulge_ratio, 0.0, 2.0)?;
        check_range("displace_scale_m", self.displace_scale_m, 0.0, 0.05)?;
        Ok(())
    }
}

/// Optical, lattice, wetness, and strain-mask parameters for a hosiery material instance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
pub struct HosieryOpticalProfile {
    /// Yarn linear mass density in denier (`5.0` ultra-sheer to `80.0` opaque matte).
    pub denier: f32,
    /// Beer-Lambert extinction coefficient per millimeter of optical path.
    pub extinction_sigma: f32,
    /// Unstretched nominal fabric thickness in millimeters.
    pub rest_thickness_mm: f32,
    /// Linear RGB fabric diffuse albedo.
    pub fabric_color: [f32; 3],
    /// Linear RGB underlying skin albedo.
    pub skin_color: [f32; 3],
    /// Sharp anisotropic microcylinder silk/nylon sheen intensity.
    pub silk_sheen_strength: f32,
    /// Broad grazing microfiber velvet sheen intensity.
    pub velvet_sheen_strength: f32,
    /// Silk sheen fiber anisotropy exponent control (`[0.0, 1.0]`).
    pub anisotropy: f32,
    /// Linear RGB tint applied to thin-film view-angle iridescence.
    pub iridescence_tint: [f32; 3],
    /// Blend weight for view-angle iridescence (`[0.0, 1.0]`).
    pub iridescence_strength: f32,
    /// Linear RGB warm capillary subsurface scattering tint for adjacent bulge crests.
    pub sss_blood_tint: [f32; 3],
    /// Lattice pitch in millimeters for fishnet/lace patterns.
    pub lattice_pitch_mm: f32,
    /// Cord radius in millimeters for fishnet/lace patterns.
    pub cord_radius_mm: f32,
    /// Angular frequency controlling scalloped lace arch density.
    pub lace_scallop_freq: f32,
    /// Longitudinal tech-seam decal half-width in millimeters.
    pub seam_width_mm: f32,
    /// Active pattern SDF mode.
    pub pattern_kind: HosieryPatternKind,
    /// Wet-cloth saturation factor (`[0.0, 1.0]`).
    pub wetness: f32,
    /// Dynamic ladder-run / tear mask intensity (`[0.0, 1.0]`).
    pub snag_strength: f32,
    /// Normalized U coordinate centering the snag / ladder run.
    pub snag_u_center: f32,
    /// Biaxial UV stretch factors `(stretch_u, stretch_v)`.
    pub stretch_uv: [f32; 2],
}

impl Default for HosieryOpticalProfile {
    fn default() -> Self {
        Self::sheer_15d()
    }
}

impl HosieryOpticalProfile {
    /// Ultra-sheer `5D` hosiery preset.
    #[must_use]
    pub const fn sheer_5d() -> Self {
        Self {
            denier: 5.0,
            extinction_sigma: 2.2,
            rest_thickness_mm: 0.45,
            fabric_color: [0.06, 0.055, 0.065],
            skin_color: [0.88, 0.69, 0.60],
            silk_sheen_strength: 0.48,
            velvet_sheen_strength: 0.22,
            anisotropy: 0.78,
            iridescence_tint: [0.84, 0.88, 1.0],
            iridescence_strength: 0.20,
            sss_blood_tint: [0.95, 0.36, 0.30],
            lattice_pitch_mm: 4.0,
            cord_radius_mm: 0.45,
            lace_scallop_freq: 2.5,
            seam_width_mm: 0.55,
            pattern_kind: HosieryPatternKind::SolidSheer,
            wetness: 0.0,
            snag_strength: 0.0,
            snag_u_center: 0.5,
            stretch_uv: [1.0, 1.0],
        }
    }

    /// Classic sheer silk `15D` hosiery preset.
    #[must_use]
    pub const fn sheer_15d() -> Self {
        Self {
            denier: 15.0,
            ..Self::sheer_5d()
        }
    }

    /// Semi-opaque `40D` nylon preset.
    #[must_use]
    pub const fn semi_opaque_40d() -> Self {
        Self {
            denier: 40.0,
            silk_sheen_strength: 0.38,
            velvet_sheen_strength: 0.30,
            ..Self::sheer_5d()
        }
    }

    /// Matte opaque `80D` tights preset.
    #[must_use]
    pub const fn matte_80d() -> Self {
        Self {
            denier: 80.0,
            silk_sheen_strength: 0.24,
            velvet_sheen_strength: 0.42,
            anisotropy: 0.45,
            ..Self::sheer_5d()
        }
    }

    /// Diamond fishnet lattice preset with anti-moire `fwidth` filtering.
    #[must_use]
    pub const fn diamond_fishnet() -> Self {
        Self {
            denier: 40.0,
            pattern_kind: HosieryPatternKind::DiamondFishnet,
            lattice_pitch_mm: 6.5,
            cord_radius_mm: 0.65,
            ..Self::sheer_5d()
        }
    }

    /// Hexagonal fishnet lattice preset.
    #[must_use]
    pub const fn hex_fishnet() -> Self {
        Self {
            denier: 40.0,
            pattern_kind: HosieryPatternKind::HexFishnet,
            lattice_pitch_mm: 6.0,
            cord_radius_mm: 0.60,
            ..Self::sheer_5d()
        }
    }

    /// Reusable `15-20D` sheer-mesh preset suited for sheer tulle sleeves and arm panels.
    #[must_use]
    pub const fn sheer_tulle_sleeve() -> Self {
        Self {
            denier: 18.0,
            silk_sheen_strength: 0.44,
            velvet_sheen_strength: 0.24,
            anisotropy: 0.72,
            ..Self::sheer_5d()
        }
    }

    /// Scalloped lace garter trim preset.
    #[must_use]
    pub const fn scalloped_lace() -> Self {
        Self {
            denier: 40.0,
            pattern_kind: HosieryPatternKind::ScallopedLace,
            lattice_pitch_mm: 8.0,
            cord_radius_mm: 0.55,
            lace_scallop_freq: 3.2,
            ..Self::sheer_5d()
        }
    }

    /// Validate all optical parameters against physical shader bounds.
    pub fn validate(&self) -> Result<(), MaterialParamError> {
        check_range("denier", self.denier, 5.0, 80.0)?;
        check_range("extinction_sigma", self.extinction_sigma, 0.0, 50.0)?;
        check_range("rest_thickness_mm", self.rest_thickness_mm, 0.0, 5.0)?;
        for (field, rgb) in [
            ("fabric_color", self.fabric_color),
            ("skin_color", self.skin_color),
            ("iridescence_tint", self.iridescence_tint),
            ("sss_blood_tint", self.sss_blood_tint),
        ] {
            for c in rgb {
                check_range(field, c, 0.0, 10.0)?;
            }
        }
        check_range("silk_sheen_strength", self.silk_sheen_strength, 0.0, 4.0)?;
        check_range(
            "velvet_sheen_strength",
            self.velvet_sheen_strength,
            0.0,
            4.0,
        )?;
        check_range("anisotropy", self.anisotropy, 0.0, 1.0)?;
        check_range("iridescence_strength", self.iridescence_strength, 0.0, 1.0)?;
        check_range("lattice_pitch_mm", self.lattice_pitch_mm, 0.1, 50.0)?;
        check_range("cord_radius_mm", self.cord_radius_mm, 0.0, 24.0)?;
        check_range("lace_scallop_freq", self.lace_scallop_freq, 0.01, 32.0)?;
        check_range("seam_width_mm", self.seam_width_mm, 0.05, 10.0)?;
        check_range("wetness", self.wetness, 0.0, 1.0)?;
        check_range("snag_strength", self.snag_strength, 0.0, 1.0)?;
        check_range("snag_u_center", self.snag_u_center, -10.0, 10.0)?;
        check_range("stretch_u", self.stretch_uv[0], 0.2, 4.0)?;
        check_range("stretch_v", self.stretch_uv[1], 0.2, 4.0)?;
        Ok(())
    }
}

/// Packed 16-byte-aligned GPU uniform buffer matching `HosierySkindentationUniforms` (224 bytes).
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct HosieryUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = denier (`5..=80`).
    pub camera_pos_denier: [f32; 4],
    /// `xyz` = key light direction, `w` = extinction coefficient `sigma`.
    pub light_dir_sigma: [f32; 4],
    /// `rgb` = fabric linear albedo, `w` = silk sheen strength.
    pub fabric_color_silk: [f32; 4],
    /// `rgb` = skin linear albedo, `w` = velvet sheen strength.
    pub skin_color_velvet: [f32; 4],
    /// `rgb` = iridescence tint, `w` = iridescence blend strength.
    pub irid_tint_strength: [f32; 4],
    /// `rgb` = blood-compression SSS tint, `w` = rest thickness in mm.
    pub sss_tint_thickness: [f32; 4],
    /// `[lattice_pitch_mm, cord_radius_mm, lace_scallop_freq, seam_width_mm]`.
    pub pattern_params: [f32; 4],
    /// `[strap_center_v, strap_half_width, contact_pressure, bulge_ratio]`.
    pub skindent_params: [f32; 4],
    /// `[wetness, snag_strength, snag_u_center, anisotropy]`.
    pub surface_params: [f32; 4],
    /// `[stretch_u, stretch_v, pattern_mode_f32, displace_scale_m]`.
    pub stretch_and_mode: [f32; 4],
}

impl Default for HosieryUniforms {
    fn default() -> Self {
        Self::from_profile(
            &HosieryOpticalProfile::default(),
            &SkindentationParams::default(),
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            [0.0, 1.0, 2.5],
            [0.4, 0.8, 0.45],
        )
    }
}

impl HosieryUniforms {
    /// Pack optical and skindentation profiles into the exact 224-byte WGSL uniform layout.
    #[must_use]
    pub const fn from_profile(
        profile: &HosieryOpticalProfile,
        skindent: &SkindentationParams,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        light_dir: [f32; 3],
    ) -> Self {
        Self {
            view_proj,
            camera_pos_denier: [camera_pos[0], camera_pos[1], camera_pos[2], profile.denier],
            light_dir_sigma: [
                light_dir[0],
                light_dir[1],
                light_dir[2],
                profile.extinction_sigma,
            ],
            fabric_color_silk: [
                profile.fabric_color[0],
                profile.fabric_color[1],
                profile.fabric_color[2],
                profile.silk_sheen_strength,
            ],
            skin_color_velvet: [
                profile.skin_color[0],
                profile.skin_color[1],
                profile.skin_color[2],
                profile.velvet_sheen_strength,
            ],
            irid_tint_strength: [
                profile.iridescence_tint[0],
                profile.iridescence_tint[1],
                profile.iridescence_tint[2],
                profile.iridescence_strength,
            ],
            sss_tint_thickness: [
                profile.sss_blood_tint[0],
                profile.sss_blood_tint[1],
                profile.sss_blood_tint[2],
                profile.rest_thickness_mm,
            ],
            pattern_params: [
                profile.lattice_pitch_mm,
                profile.cord_radius_mm,
                profile.lace_scallop_freq,
                profile.seam_width_mm,
            ],
            skindent_params: [
                skindent.strap_center_v,
                skindent.strap_half_width,
                skindent.contact_pressure,
                skindent.bulge_ratio,
            ],
            surface_params: [
                profile.wetness,
                profile.snag_strength,
                profile.snag_u_center,
                profile.anisotropy,
            ],
            stretch_and_mode: [
                profile.stretch_uv[0],
                profile.stretch_uv[1],
                profile.pattern_kind.as_f32(),
                skindent.displace_scale_m,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `HosierySkindentationUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `hosiery_skindentation.wesl`.
///
/// Designed for `ExtendedMaterial<StandardMaterial, HosieryMaterialExtension>` and
/// safe to instantiate inside headless Bevy `App` instances without a GPU device.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct HosieryMaterialExtension {
    /// Packed 224-byte shader uniform block bound at slot `100` to avoid `StandardMaterial` collisions.
    #[uniform(100)]
    pub uniforms: HosieryUniforms,
}

impl HosieryMaterialExtension {
    /// Construct a material extension from validated optical and skindentation profiles.
    pub fn try_new(
        profile: &HosieryOpticalProfile,
        skindent: &SkindentationParams,
    ) -> Result<Self, MaterialParamError> {
        profile.validate()?;
        skindent.validate()?;
        Ok(Self {
            uniforms: HosieryUniforms::from_profile(
                profile,
                skindent,
                HosieryUniforms::default().view_proj,
                [0.0, 1.0, 2.5],
                [0.4, 0.8, 0.45],
            ),
        })
    }
}

impl MaterialExtension for HosieryMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        HOSIERY_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        HOSIERY_SHADER_ASSET_PATH.into()
    }
}

/// CPU reference output of [`evaluate_compression_bunching`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompressionBunchingSample {
    /// Transverse micro-wrinkle normal perturbation slope (`0.0` when `area_stretch >= 1.0`).
    pub wrinkle_slope: f32,
    /// Local optical-path multiplier spiking opacity in bent/compressed joints (`>= 1.0`).
    pub opacity_boost: f32,
}

/// Deterministic CPU reference matching `eval_compression_bunching` in `hosiery_skindentation.wesl`.
#[must_use]
pub fn evaluate_compression_bunching(area_stretch: f32, uv_v: f32) -> CompressionBunchingSample {
    let stretch = if area_stretch.is_finite() {
        area_stretch
    } else {
        1.0
    };
    let comp = (1.0 - stretch).clamp(0.0, 0.65);
    let ripple = if uv_v.is_finite() {
        let s = (uv_v * 3.8).sin();
        if s.is_finite() { s } else { 0.0 }
    } else {
        0.0
    };
    CompressionBunchingSample {
        wrinkle_slope: comp * ripple * 0.28,
        opacity_boost: 1.0 + comp * 0.65,
    }
}

/// CPU reference output of [`evaluate_skindentation_profile`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkindentationSample {
    /// Signed normal displacement (`< 0` under strap trough, `> 0` on adjacent flesh bulge crests).
    pub displacement: f32,
    /// Contact ambient occlusion multiplier (`[0.15, 1.0]`).
    pub contact_ao: f32,
    /// Signed blood-compression warmth shift (`< 0` blanched under strap, `> 0` pooled at bulge).
    pub sss_warmth: f32,
    /// Modulated effective skin subsurface tint RGB.
    pub sss_tint: [f32; 3],
    /// Local skin scattering thickness multiplier (`[0.5, 1.5]`).
    pub thickness_scale: f32,
}

/// CPU reference output of [`evaluate_wetness_albedo`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WetnessResponse {
    /// Darkened diffuse albedo RGB.
    pub diffuse_albedo: [f32; 3],
    /// Specular sheen preservation/sharpening multiplier (`>= 1.0`).
    pub sheen_multiplier: f32,
    /// Effective Beer-Lambert transmittance modifier (`<= 1.0`).
    pub transmittance_multiplier: f32,
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if !edge0.is_finite() || !edge1.is_finite() || !x.is_finite() {
        return 0.0;
    }
    let denom = (edge1 - edge0).max(1.0e-6);
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn sanitize_rgb(rgb: [f32; 3]) -> [f32; 3] {
    [
        if rgb[0].is_finite() {
            rgb[0].clamp(0.0, 1.0e6)
        } else {
            0.0
        },
        if rgb[1].is_finite() {
            rgb[1].clamp(0.0, 1.0e6)
        } else {
            0.0
        },
        if rgb[2].is_finite() {
            rgb[2].clamp(0.0, 1.0e6)
        } else {
            0.0
        },
    ]
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        mix_f32(a[0], b[0], t),
        mix_f32(a[1], b[1], t),
        mix_f32(a[2], b[2], t),
    ]
}

/// Deterministic CPU reference matching the strain-coupled Beer-Lambert transmittance
/// term in `hosiery_skindentation.wesl`.
#[must_use]
pub fn evaluate_transmittance(
    extinction_sigma: f32,
    rest_thickness_mm: f32,
    denier: f32,
    area_stretch: f32,
    cos_theta_v: f32,
) -> f32 {
    let clamped_denier = if denier.is_finite() {
        denier.clamp(5.0, 80.0)
    } else {
        5.0
    };
    let safe_sigma = if extinction_sigma.is_finite() {
        extinction_sigma.max(0.0)
    } else {
        0.0
    };
    let safe_thickness = if rest_thickness_mm.is_finite() {
        rest_thickness_mm.max(0.0)
    } else {
        0.0
    };
    let safe_stretch = if area_stretch.is_finite() {
        area_stretch.max(0.05)
    } else {
        1.0
    };
    let safe_cos = if cos_theta_v.is_finite() {
        cos_theta_v.abs().clamp(0.05, 1.0)
    } else {
        1.0
    };
    let denier_factor = clamped_denier / 20.0;
    let optical_path = (safe_thickness * denier_factor) / (safe_stretch * safe_cos);
    let depth = safe_sigma * optical_path;
    if !depth.is_finite() {
        return if safe_sigma == 0.0 || safe_thickness == 0.0 {
            1.0
        } else {
            0.0
        };
    }
    (-depth).exp().clamp(0.0, 1.0)
}

/// Complementary Beer-Lambert knit opacity (`1.0 - transmittance`).
#[must_use]
pub fn evaluate_opacity(
    extinction_sigma: f32,
    rest_thickness_mm: f32,
    denier: f32,
    area_stretch: f32,
    cos_theta_v: f32,
) -> f32 {
    (1.0 - evaluate_transmittance(
        extinction_sigma,
        rest_thickness_mm,
        denier,
        area_stretch,
        cos_theta_v,
    ))
    .clamp(0.0, 1.0)
}

/// Deterministic CPU reference matching `eval_skindentation` in `hosiery_skindentation.wesl`.
///
/// The kernel has compact support `|u| <= 2.2` where `u = (uv_v - strap_center_v) / strap_half_width`.
/// Under the strap (`|u| < 1`), displacement is `-p * cos^2(pi*u/2)` (integral `-p`).
/// Over both adjacent bulge zones (`1 <= |u| < 2.2`), displacement is
/// `+p * (bulge_ratio / 1.2) * sin^2(pi*(|u|-1)/1.2)` (total integral `+p * bulge_ratio`),
/// conserving signed volume exactly when `bulge_ratio == 1.0`.
#[must_use]
pub fn evaluate_skindentation_profile(
    uv_v: f32,
    params: &SkindentationParams,
    base_skin_rgb: [f32; 3],
    blood_sss_rgb: [f32; 3],
) -> SkindentationSample {
    let half_w = if params.strap_half_width.is_finite() {
        params.strap_half_width.max(0.001)
    } else {
        0.001
    };
    let pressure = if params.contact_pressure.is_finite() {
        params.contact_pressure.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bulge_ratio = if params.bulge_ratio.is_finite() {
        params.bulge_ratio.clamp(0.0, 2.0)
    } else {
        0.0
    };
    let center_v = if params.strap_center_v.is_finite() {
        params.strap_center_v
    } else {
        0.0
    };
    let raw_u = if uv_v.is_finite() {
        (uv_v - center_v) / half_w
    } else {
        f32::MAX
    };
    let abs_u = raw_u.abs();

    let mut displacement = 0.0_f32;
    let mut inside_factor = 0.0_f32;
    let mut bulge_factor = 0.0_f32;

    if abs_u < 1.0 {
        let c = (0.5 * PI * abs_u).cos();
        inside_factor = c * c;
        displacement = -pressure * inside_factor;
    } else if abs_u < 2.2 {
        let t = (abs_u - 1.0) / 1.2;
        let s = (PI * t).sin();
        bulge_factor = s * s;
        displacement = pressure * (bulge_ratio / 1.2) * bulge_factor;
    }

    let edge_dist = (abs_u - 1.0).abs();
    let edge_band = 1.0 - smoothstep(0.0, 0.35, edge_dist);
    let contact_ao = (1.0 - pressure * (0.42 * edge_band + 0.28 * inside_factor)).clamp(0.15, 1.0);
    let sss_warmth = (bulge_factor * pressure - 0.25 * inside_factor * pressure).clamp(-0.25, 1.0);
    let thickness_scale =
        (1.0 - 0.35 * inside_factor * pressure + 0.25 * bulge_factor * pressure).clamp(0.5, 1.5);

    let safe_skin = sanitize_rgb(base_skin_rgb);
    let safe_blood = sanitize_rgb(blood_sss_rgb);
    let sss_mix = (sss_warmth * 0.65).clamp(0.0, 0.85);
    let blanched_mix = (-sss_warmth * 0.6).clamp(0.0, 0.35);
    let pooled = mix_rgb(safe_skin, safe_blood, sss_mix);
    let blanched = [
        safe_skin[0] * 1.12,
        safe_skin[1] * 1.12,
        safe_skin[2] * 1.12,
    ];
    let sss_tint = mix_rgb(pooled, blanched, blanched_mix);

    SkindentationSample {
        displacement,
        contact_ao,
        sss_warmth,
        sss_tint,
        thickness_scale,
    }
}

/// Deterministic CPU reference matching `eval_dual_lobe_sheen` in `hosiery_skindentation.wesl`.
#[must_use]
pub fn evaluate_dual_lobe_sheen(
    cos_theta_v: f32,
    t_dot_h: f32,
    n_dot_h: f32,
    silk_strength: f32,
    velvet_strength: f32,
    anisotropy: f32,
) -> f32 {
    let clamped_cos = if cos_theta_v.is_finite() {
        cos_theta_v.abs().clamp(0.05, 1.0)
    } else {
        1.0
    };
    let clamped_th = if t_dot_h.is_finite() {
        t_dot_h.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let safe_nh = if n_dot_h.is_finite() {
        n_dot_h.max(0.0)
    } else {
        0.0
    };
    let safe_silk = if silk_strength.is_finite() {
        silk_strength.max(0.0)
    } else {
        0.0
    };
    let safe_velvet = if velvet_strength.is_finite() {
        velvet_strength.max(0.0)
    } else {
        0.0
    };
    let safe_aniso = if anisotropy.is_finite() {
        anisotropy.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let sin_th = (1.0 - clamped_th * clamped_th).max(0.0).sqrt();
    let sin_tv = (1.0 - clamped_cos * clamped_cos).max(0.0).sqrt();
    let silk_exp = 2.0 + 4.0 * safe_aniso;
    let silk_lobe = safe_silk * sin_th.powf(silk_exp) * (0.35 + 0.65 * sin_tv);

    let grazing = (1.0 - clamped_cos).clamp(0.0, 1.0);
    let vel_spread = (safe_nh - 0.15) / 0.45;
    let velvet_lobe =
        safe_velvet * grazing.powf(2.2) * (0.45 + 0.55 * (-vel_spread * vel_spread).exp());
    let total = silk_lobe + velvet_lobe;
    if total.is_finite() { total } else { 0.0 }
}

/// Deterministic CPU reference matching the `@if(WET_CLOTH)` diffuse darkening, sheen
/// preservation, and translucency response in `hosiery_skindentation.wesl`.
#[must_use]
pub fn evaluate_wetness_albedo(
    base_albedo: [f32; 3],
    wetness: f32,
    wet_cloth_enabled: bool,
) -> WetnessResponse {
    let safe_base = sanitize_rgb(base_albedo);
    if !wet_cloth_enabled {
        return WetnessResponse {
            diffuse_albedo: safe_base,
            sheen_multiplier: 1.0,
            transmittance_multiplier: 1.0,
        };
    }

    let w = if wetness.is_finite() {
        wetness.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let diffuse_scale = mix_f32(1.0, 0.36, 0.85 * w + 0.15 * w * w);
    WetnessResponse {
        diffuse_albedo: [
            safe_base[0] * diffuse_scale,
            safe_base[1] * diffuse_scale,
            safe_base[2] * diffuse_scale,
        ],
        sheen_multiplier: 1.0 + 0.18 * w,
        transmittance_multiplier: mix_f32(1.0, 0.72, w),
    }
}
