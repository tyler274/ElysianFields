//! Physically-inspired stockings, tights, fishnets, and lace optical model plus WGSL shader.

use serde::{Deserialize, Serialize};

use crate::memory::SimError;

/// Embedded WGSL shader implementing strain-coupled Beer-Lambert transmittance,
/// anisotropic microcylinder sheen, `fwidth`-filtered diamond fishnet SDF,
/// and knot skin-bulge normal offset.
pub const HOSIERY_WGSL_SHADER: &str = include_str!("../assets/shaders/hosiery_anisotropic.wgsl");

const MIN_COS_THETA: f32 = 0.05;
const MIN_STRETCH: f32 = 1.0e-4;
const SQRT_3: f32 = 1.732_050_8;

/// Catalog presets spanning sheer hosiery, matte tights, fishnets, and lace trim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HosieryPreset {
    /// 5-denier ultra-sheer weave.
    Denier5UltraSheer,
    /// 15-denier sheer silk weave.
    Denier15SheerSilk,
    /// 40-denier semi-opaque microfiber weave.
    Denier40SemiOpaque,
    /// 80-denier matte opaque tights.
    Denier80MatteTights,
    /// Fine diamond fishnet lattice.
    FishnetFine,
    /// Wide open diamond fishnet lattice.
    FishnetWide,
    /// Scalloped lace garter trim.
    LaceGarterTrim,
}

impl HosieryPreset {
    /// Ordered list of all built-in presets.
    pub const ALL: [Self; 7] = [
        Self::Denier5UltraSheer,
        Self::Denier15SheerSilk,
        Self::Denier40SemiOpaque,
        Self::Denier80MatteTights,
        Self::FishnetFine,
        Self::FishnetWide,
        Self::LaceGarterTrim,
    ];

    /// Construct the default calibrated optical parameters for this preset.
    pub const fn optical_params(self) -> HosieryOpticalParams {
        match self {
            Self::Denier5UltraSheer => HosieryOpticalParams {
                denier: 5.0,
                extinction_sigma: 8.5,
                rest_thickness: 0.025,
                sheen_strength: 0.36,
                anisotropy: 0.85,
                pattern: PatternKind::SolidWeave,
                lattice_pitch_mm: 0.25,
                cord_radius_mm: 0.02,
                knot_bulge_strength: 0.0,
            },
            Self::Denier15SheerSilk => HosieryOpticalParams {
                denier: 15.0,
                extinction_sigma: 16.0,
                rest_thickness: 0.045,
                sheen_strength: 0.44,
                anisotropy: 0.78,
                pattern: PatternKind::SolidWeave,
                lattice_pitch_mm: 0.30,
                cord_radius_mm: 0.03,
                knot_bulge_strength: 0.0,
            },
            Self::Denier40SemiOpaque => HosieryOpticalParams {
                denier: 40.0,
                extinction_sigma: 28.0,
                rest_thickness: 0.070,
                sheen_strength: 0.24,
                anisotropy: 0.48,
                pattern: PatternKind::SolidWeave,
                lattice_pitch_mm: 0.35,
                cord_radius_mm: 0.04,
                knot_bulge_strength: 0.0,
            },
            Self::Denier80MatteTights => HosieryOpticalParams {
                denier: 80.0,
                extinction_sigma: 46.0,
                rest_thickness: 0.110,
                sheen_strength: 0.10,
                anisotropy: 0.20,
                pattern: PatternKind::SolidWeave,
                lattice_pitch_mm: 0.40,
                cord_radius_mm: 0.05,
                knot_bulge_strength: 0.0,
            },
            Self::FishnetFine => HosieryOpticalParams {
                denier: 30.0,
                extinction_sigma: 32.0,
                rest_thickness: 0.095,
                sheen_strength: 0.28,
                anisotropy: 0.62,
                pattern: PatternKind::FishnetDiamond,
                lattice_pitch_mm: 4.5,
                cord_radius_mm: 0.42,
                knot_bulge_strength: 0.38,
            },
            Self::FishnetWide => HosieryOpticalParams {
                denier: 45.0,
                extinction_sigma: 38.0,
                rest_thickness: 0.125,
                sheen_strength: 0.22,
                anisotropy: 0.55,
                pattern: PatternKind::FishnetDiamond,
                lattice_pitch_mm: 12.0,
                cord_radius_mm: 0.72,
                knot_bulge_strength: 0.58,
            },
            Self::LaceGarterTrim => HosieryOpticalParams {
                denier: 20.0,
                extinction_sigma: 24.0,
                rest_thickness: 0.080,
                sheen_strength: 0.40,
                anisotropy: 0.70,
                pattern: PatternKind::LaceTrim,
                lattice_pitch_mm: 6.5,
                cord_radius_mm: 0.55,
                knot_bulge_strength: 0.44,
            },
        }
    }
}

/// Microstructure weave or open-lattice pattern family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PatternKind {
    /// Continuous knit fabric evaluated purely by Beer-Lambert attenuation.
    SolidWeave,
    /// Rotated 45-degree diamond fishnet lattice.
    FishnetDiamond,
    /// Regular hexagonal fishnet lattice.
    FishnetHex,
    /// Scalloped floral lace trim lattice.
    LaceTrim,
}

/// Optical and geometric parameters governing a hosiery material.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HosieryOpticalParams {
    /// Fiber linear mass density (denier).
    pub denier: f32,
    /// Extinction coefficient in inverse thickness units.
    pub extinction_sigma: f32,
    /// Unstretched fabric thickness in millimeters.
    pub rest_thickness: f32,
    /// Peak anisotropic microcylinder sheen scalar.
    pub sheen_strength: f32,
    /// Anisotropy shaping exponent factor in `[0.0, 1.0]`.
    pub anisotropy: f32,
    /// Macro-pattern topology.
    pub pattern: PatternKind,
    /// Lattice repeating period in millimeters.
    pub lattice_pitch_mm: f32,
    /// Half-width of a woven cord in millimeters.
    pub cord_radius_mm: f32,
    /// Normal displacement strength where fishnet knots indent skin.
    pub knot_bulge_strength: f32,
}

/// Result of evaluating strain-coupled Beer-Lambert transmittance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HosierySample {
    /// Effective light path length through the stretched knit.
    pub optical_path_length: f32,
    /// Fraction of background skin radiance transmitted (`0.0..=1.0`).
    pub transmittance: f32,
    /// Complementary attenuation factor (`1.0 - transmittance`, `0.0..=1.0`).
    pub opacity: f32,
    /// View-dependent anisotropic microcylinder rim sheen (`0.0..=1.0`).
    pub anisotropic_sheen: f32,
}

/// Result of evaluating analytical band-limited fishnet/lace lattice coverage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FishnetSample {
    /// Anti-aliased cord coverage strictly within `0.0..=1.0`.
    pub coverage: f32,
    /// Skin-bulge normal offset peaking near lattice knot intersections (`0.0..=1.0`).
    pub knot_bulge_normal_offset: f32,
    /// Crevice ambient occlusion multiplier (`0.0..=1.0`).
    pub ambient_occlusion: f32,
}

/// Evaluate strain-coupled Beer-Lambert grazing transmittance:
/// `L = rest_thickness / (lambda_area * max(cos_theta_v, 0.05))`,
/// `T = exp(-extinction_sigma * L)`.
///
/// The result is provably finite, bounded to `0.0..=1.0` for transmittance,
/// opacity, and sheen, monotonically increasing in `area_stretch`, and
/// monotonically increasing in `cos_theta_v` (grazing angles increase opacity).
pub fn evaluate_hosiery_transmittance(
    cos_theta_v: f32,
    area_stretch: f32,
    params: &HosieryOpticalParams,
) -> HosierySample {
    let cos_v = if cos_theta_v.is_finite() {
        cos_theta_v.clamp(MIN_COS_THETA, 1.0)
    } else {
        MIN_COS_THETA
    };
    let lambda_area = if area_stretch.is_finite() {
        area_stretch.max(MIN_STRETCH)
    } else {
        1.0
    };
    let thickness = if params.rest_thickness.is_finite() {
        params.rest_thickness.max(0.0)
    } else {
        0.0
    };
    let sigma = if params.extinction_sigma.is_finite() {
        params.extinction_sigma.max(0.0)
    } else {
        0.0
    };
    let sheen_s = if params.sheen_strength.is_finite() {
        params.sheen_strength.max(0.0)
    } else {
        0.0
    };
    let aniso = if params.anisotropy.is_finite() {
        params.anisotropy.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let optical_path_length = thickness / (lambda_area * cos_v);
    let safe_path = if optical_path_length.is_finite() {
        optical_path_length.max(0.0)
    } else {
        0.0
    };
    let transmittance = (-sigma * safe_path).exp().clamp(0.0, 1.0);
    let opacity = (1.0 - transmittance).clamp(0.0, 1.0);

    let sin_theta = (1.0 - cos_v * cos_v).max(0.0).sqrt();
    let exponent = 1.0 + 3.0 * aniso;
    let anisotropic_sheen = (sheen_s * sin_theta.powf(exponent)).clamp(0.0, 1.0);

    HosierySample {
        optical_path_length: safe_path,
        transmittance,
        opacity,
        anisotropic_sheen,
    }
}

/// Evaluate analytical band-limited coverage, knot bulge normal offset, and
/// ambient occlusion for diamond fishnet, hex fishnet, lace trim, or solid knit.
pub fn evaluate_fishnet_coverage(
    uv_mm: [f32; 2],
    stretch_uv: [f32; 2],
    filter_width_mm: f32,
    params: &HosieryOpticalParams,
) -> FishnetSample {
    if params.pattern == PatternKind::SolidWeave {
        return FishnetSample {
            coverage: 1.0,
            knot_bulge_normal_offset: 0.0,
            ambient_occlusion: 1.0,
        };
    }

    let u_in = if uv_mm[0].is_finite() { uv_mm[0] } else { 0.0 };
    let v_in = if uv_mm[1].is_finite() { uv_mm[1] } else { 0.0 };
    let sx = if stretch_uv[0].is_finite() {
        stretch_uv[0].max(0.1)
    } else {
        1.0
    };
    let sy = if stretch_uv[1].is_finite() {
        stretch_uv[1].max(0.1)
    } else {
        1.0
    };
    let fw = if filter_width_mm.is_finite() {
        filter_width_mm.max(0.0)
    } else {
        0.0
    };
    let pitch = if params.lattice_pitch_mm.is_finite() {
        params.lattice_pitch_mm.max(0.05)
    } else {
        4.0
    };
    let radius = if params.cord_radius_mm.is_finite() {
        params.cord_radius_mm.clamp(0.0, 0.49 * pitch)
    } else {
        0.3
    };
    let bulge_strength = if params.knot_bulge_strength.is_finite() {
        params.knot_bulge_strength.clamp(0.0, 1.0)
    } else {
        0.0
    };

    let u = u_in / sx;
    let v = v_in / sy;
    if !u.is_finite() || !v.is_finite() {
        return FishnetSample {
            coverage: 0.0,
            knot_bulge_normal_offset: 0.0,
            ambient_occlusion: 1.0,
        };
    }

    let (dist_to_cord, knot_dist, mean_cov) = match params.pattern {
        PatternKind::SolidWeave => (0.0, pitch, 1.0),
        PatternKind::FishnetDiamond => diamond_sdf(u, v, pitch, radius),
        PatternKind::FishnetHex => hex_sdf(u, v, pitch, radius),
        PatternKind::LaceTrim => lace_sdf(u, v, pitch, radius),
    };

    let half_aa = (0.5 * fw).max(1.0e-4);
    let raw_cov = 1.0 - smoothstep(-half_aa, half_aa, dist_to_cord);

    // Smoothly transition to the analytical mean density above Nyquist to avoid Moire aliasing.
    let aa_blend = smoothstep(0.35 * pitch, 1.25 * pitch, fw);
    let coverage = (raw_cov * (1.0 - aa_blend) + mean_cov * aa_blend).clamp(0.0, 1.0);

    let knot_radius = (radius * 2.6).max(0.25);
    let bulge_profile = 1.0 - smoothstep(0.0, knot_radius, knot_dist);
    let knot_bulge_normal_offset =
        (bulge_strength * bulge_profile * (1.0 - aa_blend)).clamp(0.0, 1.0);

    let ambient_occlusion =
        (1.0 - 0.35 * coverage - 0.15 * knot_bulge_normal_offset).clamp(0.0, 1.0);

    FishnetSample {
        coverage,
        knot_bulge_normal_offset,
        ambient_occlusion,
    }
}

/// Structurally validate the embedded WGSL hosiery shader source.
pub fn validate_hosiery_shader() -> Result<(), SimError> {
    if HOSIERY_WGSL_SHADER.trim().is_empty() {
        return Err(SimError::InvalidInput(
            "embedded hosiery WGSL shader is empty",
        ));
    }
    const REQUIRED_TOKENS: [&str; 7] = [
        "@vertex",
        "fn vs_main",
        "@fragment",
        "fn fs_main",
        "fwidth(",
        "exp(",
        "smoothstep(",
    ];
    for token in REQUIRED_TOKENS {
        if !HOSIERY_WGSL_SHADER.contains(token) {
            return Err(SimError::InvalidInput(
                "embedded hosiery WGSL shader missing required entry point or optical primitive",
            ));
        }
    }
    if !delimiters_balanced(HOSIERY_WGSL_SHADER, '{', '}')
        || !delimiters_balanced(HOSIERY_WGSL_SHADER, '(', ')')
    {
        return Err(SimError::InvalidInput(
            "embedded hosiery WGSL shader has unbalanced delimiters",
        ));
    }
    Ok(())
}

fn diamond_sdf(u: f32, v: f32, pitch: f32, radius: f32) -> (f32, f32, f32) {
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
    let p = (u + v) * inv_sqrt2;
    let q = (u - v) * inv_sqrt2;
    let dp = grid_line_dist(p, pitch);
    let dq = grid_line_dist(q, pitch);
    let dist_to_cord = dp.min(dq) - radius;
    let knot_dist = (dp * dp + dq * dq).sqrt();
    let cord_frac = ((2.0 * radius) / pitch).clamp(0.0, 1.0);
    let mean_cov = (2.0 * cord_frac - cord_frac * cord_frac).clamp(0.0, 1.0);
    (dist_to_cord, knot_dist, mean_cov)
}

fn hex_sdf(u: f32, v: f32, pitch: f32, radius: f32) -> (f32, f32, f32) {
    // Pointy-top periodic hex repeat with flat-to-flat spacing equal to `pitch`.
    let sx = pitch;
    let sy = pitch * SQRT_3;

    let a_x = wrap_centered(u, sx);
    let a_y = wrap_centered(v, sy);
    let b_x = wrap_centered(u - 0.5 * sx, sx);
    let b_y = wrap_centered(v - 0.5 * sy, sy);

    let (hx, hy) = if (a_x * a_x + a_y * a_y) <= (b_x * b_x + b_y * b_y) {
        (a_x.abs(), a_y.abs())
    } else {
        (b_x.abs(), b_y.abs())
    };

    let apothem_dist = hx.max(hx * 0.5 + hy * (0.5 * SQRT_3));
    let dist_to_cord = (0.5 * pitch - apothem_dist).abs() - radius;

    // Nearest hex corner in the folded first quadrant.
    let v1_x = 0.5 * pitch;
    let v1_y = 0.5 * pitch / SQRT_3;
    let v2_x = 0.0;
    let v2_y = pitch / SQRT_3;
    let d1 = ((hx - v1_x).powi(2) + (hy - v1_y).powi(2)).sqrt();
    let d2 = ((hx - v2_x).powi(2) + (hy - v2_y).powi(2)).sqrt();
    let knot_dist = d1.min(d2);

    let cord_frac = ((2.0 * radius) / pitch).clamp(0.0, 1.0);
    let mean_cov = (2.0 * cord_frac * (1.0 - 0.5 * cord_frac)).clamp(0.0, 1.0);
    (dist_to_cord, knot_dist, mean_cov)
}

fn lace_sdf(u: f32, v: f32, pitch: f32, radius: f32) -> (f32, f32, f32) {
    let scallop = 0.14 * pitch * (2.0 * std::f32::consts::PI * u / pitch).cos();
    let (diamond_dist, knot_dist, diamond_mean) = diamond_sdf(u, v + scallop, pitch, radius);
    let picot =
        (grid_line_dist(u, pitch) - 0.7 * radius).max(grid_line_dist(v, pitch) - 0.7 * radius);
    let dist_to_cord = diamond_dist.min(picot);
    let mean_cov = (diamond_mean + 0.12).clamp(0.0, 1.0);
    (dist_to_cord, knot_dist, mean_cov)
}

#[inline]
fn grid_line_dist(x: f32, period: f32) -> f32 {
    let cell = (x / period).rem_euclid(1.0);
    cell.min(1.0 - cell) * period
}

#[inline]
fn wrap_centered(x: f32, period: f32) -> f32 {
    (x + 0.5 * period).rem_euclid(period) - 0.5 * period
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if !span.is_finite() || !x.is_finite() {
        return 0.0;
    }
    if span <= 1.0e-8 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn delimiters_balanced(src: &str, open: char, close: char) -> bool {
    let mut depth: i32 = 0;
    for ch in src.chars() {
        if ch == open {
            depth = depth.saturating_add(1);
        } else if ch == close {
            depth -= 1;
            if depth < 0 {
                return false;
            }
        }
    }
    depth == 0
}
