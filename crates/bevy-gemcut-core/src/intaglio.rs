//! Clean-room intaglio, reverse intaglio, and Essex crystal gemstone carving.
//!
//! Provides:
//! - Carving placement modes (`FrontTableIntaglio`, `ReversePavilionIntaglio`,
//!   `EssexDomeReverseIntaglio`)
//! - Surface finishes (`Polished`, `FrostedMatte`, `GildedEnamel`,
//!   `LuminescentInlay`)
//! - Bounded, panic-free 2.5D relief heightfields (`ReliefHeightfield`) with
//!   bilinear depth sampling and Sobel surface-normal gradients
//! - Procedural clean-room emblem/silhouette relief generators
//! - Deterministic CPU Snell-refracted relief-march raytracer demonstrating
//!   tilt parallax, frosted diffuse scatter, gilded/enamel backing reflection,
//!   and surrounding pavilion total-internal-reflection framing

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Maximum allowed width or height of a [`ReliefHeightfield`] grid.
pub const MAX_RELIEF_DIM: usize = 256;

/// Minimum allowed ray-marching step count in [`trace_intaglio_ray`].
pub const MIN_INTAGLIO_MARCH_STEPS: u32 = 4;

/// Maximum allowed ray-marching step count in [`trace_intaglio_ray`].
pub const MAX_INTAGLIO_MARCH_STEPS: u32 = 64;

/// Geometric placement of an incised (negative-relief) gemstone carving.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IntaglioMode {
    /// Recessed directly into the top table face; shallow direct viewing angle
    /// with minimal slab parallax.
    FrontTableIntaglio,
    /// Incised into the reverse pavilion/back face and viewed through the
    /// front table under Snell refraction and depth-dependent tilt parallax.
    ReversePavilionIntaglio,
    /// Reverse-carved relief behind a convex cabochon crystal dome (Essex
    /// crystal style), adding lens magnification and strong edge TIR framing.
    EssexDomeReverseIntaglio,
}

impl IntaglioMode {
    /// Returns `true` when the carved relief is viewed through the crystal body.
    #[must_use]
    pub const fn is_reverse(self) -> bool {
        matches!(
            self,
            Self::ReversePavilionIntaglio | Self::EssexDomeReverseIntaglio
        )
    }

    /// Returns `true` when a convex front dome magnifies the relief.
    #[must_use]
    pub const fn has_convex_dome(self) -> bool {
        matches!(self, Self::EssexDomeReverseIntaglio)
    }
}

/// Optical surface finish applied inside carved intaglio recesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CarvingFinish {
    /// Specular dielectric finish producing crisp internal reflections.
    Polished,
    /// Satin/matte micro-abraded surface creating diffuse ghosted contrast.
    FrostedMatte,
    /// Metallic gilded or opaque enamel backing painted into recessed walls.
    GildedEnamel,
    /// Self-luminous inlaid pigment glowing along incised contour depth.
    LuminescentInlay,
}

/// Clean-room procedural relief archetypes for testing and default presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ReliefArchetype {
    /// Symmetrical crowned bust silhouette centered on a circular shield.
    CrownedSilhouette,
    /// Eight-pointed geometric compass star emblem with stepped bevel ring.
    StarbornCrest,
    /// Curved crescent arc paired with a recessed inner orb.
    CrescentProfile,
}

/// Validation errors returned when constructing a [`ReliefHeightfield`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ReliefError {
    /// Either `width` or `height` was zero.
    #[error("relief heightfield dimensions must be non-zero (got {width}x{height})")]
    ZeroDimension { width: usize, height: usize },
    /// A dimension exceeded [`MAX_RELIEF_DIM`].
    #[error("relief heightfield dimension {width}x{height} exceeds maximum {max}")]
    DimensionTooLarge {
        width: usize,
        height: usize,
        max: usize,
    },
    /// Supplied depth buffer length did not equal `width * height`.
    #[error("relief depth buffer length {actual} does not match {width}x{height} ({expected})")]
    LengthMismatch {
        width: usize,
        height: usize,
        expected: usize,
        actual: usize,
    },
}

/// Normalized `[0.0, 1.0]` 2.5D carving depth grid.
///
/// Convention: `0.0` denotes flush uncarved crystal surface and `1.0` denotes
/// the deepest carved recess measured inward by `max_depth_mm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReliefHeightfield {
    width: usize,
    height: usize,
    depths: Vec<f32>,
    max_depth_mm: f32,
}

impl ReliefHeightfield {
    /// Constructs a validated relief heightfield, sanitizing any non-finite
    /// values to `0.0` and clamping every sample strictly to `[0.0, 1.0]`.
    pub fn new(
        width: usize,
        height: usize,
        depths: Vec<f32>,
        max_depth_mm: f32,
    ) -> Result<Self, ReliefError> {
        validate_dims(width, height)?;
        let expected = width
            .checked_mul(height)
            .ok_or(ReliefError::DimensionTooLarge {
                width,
                height,
                max: MAX_RELIEF_DIM,
            })?;
        if depths.len() != expected {
            return Err(ReliefError::LengthMismatch {
                width,
                height,
                expected,
                actual: depths.len(),
            });
        }
        let sanitized = depths.into_iter().map(clamp_unit_depth).collect();
        let safe_max_mm = if max_depth_mm.is_finite() {
            max_depth_mm.clamp(0.0, 50.0)
        } else {
            0.0
        };
        Ok(Self {
            width,
            height,
            depths: sanitized,
            max_depth_mm: safe_max_mm,
        })
    }

    /// Creates an uncarved flat heightfield filled with `0.0`.
    pub fn flat(width: usize, height: usize, max_depth_mm: f32) -> Result<Self, ReliefError> {
        validate_dims(width, height)?;
        let len = width
            .checked_mul(height)
            .ok_or(ReliefError::DimensionTooLarge {
                width,
                height,
                max: MAX_RELIEF_DIM,
            })?;
        Self::new(width, height, vec![0.0; len], max_depth_mm)
    }

    /// Grid width in samples.
    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    /// Grid height in samples.
    #[must_use]
    pub const fn height(&self) -> usize {
        self.height
    }

    /// Maximum physical carving depth in millimeters (`>= 0.0`).
    #[must_use]
    pub const fn max_depth_mm(&self) -> f32 {
        self.max_depth_mm
    }

    /// Read-only view of the normalized row-major depth buffer (`[0.0, 1.0]`).
    #[must_use]
    pub fn depths(&self) -> &[f32] {
        &self.depths
    }

    /// Minimum depth value present in the grid.
    #[must_use]
    pub fn min_depth(&self) -> f32 {
        self.depths
            .iter()
            .copied()
            .fold(1.0_f32, f32::min)
            .clamp(0.0, 1.0)
    }

    /// Maximum depth value present in the grid.
    #[must_use]
    pub fn max_depth(&self) -> f32 {
        self.depths
            .iter()
            .copied()
            .fold(0.0_f32, f32::max)
            .clamp(0.0, 1.0)
    }

    /// Returns the clamped depth sample at integer texel `(x, y)`.
    #[must_use]
    pub fn get_depth(&self, x: usize, y: usize) -> f32 {
        let cx = x.min(self.width.saturating_sub(1));
        let cy = y.min(self.height.saturating_sub(1));
        let idx = cy.saturating_mul(self.width).saturating_add(cx);
        self.depths.get(idx).copied().map_or(0.0, clamp_unit_depth)
    }

    /// Bilinearly samples normalized carving depth at `(u, v)` in `[0.0, 1.0]`.
    /// Non-finite coordinates map safely to `0.5`.
    #[must_use]
    pub fn sample_depth_bilinear(&self, u: f32, v: f32) -> f32 {
        let su = clamp_uv(u);
        let sv = clamp_uv(v);
        let fx = su * (self.width.saturating_sub(1) as f32);
        let fy = sv * (self.height.saturating_sub(1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = x0.saturating_add(1).min(self.width.saturating_sub(1));
        let y1 = y0.saturating_add(1).min(self.height.saturating_sub(1));
        let tx = (fx - fx.floor()).clamp(0.0, 1.0);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);

        let d00 = self.get_depth(x0, y0);
        let d10 = self.get_depth(x1, y0);
        let d01 = self.get_depth(x0, y1);
        let d11 = self.get_depth(x1, y1);

        let top = d00 + (d10 - d00) * tx;
        let bot = d01 + (d11 - d01) * tx;
        clamp_unit_depth(top + (bot - top) * ty)
    }

    /// Computes a finite unit surface normal pointing toward `+Z` using a
    /// 3x3 Sobel gradient stencil over bilinearly sampled depth values.
    #[must_use]
    pub fn sample_normal_bilinear(&self, u: f32, v: f32) -> [f32; 3] {
        let su = clamp_uv(u);
        let sv = clamp_uv(v);
        let du = 1.0 / (self.width.max(2) - 1) as f32;
        let dv = 1.0 / (self.height.max(2) - 1) as f32;

        let tl = self.sample_depth_bilinear(su - du, sv - dv);
        let tc = self.sample_depth_bilinear(su, sv - dv);
        let tr = self.sample_depth_bilinear(su + du, sv - dv);
        let ml = self.sample_depth_bilinear(su - du, sv);
        let mr = self.sample_depth_bilinear(su + du, sv);
        let bl = self.sample_depth_bilinear(su - du, sv + dv);
        let bc = self.sample_depth_bilinear(su, sv + dv);
        let br = self.sample_depth_bilinear(su + du, sv + dv);

        let gx = (tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl);
        let gy = (bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr);
        let slope_scale = (self.max_depth_mm.max(0.25) * 0.5).clamp(0.1, 8.0);
        normalize_normal_z_up(-gx * slope_scale, -gy * slope_scale, 1.0)
    }

    /// Returns `true` if sampled depth at `(u, v)` meets or exceeds `threshold`.
    #[must_use]
    pub fn is_carved_at(&self, u: f32, v: f32, threshold: f32) -> bool {
        let thresh = clamp_unit_depth(threshold);
        self.sample_depth_bilinear(u, v) >= thresh
    }
}

/// Generates a clean-room procedural silhouette heightfield suitable for
/// intaglio presets, optical calibration, and regression testing.
pub fn procedural_silhouette_relief(
    width: usize,
    height: usize,
    archetype: ReliefArchetype,
) -> Result<ReliefHeightfield, ReliefError> {
    validate_dims(width, height)?;
    let len = width
        .checked_mul(height)
        .ok_or(ReliefError::DimensionTooLarge {
            width,
            height,
            max: MAX_RELIEF_DIM,
        })?;
    let mut depths = Vec::with_capacity(len);
    let w_denom = (width.saturating_sub(1)).max(1) as f32;
    let h_denom = (height.saturating_sub(1)).max(1) as f32;

    for y in 0..height {
        let v = (y as f32) / h_denom;
        let py = (v - 0.5) * 2.0;
        for x in 0..width {
            let u = (x as f32) / w_denom;
            let px = (u - 0.5) * 2.0;
            let d = match archetype {
                ReliefArchetype::CrownedSilhouette => eval_crowned_silhouette(px, py),
                ReliefArchetype::StarbornCrest => eval_starborn_crest(px, py),
                ReliefArchetype::CrescentProfile => eval_crescent_profile(px, py),
            };
            depths.push(clamp_unit_depth(d));
        }
    }

    let max_depth_mm = match archetype {
        ReliefArchetype::CrownedSilhouette => 2.4,
        ReliefArchetype::StarbornCrest => 1.8,
        ReliefArchetype::CrescentProfile => 2.0,
    };
    ReliefHeightfield::new(width, height, depths, max_depth_mm)
}

/// Optical parameters controlling [`trace_intaglio_ray`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IntaglioRayConfig {
    /// Placement mode (front table, reverse pavilion, or Essex dome).
    pub mode: IntaglioMode,
    /// Surface finish applied inside carved regions.
    pub finish: CarvingFinish,
    /// Crystal refractive index (`>= 1.0`).
    pub ior: f32,
    /// Ambient medium refractive index (typically `1.0` for air).
    pub ambient_ior: f32,
    /// Optical slab thickness from viewing face to back relief plane in UV units.
    pub thickness: f32,
    /// Maximum carving relief excursion in UV units.
    pub relief_depth: f32,
    /// Ray-marching sample count (clamped to `[4, 64]`).
    pub march_steps: u32,
    /// Front cabochon dome curvature used only in [`IntaglioMode::EssexDomeReverseIntaglio`].
    pub dome_curvature: f32,
    /// Linear RGB body transmittance tint per slab pass.
    pub base_tint: [f32; 3],
    /// Linear RGB pigment/enamel/gilding color inside carved regions.
    pub inlay_color: [f32; 3],
    /// Strength of surrounding pavilion TIR border framing (`[0.0, 2.0]`).
    pub tir_framing_strength: f32,
    /// Directional studio key light vector pointing toward the light source.
    pub light_dir: [f32; 3],
}

impl Default for IntaglioRayConfig {
    fn default() -> Self {
        Self {
            mode: IntaglioMode::ReversePavilionIntaglio,
            finish: CarvingFinish::FrostedMatte,
            ior: 1.544,
            ambient_ior: 1.0,
            thickness: 0.42,
            relief_depth: 0.18,
            march_steps: 24,
            dome_curvature: 0.45,
            base_tint: [0.90, 0.94, 0.98],
            inlay_color: [0.92, 0.90, 0.85],
            tir_framing_strength: 0.65,
            light_dir: [0.35, 0.45, 0.82],
        }
    }
}

/// Result of tracing a single ray through an intaglio or reverse-intaglio crystal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct IntaglioRaySample {
    /// `true` when the refracted ray intersected carved relief geometry.
    pub hit_relief: bool,
    /// Normalized carving depth `[0.0, 1.0]` at `hit_uv`.
    pub carved_depth: f32,
    /// Final hit coordinate in normalized `[0.0, 1.0]` UV space.
    pub hit_uv: [f32; 2],
    /// Parallax displacement (`hit_uv - entry_uv`).
    pub parallax_offset: [f32; 2],
    /// Finite unit surface normal at the intersection point.
    pub hit_normal: [f32; 3],
    /// `true` when edge critical-angle framing contributed TIR rim energy.
    pub tir_framed: bool,
    /// Finite non-negative linear RGB radiance returned along the view ray.
    pub rgb: [f32; 3],
}

/// Deterministic CPU Snell-refracted relief-march raytracer for intaglio,
/// reverse-intaglio, and Essex crystal gemstone carvings.
///
/// The ray enters at `entry_uv` on the front plane (`z = 0`) traveling along
/// `view_dir` (toward `-Z` inside the stone), bends via Snell's law, marches
/// across the carved relief heightfield with binary refinement, shades the
/// selected [`CarvingFinish`], and applies surrounding pavilion TIR framing.
#[must_use]
pub fn trace_intaglio_ray(
    heightfield: &ReliefHeightfield,
    entry_uv: [f32; 2],
    view_dir: [f32; 3],
    config: &IntaglioRayConfig,
) -> IntaglioRaySample {
    let uv0 = [clamp_uv(entry_uv[0]), clamp_uv(entry_uv[1])];
    let n_env = sanitize_range(config.ambient_ior, 1.0, 3.0, 1.0);
    let n_gem = sanitize_range(config.ior, 1.0, 4.0, 1.544);
    let thickness = sanitize_range(config.thickness, 0.0, 2.0, 0.42);
    let relief_depth = sanitize_range(config.relief_depth, 0.0, 1.0, 0.18);
    let steps = config
        .march_steps
        .clamp(MIN_INTAGLIO_MARCH_STEPS, MAX_INTAGLIO_MARCH_STEPS);
    let dome_k = sanitize_range(config.dome_curvature, 0.0, 1.5, 0.45);
    let tir_strength = sanitize_range(config.tir_framing_strength, 0.0, 2.0, 0.65);

    let incoming = normalize_incoming_z_down(view_dir);
    let surface_n = if config.mode.has_convex_dome() {
        let cx = (uv0[0] - 0.5) * 2.0;
        let cy = (uv0[1] - 0.5) * 2.0;
        normalize_normal_z_up(cx * dome_k, cy * dome_k, 1.0)
    } else {
        [0.0, 0.0, 1.0]
    };

    let cos_i = (-dot3(incoming, surface_n)).clamp(0.0, 1.0);
    let f_ext = dielectric_fresnel(cos_i, n_env, n_gem);
    let refr_dir = refract_into_crystal(incoming, surface_n, n_env / n_gem);
    let light_dir = normalize3_or_default(config.light_dir, [0.35, 0.45, 0.82]);

    // Effective optical slab depth:
    // - FrontTableIntaglio: recessed directly into the top surface (no slab below table)
    // - ReversePavilionIntaglio: traverses full slab thickness before meeting relief
    // - EssexDomeReverseIntaglio: full slab plus convex dome magnification shift
    let slab_depth = match config.mode {
        IntaglioMode::FrontTableIntaglio => 0.0,
        IntaglioMode::ReversePavilionIntaglio => thickness,
        IntaglioMode::EssexDomeReverseIntaglio => thickness * (1.0 + 0.35 * dome_k),
    };

    let rz = (-refr_dir[2]).max(0.15);
    let base_shift_u = (refr_dir[0] / rz) * slab_depth;
    let base_shift_v = (refr_dir[1] / rz) * slab_depth;
    let base_uv = [
        clamp_uv(uv0[0] + base_shift_u),
        clamp_uv(uv0[1] + base_shift_v),
    ];

    // March through the relief zone along refr_dir.
    // For reverse intaglio the relief rises inward from the back face (`slab_depth`).
    let mut best_t = 0.0_f32;
    let mut hit_relief = false;
    let mut prev_t = 0.0_f32;
    let step_len = relief_depth / (steps as f32);

    if relief_depth > 1.0e-5 {
        for i in 1..=steps {
            let t = (i as f32) * step_len;
            let sample_u = clamp_uv(base_uv[0] + (refr_dir[0] / rz) * t);
            let sample_v = clamp_uv(base_uv[1] + (refr_dir[1] / rz) * t);
            let d = heightfield.sample_depth_bilinear(sample_u, sample_v);
            let hit_test = match config.mode {
                IntaglioMode::FrontTableIntaglio => {
                    // Carving descends from z = 0 to z = relief_depth; ray hits bottom/wall
                    // once depth in normalized units <= ray traversal fraction.
                    d > 0.02 && (t / relief_depth) >= d
                }
                IntaglioMode::ReversePavilionIntaglio | IntaglioMode::EssexDomeReverseIntaglio => {
                    // Carving protrudes upward from back face by d * relief_depth.
                    d > 0.02 && (t / relief_depth) >= (1.0 - d)
                }
            };
            if hit_test {
                hit_relief = true;
                // Binary refinement for smooth normal sampling.
                let mut lo = prev_t;
                let mut hi = t;
                for _ in 0..4 {
                    let mid = 0.5 * (lo + hi);
                    let mu = clamp_uv(base_uv[0] + (refr_dir[0] / rz) * mid);
                    let mv = clamp_uv(base_uv[1] + (refr_dir[1] / rz) * mid);
                    let md = heightfield.sample_depth_bilinear(mu, mv);
                    let mid_hit = match config.mode {
                        IntaglioMode::FrontTableIntaglio => md > 0.02 && (mid / relief_depth) >= md,
                        IntaglioMode::ReversePavilionIntaglio
                        | IntaglioMode::EssexDomeReverseIntaglio => {
                            md > 0.02 && (mid / relief_depth) >= (1.0 - md)
                        }
                    };
                    if mid_hit {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                best_t = hi;
                break;
            }
            prev_t = t;
        }
    }

    let hit_uv = if hit_relief {
        [
            clamp_uv(base_uv[0] + (refr_dir[0] / rz) * best_t),
            clamp_uv(base_uv[1] + (refr_dir[1] / rz) * best_t),
        ]
    } else {
        base_uv
    };

    let carved_depth = heightfield.sample_depth_bilinear(hit_uv[0], hit_uv[1]);
    let raw_normal = heightfield.sample_normal_bilinear(hit_uv[0], hit_uv[1]);
    let hit_normal = if config.mode.is_reverse() {
        normalize_normal_z_up(-raw_normal[0], -raw_normal[1], raw_normal[2].abs().max(0.1))
    } else {
        raw_normal
    };

    let parallax_offset = [hit_uv[0] - uv0[0], hit_uv[1] - uv0[1]];
    let radial = ((uv0[0] - 0.5).powi(2) + (uv0[1] - 0.5).powi(2)).sqrt() * 2.0;
    let crit_sin = (n_env / n_gem).clamp(0.0, 1.0);
    let edge_cos = (1.0 - radial.clamp(0.0, 1.0) * 0.7).max(0.0);
    let tir_framed = radial > 0.72 || (1.0 - edge_cos * edge_cos).sqrt() >= crit_sin;
    let tir_factor = if tir_framed {
        ((radial - 0.65).clamp(0.0, 0.35) / 0.35) * tir_strength
    } else {
        0.0
    };

    let ndotl = dot3(hit_normal, light_dir).max(0.0);
    let half_vec = normalize3_or_default(
        [
            light_dir[0] - incoming[0],
            light_dir[1] - incoming[1],
            light_dir[2] - incoming[2],
        ],
        [0.0, 0.0, 1.0],
    );
    let ndoth = dot3(hit_normal, half_vec).max(0.0);
    let spec = ndoth.powf(48.0);
    let base_tint = [
        sanitize_range(config.base_tint[0], 0.0, 2.0, 1.0),
        sanitize_range(config.base_tint[1], 0.0, 2.0, 1.0),
        sanitize_range(config.base_tint[2], 0.0, 2.0, 1.0),
    ];
    let inlay = [
        sanitize_range(config.inlay_color[0], 0.0, 4.0, 0.9),
        sanitize_range(config.inlay_color[1], 0.0, 4.0, 0.9),
        sanitize_range(config.inlay_color[2], 0.0, 4.0, 0.9),
    ];

    let attenuation = if config.mode.is_reverse() {
        let path = thickness + best_t;
        (-0.25 * path).exp().clamp(0.25, 1.0)
    } else {
        1.0
    };

    let mut rgb = if hit_relief {
        match config.finish {
            CarvingFinish::Polished => {
                let fresnel_r = dielectric_fresnel(
                    dot3(hit_normal, [-refr_dir[0], -refr_dir[1], -refr_dir[2]]).clamp(0.0, 1.0),
                    n_gem,
                    n_env,
                );
                let l = 0.25 + 0.55 * ndotl + 1.2 * spec + 0.4 * fresnel_r;
                [
                    base_tint[0] * l * attenuation,
                    base_tint[1] * l * attenuation,
                    base_tint[2] * l * attenuation,
                ]
            }
            CarvingFinish::FrostedMatte => {
                let diffuse = 0.35 + 0.65 * ndotl;
                let ghost = 0.35 + 0.65 * carved_depth;
                [
                    inlay[0] * diffuse * ghost * attenuation,
                    inlay[1] * diffuse * ghost * attenuation,
                    inlay[2] * diffuse * ghost * attenuation,
                ]
            }
            CarvingFinish::GildedEnamel => {
                let metal_spec = ndoth.powf(24.0) * 1.1;
                let enamel = 0.28 + 0.62 * ndotl + metal_spec;
                [
                    inlay[0] * enamel * attenuation * (0.85 + 0.15 * base_tint[0]),
                    inlay[1] * enamel * attenuation * (0.85 + 0.15 * base_tint[1]),
                    inlay[2] * enamel * attenuation * (0.85 + 0.15 * base_tint[2]),
                ]
            }
            CarvingFinish::LuminescentInlay => {
                let glow = 0.65 + 1.25 * carved_depth;
                let shade = 0.25 + 0.35 * ndotl;
                [
                    inlay[0] * (glow + shade) * attenuation,
                    inlay[1] * (glow + shade) * attenuation,
                    inlay[2] * (glow + shade) * attenuation,
                ]
            }
        }
    } else {
        let clear = (0.14 + 0.22 * ndotl + 0.65 * spec) * attenuation;
        [
            base_tint[0] * clear,
            base_tint[1] * clear,
            base_tint[2] * clear,
        ]
    };

    // Add outer surface Fresnel sheen and surrounding pavilion TIR border framing.
    let sheen = f_ext * (0.25 + 0.75 * ndoth.powf(32.0));
    let rim = tir_factor * (0.55 + 0.45 * ndotl);
    for (c, &tint) in rgb.iter_mut().zip(base_tint.iter()) {
        *c = (*c + sheen + rim * tint).max(0.0);
        if !c.is_finite() {
            *c = 0.0;
        }
    }

    IntaglioRaySample {
        hit_relief,
        carved_depth,
        hit_uv,
        parallax_offset,
        hit_normal,
        tir_framed,
        rgb,
    }
}

fn validate_dims(width: usize, height: usize) -> Result<(), ReliefError> {
    if width == 0 || height == 0 {
        return Err(ReliefError::ZeroDimension { width, height });
    }
    if width > MAX_RELIEF_DIM || height > MAX_RELIEF_DIM {
        return Err(ReliefError::DimensionTooLarge {
            width,
            height,
            max: MAX_RELIEF_DIM,
        });
    }
    Ok(())
}

fn clamp_unit_depth(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn clamp_uv(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.5
    }
}

fn sanitize_range(v: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize3_or_default(v: [f32; 3], default_v: [f32; 3]) -> [f32; 3] {
    if !v[0].is_finite() || !v[1].is_finite() || !v[2].is_finite() {
        return default_v;
    }
    let len_sq = dot3(v, v);
    if len_sq <= 1.0e-8 || !len_sq.is_finite() {
        return default_v;
    }
    let inv = 1.0 / len_sq.sqrt();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}

fn normalize_normal_z_up(nx: f32, ny: f32, nz: f32) -> [f32; 3] {
    let safe_z = if nz.is_finite() { nz.max(0.05) } else { 1.0 };
    normalize3_or_default([nx, ny, safe_z], [0.0, 0.0, 1.0])
}

fn normalize_incoming_z_down(view_dir: [f32; 3]) -> [f32; 3] {
    let mut n = normalize3_or_default(view_dir, [0.0, 0.0, -1.0]);
    if n[2] > -0.05 {
        n = normalize3_or_default([n[0], n[1], -0.25], [0.0, 0.0, -1.0]);
    }
    n
}

fn refract_into_crystal(incoming: [f32; 3], normal: [f32; 3], eta: f32) -> [f32; 3] {
    let ndoti = dot3(normal, incoming);
    let k = 1.0 - eta * eta * (1.0 - ndoti * ndoti);
    if k < 0.0 {
        return [0.0, 0.0, -1.0];
    }
    let scale = eta * ndoti + k.sqrt();
    normalize_incoming_z_down([
        eta * incoming[0] - scale * normal[0],
        eta * incoming[1] - scale * normal[1],
        eta * incoming[2] - scale * normal[2],
    ])
}

fn dielectric_fresnel(cos_i: f32, n1: f32, n2: f32) -> f32 {
    let ci = cos_i.abs().clamp(0.0, 1.0);
    let eta = n1.max(1.0) / n2.max(1.0);
    let sin2_t = eta * eta * (1.0 - ci * ci).max(0.0);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin2_t).max(0.0).sqrt();
    let rs_d = (n1 * ci + n2 * ct).max(1.0e-5);
    let rp_d = (n1 * ct + n2 * ci).max(1.0e-5);
    let rs = (n1 * ci - n2 * ct) / rs_d;
    let rp = (n1 * ct - n2 * ci) / rp_d;
    (0.5 * (rs * rs + rp * rp)).clamp(0.0, 1.0)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).max(1.0e-6);
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn eval_crowned_silhouette(px: f32, py: f32) -> f32 {
    // Bust oval + shoulder flare.
    let head_d = ((px / 0.24).powi(2) + ((py + 0.08) / 0.28).powi(2)).sqrt();
    let head = 1.0 - smoothstep(0.75, 1.02, head_d);
    let shoulders_d = ((px / 0.56).powi(2) + ((py - 0.52) / 0.34).powi(2)).sqrt();
    let shoulders = (1.0 - smoothstep(0.72, 1.02, shoulders_d)) * smoothstep(0.18, 0.35, py);
    // Three-point crown crest resting above the head.
    let crown_band = (1.0 - smoothstep(0.08, 0.14, (py + 0.42).abs()))
        * (1.0 - smoothstep(0.24, 0.32, px.abs()));
    let spikes = ((px * 9.5).cos() * 0.5 + 0.5).powf(2.0);
    let crown = crown_band * (0.45 + 0.55 * spikes);
    // Recessed circular bezel border.
    let r = (px * px + py * py).sqrt();
    let ring = (1.0 - smoothstep(0.04, 0.09, (r - 0.80).abs())) * 0.55;
    let body = (head * 0.92).max(shoulders * 0.72).max(crown * 0.86);
    body.max(ring)
}

fn eval_starborn_crest(px: f32, py: f32) -> f32 {
    let r = (px * px + py * py).sqrt();
    let theta = py.atan2(px);
    let star_outer = 0.34 + 0.36 * (theta * 4.0).cos().abs().powf(3.0);
    let star = (1.0 - smoothstep(star_outer - 0.08, star_outer + 0.04, r)) * (1.0 - 0.35 * r);
    let diag_outer = 0.24
        + 0.26
            * ((theta + std::f32::consts::FRAC_PI_4) * 4.0)
                .cos()
                .abs()
                .powf(3.0);
    let diag_star = (1.0 - smoothstep(diag_outer - 0.06, diag_outer + 0.04, r)) * 0.75;
    let bezel = (1.0 - smoothstep(0.03, 0.075, (r - 0.76).abs())) * 0.6;
    star.max(diag_star).max(bezel)
}

fn eval_crescent_profile(px: f32, py: f32) -> f32 {
    let outer = (px * px + py * py).sqrt();
    let cutout = ((px - 0.20).powi(2) + (py + 0.06).powi(2)).sqrt();
    let crescent = (1.0 - smoothstep(0.56, 0.64, outer)) * smoothstep(0.40, 0.48, cutout);
    let orb_d = ((px - 0.24).powi(2) + (py + 0.08).powi(2)).sqrt();
    let orb = (1.0 - smoothstep(0.10, 0.16, orb_d)) * 0.88;
    let bevel = (1.0 - smoothstep(0.03, 0.07, (outer - 0.78).abs())) * 0.45;
    (crescent * 0.94).max(orb).max(bevel)
}
