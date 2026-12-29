//! Multi-layer view-raymarched starry-void parallax abyssal material extension plus
//! deterministic CPU reference evaluators matching `abyssal_void_parallax.wesl`.

use std::f32::consts::TAU;

use bevy::asset::Asset;
use bevy::pbr::MaterialExtension;
use bevy::reflect::Reflect;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use serde::{Deserialize, Serialize};

use crate::hosiery_material::MaterialParamError;

/// Canonical asset URI for the modular abyssal void parallax WESL shader.
pub const ABYSSAL_SHADER_ASSET_PATH: &str =
    "embedded://bevy_wesl_hosiery/abyssal_void_parallax.wesl";

/// Exact GPU uniform byte span matching `AbyssalVoidUniforms` (9 vec4 slots = 144 bytes).
pub const ABYSSAL_UNIFORM_BYTES: usize = 144;

/// Default `REDUCED_MOTION_SPEED_SCALE` matching `ef_shader_lab::WeslCompileOptions`.
pub const ABYSSAL_REDUCED_MOTION_SCALE: f32 = 0.35;

/// Default `SOLARI_BOUNCE_GAIN` matching `ef_shader_lab::WeslCompileOptions`.
pub const ABYSSAL_SOLARI_GAIN: f32 = 1.18;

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

/// Visual and parallax configuration for an unlit HDR starry-void abyssal surface.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Reflect)]
pub struct AbyssalVoidParams {
    /// Deep indigo interior HDR base radiance.
    pub deep_indigo_hdr: [f32; 3],
    /// Violet nebula turbulence HDR radiance.
    pub violet_nebula_hdr: [f32; 3],
    /// Cyan pinpoint Voronoi starfield HDR radiance.
    pub cyan_star_hdr: [f32; 3],
    /// Number of raymarched interior depth shells (`1..=8`).
    pub layer_count: u32,
    /// Tangent-space parallax depth amplitude.
    pub parallax_depth: f32,
    /// Voronoi starfield cell density multiplier.
    pub star_density: f32,
    /// Cosmic edge dissolve threshold (`[0.0, 1.0]`).
    pub dissolve_threshold: f32,
    /// Width of the neon rift border band along the dissolve edge.
    pub rift_border_width: f32,
    /// Fresnel exponent shaping the grazing rift rim glow.
    pub rift_fresnel_power: f32,
    /// Base time-drift rate for nebula turbulence and star twinkle.
    pub drift_speed: f32,
}

impl Default for AbyssalVoidParams {
    fn default() -> Self {
        Self {
            deep_indigo_hdr: [0.06, 0.04, 0.24],
            violet_nebula_hdr: [0.48, 0.14, 0.92],
            cyan_star_hdr: [0.32, 0.96, 1.45],
            layer_count: 6,
            parallax_depth: 0.14,
            star_density: 12.0,
            dissolve_threshold: 0.22,
            rift_border_width: 0.10,
            rift_fresnel_power: 2.8,
            drift_speed: 0.35,
        }
    }
}

impl AbyssalVoidParams {
    /// Validate that all abyssal void parameters are finite and within safe bounds.
    pub fn validate(&self) -> Result<(), MaterialParamError> {
        for (field, rgb) in [
            ("deep_indigo_hdr", self.deep_indigo_hdr),
            ("violet_nebula_hdr", self.violet_nebula_hdr),
            ("cyan_star_hdr", self.cyan_star_hdr),
        ] {
            for c in rgb {
                check_range(field, c, 0.0, 100.0)?;
            }
        }
        check_range("layer_count", self.layer_count as f32, 1.0, 8.0)?;
        check_range("parallax_depth", self.parallax_depth, 0.0, 2.0)?;
        check_range("star_density", self.star_density, 2.0, 64.0)?;
        check_range("dissolve_threshold", self.dissolve_threshold, 0.0, 1.0)?;
        check_range("rift_border_width", self.rift_border_width, 0.005, 0.5)?;
        check_range("rift_fresnel_power", self.rift_fresnel_power, 0.5, 16.0)?;
        check_range("drift_speed", self.drift_speed, 0.0, 10.0)?;
        Ok(())
    }
}

/// Packed 16-byte-aligned GPU uniform buffer matching `AbyssalVoidUniforms` (144 bytes).
#[derive(ShaderType, Reflect, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[repr(C)]
pub struct AbyssalVoidUniforms {
    /// Column-major view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = camera world position, `w` = elapsed time in seconds.
    pub camera_pos_time: [f32; 4],
    /// `rgb` = deep indigo HDR emission, `w` = layer count as `f32`.
    pub deep_indigo_layers: [f32; 4],
    /// `rgb` = violet nebula HDR emission, `w` = parallax depth.
    pub violet_nebula_depth: [f32; 4],
    /// `rgb` = cyan star HDR emission, `w` = starfield density.
    pub cyan_star_density: [f32; 4],
    /// `[dissolve_threshold, rift_border_width, rift_fresnel_power, drift_speed]`.
    pub rift_dissolve_params: [f32; 4],
}

impl Default for AbyssalVoidUniforms {
    fn default() -> Self {
        Self::from_params(
            &AbyssalVoidParams::default(),
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            [0.0, 0.0, 3.0],
            0.0,
        )
    }
}

impl AbyssalVoidUniforms {
    /// Pack abyssal parameters into the exact 144-byte WGSL uniform layout.
    #[must_use]
    pub const fn from_params(
        params: &AbyssalVoidParams,
        view_proj: [[f32; 4]; 4],
        camera_pos: [f32; 3],
        time_secs: f32,
    ) -> Self {
        Self {
            view_proj,
            camera_pos_time: [camera_pos[0], camera_pos[1], camera_pos[2], time_secs],
            deep_indigo_layers: [
                params.deep_indigo_hdr[0],
                params.deep_indigo_hdr[1],
                params.deep_indigo_hdr[2],
                params.layer_count as f32,
            ],
            violet_nebula_depth: [
                params.violet_nebula_hdr[0],
                params.violet_nebula_hdr[1],
                params.violet_nebula_hdr[2],
                params.parallax_depth,
            ],
            cyan_star_density: [
                params.cyan_star_hdr[0],
                params.cyan_star_hdr[1],
                params.cyan_star_hdr[2],
                params.star_density,
            ],
            rift_dissolve_params: [
                params.dissolve_threshold,
                params.rift_border_width,
                params.rift_fresnel_power,
                params.drift_speed,
            ],
        }
    }

    /// Exact ABI byte size matching `naga` reflection of `AbyssalVoidUniforms`.
    #[must_use]
    pub const fn byte_size() -> usize {
        std::mem::size_of::<Self>()
    }
}

/// Bevy `0.20.1` [`MaterialExtension`] wrapping `abyssal_void_parallax.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct AbyssalVoidMaterialExtension {
    /// Packed 144-byte shader uniform block bound at slot `100`.
    #[uniform(100)]
    pub uniforms: AbyssalVoidUniforms,
}

impl AbyssalVoidMaterialExtension {
    /// Construct a validated abyssal material extension.
    pub fn try_new(params: &AbyssalVoidParams) -> Result<Self, MaterialParamError> {
        params.validate()?;
        Ok(Self {
            uniforms: AbyssalVoidUniforms::from_params(
                params,
                AbyssalVoidUniforms::default().view_proj,
                [0.0, 0.0, 3.0],
                0.0,
            ),
        })
    }
}

impl MaterialExtension for AbyssalVoidMaterialExtension {
    fn vertex_shader() -> ShaderRef {
        ABYSSAL_SHADER_ASSET_PATH.into()
    }

    fn fragment_shader() -> ShaderRef {
        ABYSSAL_SHADER_ASSET_PATH.into()
    }
}

/// CPU reference sample for a single interior parallax shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbyssalLayerSample {
    /// Applied tangent-space UV parallax offset for this depth shell.
    pub uv_offset: [f32; 2],
    /// Effective motion time after `REDUCED_MOTION` gating.
    pub effective_time: f32,
    /// Procedural fBM nebula density sample (`[0.0, 1.0]`).
    pub nebula_density: f32,
    /// Procedural Voronoi pinpoint starfield intensity (`>= 0.0`).
    pub star_intensity: f32,
}

fn fract_f32(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    x - x.floor()
}

fn hash21(px: f32, py: f32) -> f32 {
    let qx = fract_f32(px * 123.34);
    let qy = fract_f32(py * 456.21);
    let d = qx * (qx + 45.32) + qy * (qy + 45.32);
    let rx = qx + d;
    let ry = qy + d;
    fract_f32(rx * ry)
}

fn hash22(px: f32, py: f32) -> [f32; 2] {
    [hash21(px, py), hash21(px + 19.19, py + 73.73)]
}

fn value_noise(uv: [f32; 2]) -> f32 {
    let ix = uv[0].floor();
    let iy = uv[1].floor();
    let fx = fract_f32(uv[0]);
    let fy = fract_f32(uv[1]);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash21(ix, iy);
    let b = hash21(ix + 1.0, iy);
    let c = hash21(ix, iy + 1.0);
    let d = hash21(ix + 1.0, iy + 1.0);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uy
}

fn fbm_turbulence(uv: [f32; 2], drift: f32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut px = uv[0] + drift * 0.17;
    let mut py = uv[1] - drift * 0.11;
    for _ in 0..4 {
        sum += amp * value_noise([px, py]);
        px = px * 2.03 + 1.7;
        py = py * 2.03 + 9.2;
        amp *= 0.5;
    }
    sum
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if !edge0.is_finite() || !edge1.is_finite() || !x.is_finite() {
        return 0.0;
    }
    let denom = edge1 - edge0;
    let t = if denom.abs() < 1.0e-6 {
        0.0
    } else {
        ((x - edge0) / denom).clamp(0.0, 1.0)
    };
    t * t * (3.0 - 2.0 * t)
}

fn voronoi_starfield(uv: [f32; 2], density: f32, drift: f32) -> f32 {
    let scale = density.max(1.0);
    let sx = uv[0] * scale;
    let sy = uv[1] * scale;
    let cx = sx.floor();
    let cy = sy.floor();
    let lx = fract_f32(sx);
    let ly = fract_f32(sy);
    let mut min_dist = 1.0_f32;
    let mut star_seed = 0.0_f32;

    for y in -1..=1 {
        for x in -1..=1 {
            let ox = x as f32;
            let oy = y as f32;
            let rnd = hash22(cx + ox, cy + oy);
            let dx = ox + (0.15 + 0.7 * rnd[0]) - lx;
            let dy = oy + (0.15 + 0.7 * rnd[1]) - ly;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist < min_dist {
                min_dist = dist;
                star_seed = rnd[0];
            }
        }
    }

    let twinkle = 0.72 + 0.28 * (drift * 2.5 + star_seed * TAU).sin();
    let core = smoothstep(0.14, 0.01, min_dist);
    let halo = smoothstep(0.32, 0.04, min_dist) * 0.25;
    let mask = if star_seed >= 0.45 { 1.0 } else { 0.0 };
    (core + halo) * twinkle * mask
}

/// Deterministic CPU reference for the tangent-space parallax offset in `abyssal_void_parallax.wesl`.
#[must_use]
pub fn evaluate_parallax_uv_offset(
    view_ts: [f32; 3],
    layer_depth: f32,
    parallax_depth: f32,
) -> [f32; 2] {
    let vx = if view_ts[0].is_finite() {
        view_ts[0]
    } else {
        0.0
    };
    let vy = if view_ts[1].is_finite() {
        view_ts[1]
    } else {
        0.0
    };
    let safe_vz = if view_ts[2].is_finite() {
        view_ts[2].abs().max(0.12)
    } else {
        1.0
    };
    let ld = if layer_depth.is_finite() {
        layer_depth.max(0.0)
    } else {
        0.0
    };
    let depth = if parallax_depth.is_finite() {
        parallax_depth.max(0.0)
    } else {
        0.0
    };
    let ox = -(vx / safe_vz) * ld * depth;
    let oy = -(vy / safe_vz) * ld * depth;
    [
        if ox.is_finite() { ox } else { 0.0 },
        if oy.is_finite() { oy } else { 0.0 },
    ]
}

/// Deterministic CPU reference sampling one depth shell of `abyssal_void_parallax.wesl`.
#[must_use]
pub fn evaluate_abyssal_layer_sample(
    uv: [f32; 2],
    view_ts: [f32; 3],
    layer_index: u32,
    time_secs: f32,
    params: &AbyssalVoidParams,
    reduced_motion: bool,
) -> AbyssalLayerSample {
    let layers = params.layer_count.clamp(1, 8);
    let idx = layer_index.min(layers - 1);
    let depth_t = (idx as f32 + 1.0) / layers as f32;
    let uv_offset = evaluate_parallax_uv_offset(view_ts, depth_t, params.parallax_depth);
    let motion_scale = if reduced_motion {
        ABYSSAL_REDUCED_MOTION_SCALE
    } else {
        1.0
    };
    let safe_time = if time_secs.is_finite() {
        time_secs
    } else {
        0.0
    };
    let safe_speed = if params.drift_speed.is_finite() {
        params.drift_speed.max(0.0)
    } else {
        0.0
    };
    let raw_effective_time = safe_time * safe_speed * motion_scale;
    let effective_time = if raw_effective_time.is_finite() {
        raw_effective_time
    } else {
        0.0
    };
    let layer_uv = [
        uv[0] + uv_offset[0] + idx as f32 * 0.37,
        uv[1] + uv_offset[1] + idx as f32 * 0.61,
    ];
    let base_density = if params.star_density.is_finite() {
        params.star_density.clamp(2.0, 64.0)
    } else {
        2.0
    };
    let star_density = base_density * (0.85 + 0.45 * depth_t);
    let nebula_density = fbm_turbulence(
        [
            layer_uv[0] * (1.5 + depth_t * 0.8),
            layer_uv[1] * (1.5 + depth_t * 0.8),
        ],
        effective_time * (0.4 + 0.25 * depth_t),
    );
    let star_intensity =
        voronoi_starfield(layer_uv, star_density, effective_time + idx as f32 * 1.3);

    AbyssalLayerSample {
        uv_offset,
        effective_time,
        nebula_density,
        star_intensity,
    }
}

/// Deterministic CPU reference matching the cosmic dissolve + Fresnel rift border glow.
#[must_use]
pub fn evaluate_rift_border_glow(
    edge_noise: f32,
    cos_theta_v: f32,
    params: &AbyssalVoidParams,
    solari_live: bool,
) -> f32 {
    let threshold = if params.dissolve_threshold.is_finite() {
        params.dissolve_threshold.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let border_w = if params.rift_border_width.is_finite() {
        params.rift_border_width.max(0.005)
    } else {
        0.005
    };
    let fresnel_pow = if params.rift_fresnel_power.is_finite() {
        params.rift_fresnel_power.max(0.5)
    } else {
        0.5
    };
    let safe_cos = if cos_theta_v.is_finite() {
        cos_theta_v.abs().clamp(0.02, 1.0)
    } else {
        1.0
    };
    let alpha = smoothstep(threshold - 0.02, threshold + 0.02, edge_noise);
    let border_band = (1.0 - smoothstep(threshold, threshold + border_w, edge_noise)) * alpha;
    let fresnel_rim = (1.0 - safe_cos).clamp(0.0, 1.0).powf(fresnel_pow);
    let boost = if solari_live {
        ABYSSAL_SOLARI_GAIN
    } else {
        1.0
    };
    let glow = (border_band * 2.2 + fresnel_rim * 0.95) * boost;
    if glow.is_finite() { glow } else { 0.0 }
}
